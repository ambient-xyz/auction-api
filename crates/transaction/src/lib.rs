//! Prepare Solana v1 messages with the caller's SDK 2.x instructions and signers.
//! The Solana message and transaction crates own the wire format.

use solana_message::{VersionedMessage, v1};
use solana_rpc_client_api::client_error::Error as RpcClientError;
use solana_sdk::{
    hash::Hash,
    instruction::{CompiledInstruction, Instruction},
    packet::PACKET_DATA_SIZE,
    pubkey::Pubkey,
    signature::Signature,
    signer::{Signer, SignerError},
    transaction::TransactionError,
};
use solana_transaction::versioned::VersionedTransaction;

mod rpc;
pub use rpc::{
    ConfirmationPolicy, broadcast, confirm, confirm_with_rebroadcast, send_and_confirm,
    signature_status, simulate,
};

/// Limits apply to the entire transaction. The priority fee is a total in lamports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub compute_unit_limit: u32,
    pub loaded_accounts_data_size_limit: u32,
    pub priority_fee_lamports: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("v1 requires 1 to 1,400,000 compute units and 1 byte to 64 MiB of loaded account data")]
    InvalidBudget,
    #[error("set the v1 budget in the message and remove compute budget instructions")]
    ComputeBudgetInstruction,
    #[error("invalid transaction: {0}")]
    InvalidTransaction(String),
    #[error("transaction size {serialized_len} exceeds the {limit} byte limit")]
    TooLarge { serialized_len: usize, limit: usize },
    #[error("signing failed: {0}")]
    Signer(#[from] SignerError),
    #[error("Solana RPC error: {0}")]
    Rpc(#[source] Box<RpcClientError>),
    #[error("transaction failed: {0}")]
    TransactionFailed(#[source] TransactionError),
    #[error("block height {block_height} exceeds the last valid height {last_valid_block_height}")]
    BlockhashExpired {
        block_height: u64,
        last_valid_block_height: u64,
    },
    #[error("transaction confirmation timed out")]
    ConfirmationTimeout,
    #[error("transaction confirmation cancelled")]
    Cancelled,
}

fn invalid(error: impl std::fmt::Display) -> Error {
    Error::InvalidTransaction(error.to_string())
}

fn check_length(serialized_len: usize, limit: usize) -> Result<(), Error> {
    if serialized_len > limit {
        return Err(Error::TooLarge {
            serialized_len,
            limit,
        });
    }
    Ok(())
}

/// An immutable v1 message with space for every required signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedTransaction {
    message: VersionedMessage,
    instructions: Vec<Instruction>,
    wire: Vec<u8>,
}

/// Compile and size the full transaction before requesting any signatures.
pub fn prepare(
    payer: Pubkey,
    instructions: &[Instruction],
    blockhash: Hash,
    budget: Budget,
) -> Result<PreparedTransaction, Error> {
    if !(1..=1_400_000).contains(&budget.compute_unit_limit)
        || !(1..=64 * 1024 * 1024).contains(&budget.loaded_accounts_data_size_limit)
    {
        return Err(Error::InvalidBudget);
    }
    if instructions
        .iter()
        .any(|ix| ix.program_id == solana_compute_budget_interface::id())
    {
        return Err(Error::ComputeBudgetInstruction);
    }
    let config = v1::TransactionConfig::empty()
        .with_compute_unit_limit(budget.compute_unit_limit)
        .with_loaded_accounts_data_size_limit(budget.loaded_accounts_data_size_limit)
        .with_priority_fee(budget.priority_fee_lamports);
    let converted: Vec<_> = instructions
        .iter()
        .map(|ix| solana_message::Instruction {
            program_id: ix.program_id.to_bytes().into(),
            accounts: ix
                .accounts
                .iter()
                .map(|account| solana_message::AccountMeta {
                    pubkey: account.pubkey.to_bytes().into(),
                    is_signer: account.is_signer,
                    is_writable: account.is_writable,
                })
                .collect(),
            data: ix.data.clone(),
        })
        .collect();
    let message = v1::Message::try_compile_with_config(
        &payer.to_bytes().into(),
        &converted,
        blockhash.to_bytes().into(),
        config,
    )
    .map_err(invalid)?;
    let tx = VersionedTransaction {
        signatures: vec![Default::default(); usize::from(message.header.num_required_signatures)],
        message: VersionedMessage::V1(message),
    };
    tx.sanitize().map_err(invalid)?;
    let wire = wincode::serialize(&tx).map_err(invalid)?;
    check_length(wire.len(), v1::MAX_TRANSACTION_SIZE)?;
    Ok(PreparedTransaction {
        message: tx.message,
        instructions: instructions.to_vec(),
        wire,
    })
}

impl PreparedTransaction {
    pub fn blockhash(&self) -> Hash {
        Hash::new_from_array(self.message.recent_blockhash().to_bytes())
    }

    pub fn instructions(&self) -> &[Instruction] {
        &self.instructions
    }

    /// Bytes for unsigned simulation. The signature slots contain zeroes.
    pub fn wire_bytes(&self) -> &[u8] {
        &self.wire
    }

    /// Sign the exact message prepared for simulation, in the required account order.
    pub fn sign(&self, signers: &[&dyn Signer]) -> Result<SignedTransaction, Error> {
        let count = usize::from(self.message.header().num_required_signatures);
        let mut ordered = vec![None; count];
        for signer in signers {
            let key = signer.try_pubkey()?.to_bytes();
            let index = self.message.static_account_keys()[..count]
                .iter()
                .position(|k| k.to_bytes() == key)
                .ok_or(SignerError::KeypairPubkeyMismatch)?;
            ordered[index] = Some(*signer);
        }
        if ordered.iter().any(Option::is_none) {
            return Err(SignerError::NotEnoughSigners.into());
        }
        let data = self.message.serialize();
        let signatures = ordered
            .into_iter()
            .flatten()
            .map(|signer| {
                let signature: [u8; 64] = signer.try_sign_message(&data)?.into();
                Ok(signature.into())
            })
            .collect::<Result<_, SignerError>>()?;
        let tx = VersionedTransaction {
            signatures,
            message: self.message.clone(),
        };
        let wire = wincode::serialize(&tx).map_err(invalid)?;
        SignedTransaction::verified(tx, wire)
    }
}

/// Verified transaction and its original bytes. Replay these bytes without signing again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedTransaction {
    tx: VersionedTransaction,
    wire: Vec<u8>,
}

impl SignedTransaction {
    /// Restore a signed legacy, v0, or v1 transaction from storage or a receipt.
    pub fn from_wire(bytes: &[u8]) -> Result<Self, Error> {
        check_length(bytes.len(), v1::MAX_TRANSACTION_SIZE)?;
        let tx: VersionedTransaction = wincode::deserialize_exact(bytes).map_err(invalid)?;
        if !matches!(tx.message, VersionedMessage::V1(_)) {
            check_length(bytes.len(), PACKET_DATA_SIZE)?;
        }
        Self::verified(tx, bytes.to_vec())
    }

    fn verified(tx: VersionedTransaction, wire: Vec<u8>) -> Result<Self, Error> {
        // The SDK sanitizes the message and exact signature count before
        // verification. Every valid message requires a signed fee payer.
        tx.verify_and_hash_message().map_err(invalid)?;
        Ok(Self { tx, wire })
    }

    pub fn version(&self) -> Option<u8> {
        match self.tx.message {
            VersionedMessage::Legacy(_) => None,
            VersionedMessage::V0(_) => Some(0),
            VersionedMessage::V1(_) => Some(1),
        }
    }

    pub fn signature(&self) -> Signature {
        Signature::from(<[u8; 64]>::from(self.tx.signatures[0]))
    }

    pub fn blockhash(&self) -> Hash {
        Hash::new_from_array(self.tx.message.recent_blockhash().to_bytes())
    }

    pub fn wire_bytes(&self) -> &[u8] {
        &self.wire
    }

    /// For v0, append any loaded addresses from the receipt before resolving indices.
    pub fn static_account_keys(&self) -> Vec<Pubkey> {
        self.tx
            .message
            .static_account_keys()
            .iter()
            .map(|key| Pubkey::new_from_array(key.to_bytes()))
            .collect()
    }

    /// Count writable and read-only lookup addresses in the order used by v0 receipts.
    pub fn loaded_address_counts(&self) -> (usize, usize) {
        self.tx
            .message
            .address_table_lookups()
            .unwrap_or_default()
            .iter()
            .fold((0, 0), |(writable, readonly), table| {
                (
                    writable + table.writable_indexes.len(),
                    readonly + table.readonly_indexes.len(),
                )
            })
    }

    pub fn instructions(&self) -> Vec<CompiledInstruction> {
        self.tx
            .message
            .instructions()
            .iter()
            .map(|ix| CompiledInstruction {
                program_id_index: ix.program_id_index,
                accounts: ix.accounts.clone(),
                data: ix.data.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
