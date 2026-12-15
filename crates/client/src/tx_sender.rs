//! Shared v0 transaction compiler, Address Lookup Table cache, and block-height
//! confirmation sender for off-chain auction clients and node services.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use ambient_auction_api::error::AuctionError;
use solana_address_lookup_table_interface::{
    program as address_lookup_table_program, state::AddressLookupTable,
};
use solana_compute_budget_interface::{self as compute_budget, ComputeBudgetInstruction};
use solana_rpc_client::nonblocking::rpc_client::RpcClient;
use solana_rpc_client_api::{
    client_error::{Error as RpcClientError, ErrorKind as RpcClientErrorKind},
    config::RpcSendTransactionConfig,
    request::RpcError,
};
use solana_sdk::{
    account::Account,
    commitment_config::CommitmentConfig,
    hash::Hash,
    instruction::{Instruction, InstructionError},
    message::{AddressLookupTableAccount, CompileError, VersionedMessage, v0},
    packet::PACKET_DATA_SIZE,
    pubkey::Pubkey,
    signature::Signature,
    signer::{Signer, SignerError},
    transaction::{TransactionError, VersionedTransaction},
};
use tokio::sync::{Mutex as AsyncMutex, RwLock};
use tokio::time::{Instant, sleep, timeout};

use crate::instructions::{
    CLAIM_VERIFIER_LSTAKE_V2_DISCRIMINATOR, CLAIM_WINNER_LSTAKE_V2_DISCRIMINATOR,
};
use crate::sdk::{
    AuctionProgramError, AuctionTransactionError, DecodedTransactionError,
    decode_transaction_error_with_instructions,
};

/// Solana JSON-RPC `getMultipleAccounts` maximum pubkeys per request.
const MAX_MULTIPLE_ACCOUNTS: usize = 100;
const COMPUTE_BUDGET_SET_COMPUTE_UNIT_LIMIT_DISCRIMINATOR: u8 = 2;
const COMPUTE_BUDGET_SET_COMPUTE_UNIT_PRICE_DISCRIMINATOR: u8 = 3;

const MIN_POLL_INTERVAL: Duration = Duration::from_millis(10);
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(250);
const DEFAULT_REBROADCAST_INTERVAL: Duration = Duration::from_secs(2);
const DEFAULT_CONFIRMATION_TIMEOUT: Duration = Duration::from_secs(60);

/// Optional compute unit limit and priority fee settings prepended to v0 messages.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ComputeBudgetConfig {
    pub compute_unit_limit: Option<u32>,
    pub compute_unit_price_micro_lamports: Option<u64>,
}

impl ComputeBudgetConfig {
    pub const fn new(
        compute_unit_limit: Option<u32>,
        compute_unit_price_micro_lamports: Option<u64>,
    ) -> Self {
        Self {
            compute_unit_limit,
            compute_unit_price_micro_lamports,
        }
    }

    pub const fn with_compute_unit_limit(mut self, units: u32) -> Self {
        self.compute_unit_limit = Some(units);
        self
    }

    pub const fn with_compute_unit_price(mut self, micro_lamports: u64) -> Self {
        self.compute_unit_price_micro_lamports = Some(micro_lamports);
        self
    }
}

fn is_compute_budget_discriminator(instruction: &Instruction, discriminator: u8) -> bool {
    instruction.program_id == compute_budget::id()
        && instruction.data.first() == Some(&discriminator)
}

/// Prepends configured compute budget instructions that are not already present.
///
/// Returns `(prepared_instructions, prepended_count)` so decoded instruction error
/// indices can be mapped back to both the wire instruction list and the caller's slice.
pub fn prepend_compute_budget_instructions(
    instructions: &[Instruction],
    config: ComputeBudgetConfig,
) -> (Vec<Instruction>, usize) {
    let has_limit = instructions.iter().any(|ix| {
        is_compute_budget_discriminator(ix, COMPUTE_BUDGET_SET_COMPUTE_UNIT_LIMIT_DISCRIMINATOR)
    });
    let has_price = instructions.iter().any(|ix| {
        is_compute_budget_discriminator(ix, COMPUTE_BUDGET_SET_COMPUTE_UNIT_PRICE_DISCRIMINATOR)
    });

    let mut prepared = Vec::with_capacity(instructions.len() + 2);
    if let Some(units) = config.compute_unit_limit
        && !has_limit
    {
        prepared.push(ComputeBudgetInstruction::set_compute_unit_limit(units));
    }
    if let Some(micro_lamports) = config.compute_unit_price_micro_lamports
        && !has_price
    {
        prepared.push(ComputeBudgetInstruction::set_compute_unit_price(
            micro_lamports,
        ));
    }
    let prepended_count = prepared.len();
    prepared.extend_from_slice(instructions);
    (prepared, prepended_count)
}

fn dedup_pubkeys(pubkeys: impl IntoIterator<Item = Pubkey>) -> Vec<Pubkey> {
    let mut unique = Vec::new();
    for pubkey in pubkeys {
        if !unique.contains(&pubkey) {
            unique.push(pubkey);
        }
    }
    unique
}

/// Configuration for [`TxSender`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TxSendConfig {
    pub auction_program_id: Pubkey,
    pub commitment: CommitmentConfig,
    pub compute_budget: ComputeBudgetConfig,
    pub lookup_table_addresses: Vec<Pubkey>,
    pub skip_preflight: bool,
    pub poll_interval: Duration,
    pub rebroadcast_interval: Duration,
    pub confirmation_timeout: Duration,
}

impl Default for TxSendConfig {
    fn default() -> Self {
        Self {
            auction_program_id: crate::ID,
            commitment: CommitmentConfig::confirmed(),
            compute_budget: ComputeBudgetConfig::default(),
            lookup_table_addresses: Vec::new(),
            skip_preflight: false,
            poll_interval: DEFAULT_POLL_INTERVAL,
            rebroadcast_interval: DEFAULT_REBROADCAST_INTERVAL,
            confirmation_timeout: DEFAULT_CONFIRMATION_TIMEOUT,
        }
    }
}

impl TxSendConfig {
    /// Preset for low-latency `processed` confirmation loops with preflight skipped.
    pub fn processed() -> Self {
        Self {
            commitment: CommitmentConfig::processed(),
            skip_preflight: true,
            confirmation_timeout: Duration::from_secs(120),
            ..Self::default()
        }
    }

    pub fn with_auction_program_id(mut self, auction_program_id: Pubkey) -> Self {
        self.auction_program_id = auction_program_id;
        self
    }

    pub fn with_commitment(mut self, commitment: CommitmentConfig) -> Self {
        self.commitment = commitment;
        self
    }

    pub fn with_compute_budget(mut self, compute_budget: ComputeBudgetConfig) -> Self {
        self.compute_budget = compute_budget;
        self
    }

    pub fn with_compute_unit_limit(mut self, units: u32) -> Self {
        self.compute_budget.compute_unit_limit = Some(units);
        self
    }

    pub fn with_compute_unit_price(mut self, micro_lamports: u64) -> Self {
        self.compute_budget.compute_unit_price_micro_lamports = Some(micro_lamports);
        self
    }

    pub fn with_lookup_table_addresses(
        mut self,
        addresses: impl IntoIterator<Item = Pubkey>,
    ) -> Self {
        self.lookup_table_addresses = dedup_pubkeys(addresses);
        self
    }

    pub fn with_skip_preflight(mut self, skip_preflight: bool) -> Self {
        self.skip_preflight = skip_preflight;
        self
    }

    pub fn with_poll_interval(mut self, poll_interval: Duration) -> Self {
        self.poll_interval = poll_interval;
        self
    }

    pub fn with_rebroadcast_interval(mut self, rebroadcast_interval: Duration) -> Self {
        self.rebroadcast_interval = rebroadcast_interval;
        self
    }

    pub fn with_confirmation_timeout(mut self, confirmation_timeout: Duration) -> Self {
        self.confirmation_timeout = confirmation_timeout;
        self
    }

    fn send_transaction_config(&self) -> RpcSendTransactionConfig {
        RpcSendTransactionConfig {
            skip_preflight: self.skip_preflight,
            preflight_commitment: Some(self.commitment.commitment),
            ..RpcSendTransactionConfig::default()
        }
    }

    fn rebroadcast_transaction_config(&self) -> RpcSendTransactionConfig {
        RpcSendTransactionConfig {
            skip_preflight: true,
            preflight_commitment: Some(self.commitment.commitment),
            max_retries: Some(0),
            ..RpcSendTransactionConfig::default()
        }
    }

    fn effective_poll_interval(&self) -> Duration {
        self.poll_interval.max(MIN_POLL_INTERVAL)
    }
}

/// A compiled and signed v0 [`VersionedTransaction`] together with its prepared instructions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompiledV0Transaction {
    pub transaction: VersionedTransaction,
    pub prepared_instructions: Vec<Instruction>,
    pub prepended_compute_budget_count: usize,
    pub serialized_len: usize,
}

impl CompiledV0Transaction {
    fn reward_claim_index(&self, program: Pubkey) -> Option<u8> {
        let (claim, prefix) = self.prepared_instructions.split_last()?;
        if claim.program_id != program
            || !matches!(
                claim.data.as_slice(),
                [CLAIM_WINNER_LSTAKE_V2_DISCRIMINATOR | CLAIM_VERIFIER_LSTAKE_V2_DISCRIMINATOR]
            )
            || prefix.len() != self.prepended_compute_budget_count
            || prefix
                .iter()
                .any(|ix| ix.program_id != compute_budget::id())
        {
            return None;
        }
        // Decode failures against the programs in the signed message. Callers can
        // supply the prepared instructions and signed transaction independently.
        let VersionedMessage::V0(message) = &self.transaction.message else {
            return None;
        };
        if message.instructions.len() != self.prepared_instructions.len() {
            return None;
        }
        for (wire, ix) in message.instructions.iter().zip(&self.prepared_instructions) {
            let key = message
                .account_keys
                .get(usize::from(wire.program_id_index))?;
            if *key != ix.program_id || wire.data != ix.data {
                return None;
            }
        }
        u8::try_from(prefix.len()).ok()
    }
}

/// Details of a failed transaction simulation or on-chain execution.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransactionFailureDetails {
    pub signature: Option<Signature>,
    pub decoded: DecodedTransactionError,
    pub caller_instruction_index: Option<u8>,
}

impl std::fmt::Display for TransactionFailureDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.signature {
            Some(signature) => write!(f, "transaction {signature} failed: {}", self.decoded),
            None => write!(f, "{}", self.decoded),
        }
    }
}

impl std::error::Error for TransactionFailureDetails {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.decoded)
    }
}

/// Errors returned while loading lookup tables, compiling v0 messages, or confirming transactions.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TxSendError {
    #[error("address lookup table account {address} was not found")]
    LookupTableMissing { address: Pubkey },

    #[error("address lookup table account {address} has invalid owner {owner}")]
    LookupTableInvalidOwner { address: Pubkey, owner: Pubkey },

    #[error("failed to deserialize address lookup table {address}: {reason}")]
    LookupTableDeserialize { address: Pubkey, reason: String },

    #[error(
        "getMultipleAccounts returned {actual} lookup table accounts for {expected} requested addresses"
    )]
    LookupTableResponseLengthMismatch { expected: usize, actual: usize },

    #[error("failed to compile v0 message: {0}")]
    Compile(#[from] CompileError),

    #[error("failed to sign v0 transaction: {0}")]
    Signer(#[from] SignerError),

    #[error("failed to compute serialized v0 transaction size: {0}")]
    Serialize(String),

    #[error("v0 transaction size {serialized_len} exceeds packet limit {limit}")]
    TransactionTooLarge { serialized_len: usize, limit: usize },

    #[error("expected one winner or verifier claim for the configured auction program")]
    InvalidClaimInstruction,

    #[error("{0}")]
    TransactionFailed(#[source] Box<TransactionFailureDetails>),

    #[error(
        "transaction {} expired at block height {block_height} (last valid block height {last_valid_block_height})",
        .signature
    )]
    BlockhashExpired {
        signature: Box<Signature>,
        block_height: u64,
        last_valid_block_height: u64,
    },

    #[error(
        "transaction {} did not confirm within {timeout:?} (recent blockhash {recent_blockhash})",
        .signature
    )]
    ConfirmationTimeout {
        signature: Box<Signature>,
        timeout: Duration,
        recent_blockhash: Hash,
    },

    #[error("transaction {} confirmation cancelled", .signature)]
    Cancelled { signature: Box<Signature> },

    #[error("Solana RPC error: {0}")]
    Rpc(#[source] Box<RpcClientError>),
}

impl From<RpcClientError> for TxSendError {
    fn from(error: RpcClientError) -> Self {
        Self::Rpc(Box::new(error))
    }
}

impl TxSendError {
    pub fn decoded_transaction_error(&self) -> Option<&DecodedTransactionError> {
        match self {
            Self::TransactionFailed(details) => Some(&details.decoded),
            _ => None,
        }
    }

    pub fn caller_instruction_index(&self) -> Option<u8> {
        match self {
            Self::TransactionFailed(details) => details.caller_instruction_index,
            _ => None,
        }
    }

    pub fn auction_program_error(&self) -> Option<&AuctionProgramError> {
        self.decoded_transaction_error()
            .and_then(DecodedTransactionError::auction_program_error)
    }

    pub fn auction_error(&self) -> Option<AuctionError> {
        self.decoded_transaction_error()
            .and_then(DecodedTransactionError::auction_error)
    }

    /// Extracts an [`AuctionTransactionError`] using the wire instruction index when the
    /// failing instruction targeted the configured auction program.
    pub fn auction_transaction_error(&self) -> Option<AuctionTransactionError> {
        let decoded = self.decoded_transaction_error()?;
        let instruction_index = decoded.instruction_index()?;
        let error = decoded.auction_program_error()?.clone();
        Some(AuctionTransactionError {
            instruction_index,
            error,
        })
    }

    /// Extracts an [`AuctionTransactionError`] indexed relative to the caller's instruction slice
    /// (excluding any automatically prepended compute budget instructions).
    pub fn caller_auction_transaction_error(&self) -> Option<AuctionTransactionError> {
        let decoded = self.decoded_transaction_error()?;
        let instruction_index = self.caller_instruction_index()?;
        let error = decoded.auction_program_error()?.clone();
        Some(AuctionTransactionError {
            instruction_index,
            error,
        })
    }

    pub fn is_already_claimed(&self) -> bool {
        self.auction_error() == Some(AuctionError::RewardAlreadyClaimed)
    }

    pub fn is_claim_deadline_passed(&self) -> bool {
        self.auction_error() == Some(AuctionError::ClaimDeadlinePassed)
    }

    pub fn is_terminal_claim_error(&self) -> bool {
        self.is_already_claimed() || self.is_claim_deadline_passed()
    }

    pub fn is_blockhash_expired(&self) -> bool {
        matches!(self, Self::BlockhashExpired { .. })
    }
}

/// Deserializes an on-chain Address Lookup Table [`Account`] into an [`AddressLookupTableAccount`].
pub fn decode_address_lookup_table_account(
    address: Pubkey,
    account: &Account,
) -> Result<AddressLookupTableAccount, TxSendError> {
    let expected_owner = address_lookup_table_program::id();
    if account.owner != expected_owner {
        return Err(TxSendError::LookupTableInvalidOwner {
            address,
            owner: account.owner,
        });
    }
    let decoded = AddressLookupTable::deserialize(&account.data).map_err(|error| {
        TxSendError::LookupTableDeserialize {
            address,
            reason: error.to_string(),
        }
    })?;
    Ok(AddressLookupTableAccount {
        key: address,
        addresses: decoded.addresses.into_owned(),
    })
}

enum SignatureStatus {
    Missing,
    Pending,
    Complete(Result<Signature, TxSendError>),
}

#[derive(Clone, Copy)]
enum SendMode {
    Standard,
    RewardClaim { instruction_index: u8 },
}

/// Shared v0 + Address Lookup Table transaction compiler and block-height confirmation sender.
pub struct TxSender {
    rpc: Arc<RpcClient>,
    config: TxSendConfig,
    lookup_tables: RwLock<Option<Vec<AddressLookupTableAccount>>>,
    lookup_table_load_lock: AsyncMutex<()>,
}

const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<TxSender>();
    assert_send_sync::<TxSendError>();
    assert_send_sync::<TransactionFailureDetails>();
};

impl std::fmt::Debug for TxSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cached_lookup_table_count = self
            .lookup_tables
            .try_read()
            .ok()
            .and_then(|guard| guard.as_ref().map(Vec::len));
        f.debug_struct("TxSender")
            .field("rpc_url", &self.rpc.url())
            .field("config", &self.config)
            .field("cached_lookup_table_count", &cached_lookup_table_count)
            .finish_non_exhaustive()
    }
}

impl TxSender {
    pub fn new(rpc: RpcClient, config: TxSendConfig) -> Self {
        Self::from_shared_rpc(Arc::new(rpc), config)
    }

    pub fn from_shared_rpc(rpc: Arc<RpcClient>, config: TxSendConfig) -> Self {
        Self {
            rpc,
            config,
            lookup_tables: RwLock::new(None),
            lookup_table_load_lock: AsyncMutex::new(()),
        }
    }

    pub fn rpc(&self) -> &RpcClient {
        &self.rpc
    }

    pub fn shared_rpc(&self) -> &Arc<RpcClient> {
        &self.rpc
    }

    pub fn config(&self) -> &TxSendConfig {
        &self.config
    }

    /// Returns the currently cached lookup tables without making an RPC request.
    pub async fn cached_lookup_tables(&self) -> Option<Vec<AddressLookupTableAccount>> {
        self.lookup_tables.read().await.clone()
    }

    /// Overrides the cached lookup tables directly (useful for static tables or offline tests).
    pub async fn set_lookup_tables(&self, tables: Vec<AddressLookupTableAccount>) {
        *self.lookup_tables.write().await = Some(tables);
    }

    /// Returns cached lookup tables when available, or loads and caches them from RPC.
    pub async fn load_lookup_tables(&self) -> Result<Vec<AddressLookupTableAccount>, TxSendError> {
        if self.config.lookup_table_addresses.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(cached) = self.lookup_tables.read().await.as_ref() {
            return Ok(cached.clone());
        }
        let _load_guard = self.lookup_table_load_lock.lock().await;
        if let Some(cached) = self.lookup_tables.read().await.as_ref() {
            return Ok(cached.clone());
        }
        let fetched = self.fetch_lookup_tables_from_rpc().await?;
        let mut guard = self.lookup_tables.write().await;
        if let Some(cached) = guard.as_ref() {
            return Ok(cached.clone());
        }
        *guard = Some(fetched.clone());
        Ok(fetched)
    }

    /// Forces an RPC refresh of all configured Address Lookup Table accounts and updates the cache.
    pub async fn refresh_lookup_tables(
        &self,
    ) -> Result<Vec<AddressLookupTableAccount>, TxSendError> {
        if self.config.lookup_table_addresses.is_empty() {
            *self.lookup_tables.write().await = Some(Vec::new());
            return Ok(Vec::new());
        }
        let fetched = self.fetch_lookup_tables_from_rpc().await?;
        *self.lookup_tables.write().await = Some(fetched.clone());
        Ok(fetched)
    }

    async fn fetch_lookup_tables_from_rpc(
        &self,
    ) -> Result<Vec<AddressLookupTableAccount>, TxSendError> {
        let addresses = &self.config.lookup_table_addresses;
        let mut raw_accounts = Vec::with_capacity(addresses.len());
        for chunk in addresses.chunks(MAX_MULTIPLE_ACCOUNTS) {
            let fetched = self.rpc.get_multiple_accounts(chunk).await?;
            if fetched.len() != chunk.len() {
                return Err(TxSendError::LookupTableResponseLengthMismatch {
                    expected: chunk.len(),
                    actual: fetched.len(),
                });
            }
            raw_accounts.extend(fetched);
        }

        let mut tables = Vec::with_capacity(addresses.len());
        for (&address, maybe_account) in addresses.iter().zip(raw_accounts) {
            let account = maybe_account.ok_or(TxSendError::LookupTableMissing { address })?;
            tables.push(decode_address_lookup_table_account(address, &account)?);
        }
        Ok(tables)
    }

    /// Prepends configured compute budget instructions, compiles a v0 message against `lookup_tables`,
    /// signs the transaction, and validates that its wire size fits inside [`PACKET_DATA_SIZE`].
    pub fn compile_v0_transaction(
        &self,
        payer: &dyn Signer,
        instructions: &[Instruction],
        additional_signers: &[&dyn Signer],
        lookup_tables: &[AddressLookupTableAccount],
        recent_blockhash: Hash,
    ) -> Result<CompiledV0Transaction, TxSendError> {
        let (prepared_instructions, prepended_compute_budget_count) =
            prepend_compute_budget_instructions(instructions, self.config.compute_budget);
        let message = v0::Message::try_compile(
            &payer.pubkey(),
            &prepared_instructions,
            lookup_tables,
            recent_blockhash,
        )?;

        let mut unique_signers: Vec<&dyn Signer> = Vec::with_capacity(1 + additional_signers.len());
        unique_signers.push(payer);
        for &signer in additional_signers {
            let pubkey = signer.pubkey();
            if unique_signers
                .iter()
                .all(|existing| existing.pubkey() != pubkey)
            {
                unique_signers.push(signer);
            }
        }

        let transaction =
            VersionedTransaction::try_new(VersionedMessage::V0(message), &unique_signers)?;
        let serialized_len = bincode::serialized_size(&transaction)
            .map_err(|error| TxSendError::Serialize(error.to_string()))
            .and_then(|len| {
                usize::try_from(len).map_err(|error| TxSendError::Serialize(error.to_string()))
            })?;
        if serialized_len > PACKET_DATA_SIZE {
            return Err(TxSendError::TransactionTooLarge {
                serialized_len,
                limit: PACKET_DATA_SIZE,
            });
        }

        Ok(CompiledV0Transaction {
            transaction,
            prepared_instructions,
            prepended_compute_budget_count,
            serialized_len,
        })
    }

    /// Compiles, signs, sends, and confirms a v0 transaction using `last_valid_block_height`
    /// polling and periodic packet rebroadcasting.
    pub async fn send_and_confirm(
        &self,
        payer: &dyn Signer,
        instructions: &[Instruction],
        additional_signers: &[&dyn Signer],
    ) -> Result<Signature, TxSendError> {
        self.send_and_confirm_with_cancel(payer, instructions, additional_signers, None)
            .await
    }

    /// Same as [`TxSender::send_and_confirm`] with an optional cooperative cancellation flag.
    pub async fn send_and_confirm_with_cancel(
        &self,
        payer: &dyn Signer,
        instructions: &[Instruction],
        additional_signers: &[&dyn Signer],
        cancel: Option<&AtomicBool>,
    ) -> Result<Signature, TxSendError> {
        let lookup_tables = self.load_lookup_tables().await?;
        let (recent_blockhash, last_valid_block_height) = self
            .rpc
            .get_latest_blockhash_with_commitment(self.config.commitment)
            .await?;
        let compiled = self.compile_v0_transaction(
            payer,
            instructions,
            additional_signers,
            &lookup_tables,
            recent_blockhash,
        )?;
        self.send_and_confirm_compiled(&compiled, recent_blockhash, last_valid_block_height, cancel)
            .await
    }

    /// Sends an already-compiled v0 transaction and polls confirmation against `last_valid_block_height`
    /// (never `is_blockhash_valid`), rebroadcasting periodically to survive UDP/QUIC drops.
    pub async fn send_and_confirm_compiled(
        &self,
        compiled: &CompiledV0Transaction,
        recent_blockhash: Hash,
        last_valid_block_height: u64,
        cancel: Option<&AtomicBool>,
    ) -> Result<Signature, TxSendError> {
        self.send_compiled(
            compiled,
            recent_blockhash,
            last_valid_block_height,
            cancel,
            SendMode::Standard,
        )
        .await
    }

    /// Sends a single winner or verifier claim built by [`Self::compile_v0_transaction`].
    ///
    /// If RPC returns only text, the last program failure must name the configured
    /// auction program and include its error on the same line. A rebroadcast can
    /// also report that the reward was claimed or its deadline passed.
    ///
    /// # Errors
    /// Returns [`TxSendError::InvalidClaimInstruction`] for other instructions.
    /// Call [`TxSendError::is_terminal_claim_error`] to identify the two outcomes
    /// that end retries. Other errors have the same meaning as for
    /// [`Self::send_and_confirm_compiled`].
    pub async fn send_and_confirm_compiled_claim(
        &self,
        compiled: &CompiledV0Transaction,
        recent_blockhash: Hash,
        last_valid_block_height: u64,
        cancel: Option<&AtomicBool>,
    ) -> Result<Signature, TxSendError> {
        let instruction_index = compiled
            .reward_claim_index(self.config.auction_program_id)
            .ok_or(TxSendError::InvalidClaimInstruction)?;
        self.send_compiled(
            compiled,
            recent_blockhash,
            last_valid_block_height,
            cancel,
            SendMode::RewardClaim { instruction_index },
        )
        .await
    }

    async fn send_compiled(
        &self,
        compiled: &CompiledV0Transaction,
        recent_blockhash: Hash,
        last_valid_block_height: u64,
        cancel: Option<&AtomicBool>,
        mode: SendMode,
    ) -> Result<Signature, TxSendError> {
        let send_config = self.config.send_transaction_config();
        let rebroadcast_config = self.config.rebroadcast_transaction_config();
        let poll_interval = self.config.effective_poll_interval();
        let signature = self
            .rpc
            .send_transaction_with_config(&compiled.transaction, send_config)
            .await
            .map_err(|error| self.decode_rpc_send_error(error, compiled, mode))?;
        let mut last_broadcast = Instant::now();

        let confirmation = async {
            loop {
                let pending = match self
                    .check_signature_status(
                        signature,
                        &compiled.prepared_instructions,
                        compiled.prepended_compute_budget_count,
                    )
                    .await
                {
                    Ok(SignatureStatus::Complete(outcome)) => return outcome,
                    Ok(SignatureStatus::Pending) => true,
                    Ok(SignatureStatus::Missing) => false,
                    Err(error) => {
                        log::debug!(
                            "transient RPC error polling signature status for {signature}: {error}"
                        );
                        false
                    }
                };

                if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                    return Err(TxSendError::Cancelled {
                        signature: Box::new(signature),
                    });
                }
                // A landed transaction can reach the requested commitment after its
                // blockhash expires. Only a missing signature can expire here.
                if pending {
                    sleep(poll_interval).await;
                    continue;
                }

                match self
                    .rpc
                    .get_block_height_with_commitment(self.config.commitment)
                    .await
                {
                    Ok(block_height) if block_height > last_valid_block_height => {
                        match self
                            .check_signature_status(
                                signature,
                                &compiled.prepared_instructions,
                                compiled.prepended_compute_budget_count,
                            )
                            .await
                        {
                            Ok(SignatureStatus::Complete(outcome)) => return outcome,
                            Ok(SignatureStatus::Pending) => {}
                            Ok(SignatureStatus::Missing) => {
                                return Err(TxSendError::BlockhashExpired {
                                    signature: Box::new(signature),
                                    block_height,
                                    last_valid_block_height,
                                });
                            }
                            Err(error) => {
                                log::debug!(
                                    "transient RPC error on final signature status check for {signature}: {error}"
                                );
                            }
                        }
                        sleep(poll_interval).await;
                        continue;
                    }
                    Ok(_) => {}
                    Err(error) => {
                        log::debug!(
                            "transient RPC error polling block height for {signature}: {error}"
                        );
                    }
                }

                sleep(poll_interval).await;
                if last_broadcast.elapsed() >= self.config.rebroadcast_interval {
                    if matches!(mode, SendMode::RewardClaim { .. })
                        && cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
                    {
                        return Err(TxSendError::Cancelled {
                            signature: Box::new(signature),
                        });
                    }
                    if let Err(error) = self
                        .rpc
                        .send_transaction_with_config(&compiled.transaction, rebroadcast_config)
                        .await
                    {
                        if let SendMode::RewardClaim { .. } = mode {
                            let error = self.decode_rpc_send_error(error, compiled, mode);
                            if error.is_terminal_claim_error() {
                                return Err(error);
                            }
                            log::debug!("claim rebroadcast failed for {signature}: {error}");
                        } else {
                            log::debug!(
                                "transient RPC error rebroadcasting transaction {signature}: {error}"
                            );
                        }
                    }
                    last_broadcast = Instant::now();
                }
            }
        };

        match timeout(self.config.confirmation_timeout, confirmation).await {
            Ok(result) => result,
            Err(_) => Err(TxSendError::ConfirmationTimeout {
                signature: Box::new(signature),
                timeout: self.config.confirmation_timeout,
                recent_blockhash,
            }),
        }
    }

    async fn check_signature_status(
        &self,
        signature: Signature,
        prepared_instructions: &[Instruction],
        prepended_count: usize,
    ) -> Result<SignatureStatus, Box<RpcClientError>> {
        let statuses = self
            .rpc
            .get_signature_statuses(&[signature])
            .await
            .map_err(Box::new)?;
        let [status]: [_; 1] = statuses.value.try_into().map_err(|_| {
            RpcClientError::from(RpcClientErrorKind::Custom(
                "expected one status from getSignatureStatuses".into(),
            ))
        })?;
        let Some(status) = status else {
            return Ok(SignatureStatus::Missing);
        };
        if !status.satisfies_commitment(self.config.commitment) {
            return Ok(SignatureStatus::Pending);
        }
        let outcome = match status.err {
            Some(tx_error) => Err(self.build_transaction_failed_error(
                Some(signature),
                tx_error,
                prepared_instructions,
                prepended_count,
            )),
            None => Ok(signature),
        };
        Ok(SignatureStatus::Complete(outcome))
    }

    fn build_transaction_failed_error(
        &self,
        signature: Option<Signature>,
        tx_error: TransactionError,
        prepared_instructions: &[Instruction],
        prepended_count: usize,
    ) -> TxSendError {
        let decoded = decode_transaction_error_with_instructions(
            tx_error,
            prepared_instructions,
            self.config.auction_program_id,
        );
        let caller_instruction_index = decoded.instruction_index().and_then(|wire_idx| {
            let prepended = u8::try_from(prepended_count).ok()?;
            wire_idx.checked_sub(prepended)
        });
        TxSendError::TransactionFailed(Box::new(TransactionFailureDetails {
            signature,
            decoded,
            caller_instruction_index,
        }))
    }

    fn decode_rpc_send_error(
        &self,
        error: RpcClientError,
        compiled: &CompiledV0Transaction,
        mode: SendMode,
    ) -> TxSendError {
        let prepared_instructions = &compiled.prepared_instructions;
        let prepended_count = compiled.prepended_compute_budget_count;
        if let Some(tx_error) = error.get_transaction_error() {
            return self.build_transaction_failed_error(
                None,
                tx_error,
                prepared_instructions,
                prepended_count,
            );
        }
        let custom_error = match mode {
            SendMode::Standard => extract_custom_error_from_rpc_message(
                &error,
                prepared_instructions,
                self.config.auction_program_id,
            ),
            SendMode::RewardClaim { instruction_index } => claim_error_from_rpc_message(
                &error,
                instruction_index,
                self.config.auction_program_id,
            )
            .map(|code| (instruction_index, code)),
        };
        if let Some((wire_idx, code)) = custom_error {
            return self.build_transaction_failed_error(
                None,
                TransactionError::InstructionError(wire_idx, InstructionError::Custom(code)),
                prepared_instructions,
                prepended_count,
            );
        }
        TxSendError::Rpc(Box::new(error))
    }
}

fn parse_instruction_index_from_rpc_message(message: &str) -> Option<Result<u8, ()>> {
    let (_, after_prefix) = message.split_once("Error processing Instruction ")?;
    let Some((digits, _)) = after_prefix.split_once(':') else {
        return Some(Err(()));
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(Err(()));
    }
    Some(digits.parse::<u8>().map_err(|_| ()))
}

fn rpc_error_message(error: &RpcClientError) -> Option<&str> {
    match error.kind() {
        RpcClientErrorKind::RpcError(
            RpcError::RpcResponseError { message, .. } | RpcError::ForUser(message),
        )
        | RpcClientErrorKind::Custom(message) => Some(message),
        _ => None,
    }
}

fn claim_error_from_rpc_message(
    error: &RpcClientError,
    instruction_index: u8,
    auction_program_id: Pubkey,
) -> Option<u32> {
    let message = rpc_error_message(error)?;
    if let Some(index) = parse_instruction_index_from_rpc_message(message)
        && index != Ok(instruction_index)
    {
        return None;
    }
    // A nested program can fail first with a completely different custom code.
    let (program, failure) = message.lines().rev().find_map(|line| {
        let line = line.trim();
        let line = line
            .strip_prefix("Transaction simulation failed: ")
            .unwrap_or(line);
        let line = match line.strip_prefix("Error processing Instruction ") {
            Some(rest) => rest.split_once(": ")?.1,
            None => line,
        };
        line.strip_prefix("Program ")?.split_once(" failed:")
    })?;
    if program.trim().parse::<Pubkey>().ok()? != auction_program_id {
        return None;
    }
    let failure = failure.trim();
    if let Some(hex) = failure.strip_prefix("custom program error: 0x") {
        return u32::from_str_radix(hex, 16).ok();
    }
    [
        AuctionError::RewardAlreadyClaimed,
        AuctionError::ClaimDeadlinePassed,
    ]
    .into_iter()
    .find(|err| failure == err.name() || failure == err.message())
    .map(|err| err.code())
}

fn extract_custom_error_from_rpc_message(
    error: &RpcClientError,
    prepared_instructions: &[Instruction],
    auction_program_id: Pubkey,
) -> Option<(u8, u32)> {
    let message = rpc_error_message(error)?;

    let marker = "custom program error: 0x";
    let hex_start = message.find(marker)? + marker.len();
    let hex_digits: String = message[hex_start..]
        .chars()
        .take_while(|ch| ch.is_ascii_hexdigit())
        .collect();
    if hex_digits.is_empty() {
        return None;
    }
    let code = u32::from_str_radix(&hex_digits, 16).ok()?;

    let wire_idx = match parse_instruction_index_from_rpc_message(message) {
        Some(Ok(idx)) => {
            if prepared_instructions.get(usize::from(idx))?.program_id != auction_program_id {
                return None;
            }
            idx
        }
        Some(Err(())) => return None,
        None => {
            let has_other_program = prepared_instructions.iter().any(|ix| {
                ix.program_id != auction_program_id && ix.program_id != compute_budget::id()
            });
            if has_other_program {
                return None;
            }
            let auction_idx = prepared_instructions
                .iter()
                .position(|ix| ix.program_id == auction_program_id)?;
            u8::try_from(auction_idx).ok()?
        }
    };

    Some((wire_idx, code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;

    use ambient_auction_api::VerificationVerdictV2;
    use async_trait::async_trait;
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    use serde_json::{Value, json};
    use solana_account_decoder_client_types::{UiAccount, UiAccountData, UiAccountEncoding};
    use solana_address_lookup_table_interface::state::LookupTableMeta;
    use solana_rpc_client::rpc_client::RpcClientConfig;
    use solana_rpc_client::rpc_sender::{RpcSender, RpcTransportStats};
    use solana_rpc_client_api::{
        request::{RpcRequest, RpcResponseErrorData},
        response::{
            Response as RpcResponse, RpcBlockhash, RpcResponseContext, RpcSimulateTransactionResult,
        },
    };
    use solana_sdk::{
        message::Message as LegacyMessage, signature::Keypair,
        transaction::Transaction as LegacyTransaction,
    };

    use crate::sdk::{
        claim_winner_lstake_v2, finalize_disputed_bundle_verification_v2,
        find_bundle_verification_dispute_v2, find_config_policy_v2, packed_ed25519_instruction,
    };

    struct RecordedSentTx {
        raw_bytes: Vec<u8>,
        transaction: VersionedTransaction,
        config: Value,
    }

    enum MockSignatureStatus {
        EmptyReply,
        NotFound,
        Confirmed(Result<(), TransactionError>),
        Processed(Result<(), TransactionError>),
        RpcError(String),
    }

    struct MockRpcState {
        latest_blockhash: Hash,
        last_valid_block_height: u64,
        block_height: AtomicUsize,
        get_block_height_calls: AtomicUsize,
        height_requested: AtomicBool,
        is_blockhash_valid_calls: AtomicUsize,
        get_multiple_accounts_calls: AtomicUsize,
        accounts: Mutex<HashMap<Pubkey, Account>>,
        truncate_multiple_accounts: Mutex<Option<usize>>,
        multiple_accounts_gate: Mutex<Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>>,
        preflight_error: Mutex<Option<TransactionError>>,
        custom_rpc_message_error: Mutex<Option<String>>,
        rebroadcast_error: Mutex<Option<String>>,
        block_height_errors: Mutex<VecDeque<String>>,
        signature_statuses: Mutex<VecDeque<MockSignatureStatus>>,
        sent_transactions: Mutex<Vec<RecordedSentTx>>,
    }

    impl MockRpcState {
        fn new() -> Self {
            Self {
                latest_blockhash: Hash::new_from_array([0x5a; 32]),
                last_valid_block_height: 500,
                block_height: AtomicUsize::new(490),
                get_block_height_calls: AtomicUsize::new(0),
                height_requested: AtomicBool::new(false),
                is_blockhash_valid_calls: AtomicUsize::new(0),
                get_multiple_accounts_calls: AtomicUsize::new(0),
                accounts: Mutex::new(HashMap::new()),
                truncate_multiple_accounts: Mutex::new(None),
                multiple_accounts_gate: Mutex::new(None),
                preflight_error: Mutex::new(None),
                custom_rpc_message_error: Mutex::new(None),
                rebroadcast_error: Mutex::new(None),
                block_height_errors: Mutex::new(VecDeque::new()),
                signature_statuses: Mutex::new(VecDeque::new()),
                sent_transactions: Mutex::new(Vec::new()),
            }
        }

        fn insert_lookup_table(&self, address: Pubkey, addresses: Vec<Pubkey>) {
            let data = AddressLookupTable {
                meta: LookupTableMeta::default(),
                addresses: Cow::Owned(addresses),
            }
            .serialize_for_tests()
            .expect("serialize lookup table");
            self.accounts.lock().unwrap().insert(
                address,
                Account {
                    lamports: 1_000_000,
                    data,
                    owner: address_lookup_table_program::id(),
                    executable: false,
                    rent_epoch: 0,
                },
            );
        }
    }

    #[derive(Clone)]
    struct SharedMockRpcSender(Arc<MockRpcState>);

    fn encode_ui_account(account: &Account) -> UiAccount {
        UiAccount {
            lamports: account.lamports,
            data: UiAccountData::Binary(
                BASE64_STANDARD.encode(&account.data),
                UiAccountEncoding::Base64,
            ),
            owner: account.owner.to_string(),
            executable: account.executable,
            rent_epoch: account.rent_epoch,
            space: Some(account.data.len() as u64),
        }
    }

    #[async_trait]
    impl RpcSender for SharedMockRpcSender {
        async fn send(&self, request: RpcRequest, params: Value) -> Result<Value, RpcClientError> {
            let context = RpcResponseContext {
                slot: 100,
                api_version: None,
            };
            match request {
                RpcRequest::GetMultipleAccounts => {
                    self.0
                        .get_multiple_accounts_calls
                        .fetch_add(1, Ordering::Relaxed);
                    let gate = self.0.multiple_accounts_gate.lock().unwrap().take();
                    if let Some((entered, release)) = gate {
                        entered.notify_one();
                        release.notified().await;
                    }
                    let keys = params[0].as_array().expect("pubkey list");
                    let accounts = self.0.accounts.lock().unwrap();
                    let mut values: Vec<Option<UiAccount>> = keys
                        .iter()
                        .map(|item| {
                            let key: Pubkey = item.as_str().unwrap().parse().unwrap();
                            accounts.get(&key).map(encode_ui_account)
                        })
                        .collect();
                    if let Some(limit) = self.0.truncate_multiple_accounts.lock().unwrap().take() {
                        values.truncate(limit);
                    }
                    Ok(json!(RpcResponse {
                        context,
                        value: values,
                    }))
                }
                RpcRequest::GetLatestBlockhash => Ok(json!(RpcResponse {
                    context,
                    value: RpcBlockhash {
                        blockhash: self.0.latest_blockhash.to_string(),
                        last_valid_block_height: self.0.last_valid_block_height,
                    },
                })),
                RpcRequest::GetBlockHeight => {
                    self.0.height_requested.store(true, Ordering::Relaxed);
                    self.0
                        .get_block_height_calls
                        .fetch_add(1, Ordering::Relaxed);
                    if let Some(msg) = self.0.block_height_errors.lock().unwrap().pop_front() {
                        return Err(RpcClientError::new_with_request(
                            RpcClientErrorKind::Custom(msg),
                            RpcRequest::GetBlockHeight,
                        ));
                    }
                    Ok(json!(self.0.block_height.load(Ordering::Relaxed) as u64))
                }
                RpcRequest::IsBlockhashValid => {
                    self.0
                        .is_blockhash_valid_calls
                        .fetch_add(1, Ordering::Relaxed);
                    Ok(json!(RpcResponse {
                        context,
                        value: true,
                    }))
                }
                RpcRequest::SendTransaction => {
                    if params[1]["skipPreflight"] == true
                        && let Some(msg) = self.0.rebroadcast_error.lock().unwrap().take()
                    {
                        return Err(RpcClientError::new_with_request(
                            RpcClientErrorKind::RpcError(RpcError::ForUser(msg)),
                            RpcRequest::SendTransaction,
                        ));
                    }
                    if let Some(tx_err) = self.0.preflight_error.lock().unwrap().take() {
                        return Err(RpcClientError::new_with_request(
                            RpcClientErrorKind::RpcError(RpcError::RpcResponseError {
                                code: -32002,
                                message: "Transaction simulation failed".to_string(),
                                data: RpcResponseErrorData::SendTransactionPreflightFailure(
                                    RpcSimulateTransactionResult {
                                        err: Some(tx_err),
                                        logs: None,
                                        accounts: None,
                                        units_consumed: None,
                                        return_data: None,
                                        inner_instructions: None,
                                        replacement_blockhash: None,
                                        loaded_accounts_data_size: None,
                                    },
                                ),
                            }),
                            RpcRequest::SendTransaction,
                        ));
                    }
                    if let Some(msg) = self.0.custom_rpc_message_error.lock().unwrap().take() {
                        return Err(RpcClientError::new_with_request(
                            RpcClientErrorKind::RpcError(RpcError::ForUser(msg)),
                            RpcRequest::SendTransaction,
                        ));
                    }
                    let encoded = params[0].as_str().expect("base64 transaction");
                    let raw_bytes = BASE64_STANDARD.decode(encoded).expect("valid base64");
                    let transaction: VersionedTransaction =
                        bincode::deserialize(&raw_bytes).expect("valid v0 transaction");
                    let signature = transaction.signatures[0];
                    self.0
                        .sent_transactions
                        .lock()
                        .unwrap()
                        .push(RecordedSentTx {
                            raw_bytes,
                            transaction,
                            config: params[1].clone(),
                        });
                    Ok(json!(signature.to_string()))
                }
                RpcRequest::GetSignatureStatuses => {
                    let status = self
                        .0
                        .signature_statuses
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or(MockSignatureStatus::Confirmed(Ok(())));
                    let value = match status {
                        MockSignatureStatus::EmptyReply => {
                            return Ok(json!({ "context": context, "value": [] }));
                        }
                        MockSignatureStatus::NotFound => Value::Null,
                        MockSignatureStatus::Confirmed(Ok(())) => json!({
                            "slot": 100,
                            "confirmations": null,
                            "status": { "Ok": null },
                            "err": null,
                            "confirmationStatus": "finalized",
                        }),
                        MockSignatureStatus::Confirmed(Err(tx_err)) => json!({
                            "slot": 100,
                            "confirmations": 1,
                            "status": { "Err": tx_err },
                            "err": tx_err,
                            "confirmationStatus": "confirmed",
                        }),
                        MockSignatureStatus::Processed(Ok(())) => json!({
                            "slot": 100,
                            "confirmations": 0,
                            "status": { "Ok": null },
                            "err": null,
                            "confirmationStatus": "processed",
                        }),
                        MockSignatureStatus::Processed(Err(tx_err)) => json!({
                            "slot": 100,
                            "confirmations": 0,
                            "status": { "Err": tx_err },
                            "err": tx_err,
                            "confirmationStatus": "processed",
                        }),
                        MockSignatureStatus::RpcError(msg) => {
                            return Err(RpcClientError::new_with_request(
                                RpcClientErrorKind::Custom(msg),
                                RpcRequest::GetSignatureStatuses,
                            ));
                        }
                    };
                    Ok(json!(RpcResponse {
                        context,
                        value: vec![value],
                    }))
                }
                other => panic!("unexpected RPC request in test: {other:?}"),
            }
        }

        fn get_transport_stats(&self) -> RpcTransportStats {
            RpcTransportStats::default()
        }

        fn url(&self) -> String {
            "mock://tx-sender".to_string()
        }
    }

    fn build_mock_tx_sender(config: TxSendConfig) -> (TxSender, Arc<MockRpcState>) {
        let state = Arc::new(MockRpcState::new());
        let rpc = RpcClient::new_sender(
            SharedMockRpcSender(Arc::clone(&state)),
            RpcClientConfig::with_commitment(config.commitment),
        );
        (TxSender::new(rpc, config), state)
    }

    #[test]
    fn v0_lookup_table_compression_shrinks_four_page_disputed_finalize_below_1000_bytes() {
        let payer = Keypair::new();
        let verifier_a = Keypair::new();
        let verifier_b = Keypair::new();
        let message = [42u8; 232];
        let verify_ix = packed_ed25519_instruction(
            &[
                (verifier_a.pubkey(), verifier_a.sign_message(&message)),
                (verifier_b.pubkey(), verifier_b.sign_message(&message)),
            ],
            &message,
        )
        .unwrap();

        let escrow = Pubkey::new_unique();
        let winner = Pubkey::new_unique();
        let requester_refund = Pubkey::new_unique();
        let bond_refund = Pubkey::new_unique();
        let pages: Vec<(Pubkey, Pubkey)> = (0..4)
            .map(|_| (Pubkey::new_unique(), Pubkey::new_unique()))
            .collect();

        let finalize_ix = finalize_disputed_bundle_verification_v2(
            crate::ID,
            payer.pubkey(),
            escrow,
            winner,
            requester_refund,
            bond_refund,
            [7; 32],
            10,
            50,
            VerificationVerdictV2::Verified,
            0b011,
            &pages,
        );

        // Legacy transaction with the same 4-page disputed finalize exceeds PACKET_DATA_SIZE (1,297 > 1,232).
        let legacy_tx = LegacyTransaction::new_unsigned(LegacyMessage::new(
            &[
                ComputeBudgetInstruction::set_compute_unit_limit(400_000),
                ComputeBudgetInstruction::set_compute_unit_price(5_000),
                verify_ix.clone(),
                finalize_ix.clone(),
            ],
            Some(&payer.pubkey()),
        ));
        let legacy_size = bincode::serialize(&legacy_tx).unwrap().len();
        assert_eq!(legacy_size, 1297);
        assert!(legacy_size > PACKET_DATA_SIZE);

        let mut alt_addresses = vec![
            crate::ID,
            find_config_policy_v2(crate::ID),
            find_bundle_verification_dispute_v2(crate::ID, escrow),
            solana_sdk::sysvar::instructions::ID,
            solana_sdk::incinerator::ID,
            solana_sdk::ed25519_program::id(),
            compute_budget::id(),
            escrow,
            winner,
            requester_refund,
            bond_refund,
        ];
        for (staging, canonical) in &pages {
            alt_addresses.push(*staging);
            alt_addresses.push(*canonical);
        }
        let lookup_table = AddressLookupTableAccount {
            key: Pubkey::new_unique(),
            addresses: alt_addresses,
        };

        let config = TxSendConfig::default()
            .with_compute_unit_limit(400_000)
            .with_compute_unit_price(5_000);
        let (sender, _) = build_mock_tx_sender(config);
        let compiled = sender
            .compile_v0_transaction(
                &payer,
                &[verify_ix, finalize_ix],
                &[],
                &[lookup_table],
                Hash::new_unique(),
            )
            .expect("v0 message with ALT must fit inside packet limit");

        assert!(
            compiled.serialized_len < 1000,
            "expected ALT-compressed v0 transaction < 1000 bytes, got {}",
            compiled.serialized_len
        );
        assert_eq!(compiled.prepended_compute_budget_count, 2);
        assert_eq!(compiled.prepared_instructions.len(), 4);
    }

    #[test]
    fn compute_budget_injection_prepends_in_order_and_skips_existing_instructions() {
        let dummy_ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };
        let config = ComputeBudgetConfig::new(Some(350_000), Some(7_500));

        let (prepared, prepended) =
            prepend_compute_budget_instructions(std::slice::from_ref(&dummy_ix), config);
        assert_eq!(prepended, 2);
        assert_eq!(prepared.len(), 3);
        assert_eq!(
            prepared[0],
            ComputeBudgetInstruction::set_compute_unit_limit(350_000)
        );
        assert_eq!(
            prepared[1],
            ComputeBudgetInstruction::set_compute_unit_price(7_500)
        );
        assert_eq!(prepared[2], dummy_ix);

        // Caller already supplied a custom CU limit; only CU price is prepended.
        let caller_limit = ComputeBudgetInstruction::set_compute_unit_limit(600_000);
        let (prepared_partial, prepended_partial) =
            prepend_compute_budget_instructions(&[caller_limit.clone(), dummy_ix.clone()], config);
        assert_eq!(prepended_partial, 1);
        assert_eq!(
            prepared_partial,
            vec![
                ComputeBudgetInstruction::set_compute_unit_price(7_500),
                caller_limit,
                dummy_ix,
            ]
        );
    }

    #[tokio::test]
    async fn send_and_confirm_caches_lookup_tables_resends_dropped_packets_and_checks_block_height()
    {
        let payer = Keypair::new();
        let vote_authority = Keypair::new();
        let escrow = Pubkey::new_unique();
        let vote_account = Pubkey::new_unique();
        let alt_key = Pubkey::new_unique();

        let config = TxSendConfig::processed()
            .with_compute_unit_limit(200_000)
            .with_compute_unit_price(1_000)
            .with_lookup_table_addresses([alt_key, alt_key])
            .with_poll_interval(Duration::from_millis(5))
            .with_rebroadcast_interval(Duration::from_millis(5));
        let (sender, state) = build_mock_tx_sender(config);
        state.insert_lookup_table(
            alt_key,
            vec![
                crate::ID,
                find_config_policy_v2(crate::ID),
                solana_vote_interface::program::ID,
                escrow,
                vote_account,
            ],
        );

        // Two pending polls trigger a packet resend before confirmation on the third poll.
        *state.signature_statuses.lock().unwrap() = VecDeque::from([
            MockSignatureStatus::NotFound,
            MockSignatureStatus::NotFound,
            MockSignatureStatus::Confirmed(Ok(())),
        ]);

        let claim_ix =
            claim_winner_lstake_v2(crate::ID, escrow, vote_account, vote_authority.pubkey());
        let sig = sender
            .send_and_confirm(&payer, std::slice::from_ref(&claim_ix), &[&vote_authority])
            .await
            .expect("transaction should confirm after rebroadcast");

        assert_eq!(
            state.is_blockhash_valid_calls.load(Ordering::Relaxed),
            0,
            "TxSender must never call is_blockhash_valid"
        );
        assert!(
            state.get_block_height_calls.load(Ordering::Relaxed) >= 2,
            "TxSender must check get_block_height_with_commitment while pending"
        );
        assert_eq!(
            state.get_multiple_accounts_calls.load(Ordering::Relaxed),
            1,
            "lookup table must be fetched once"
        );
        let sent_count = state.sent_transactions.lock().unwrap().len();
        assert!(
            sent_count >= 2,
            "TxSender must rebroadcast pending transaction after rebroadcast_interval, sent {sent_count}"
        );
        assert_eq!(
            state.sent_transactions.lock().unwrap()[0]
                .transaction
                .signatures[0],
            sig
        );
        assert!(
            state.sent_transactions.lock().unwrap()[0].raw_bytes.len() < 400,
            "ALT-compressed claim must be compact"
        );

        // Second send reuses the cached lookup table without calling GetMultipleAccounts again.
        let _ = sender
            .send_and_confirm(&payer, &[claim_ix], &[&vote_authority])
            .await
            .unwrap();
        assert_eq!(state.get_multiple_accounts_calls.load(Ordering::Relaxed), 1);

        // Explicit refresh_lookup_tables re-fetches from RPC.
        let refreshed = sender.refresh_lookup_tables().await.unwrap();
        assert_eq!(refreshed.len(), 1);
        assert_eq!(state.get_multiple_accounts_calls.load(Ordering::Relaxed), 2);
    }

    #[tokio::test]
    async fn send_and_confirm_expires_when_block_height_exceeds_last_valid_block_height() {
        let payer = Keypair::new();
        let ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![42],
        };
        let config = TxSendConfig::processed().with_poll_interval(Duration::from_millis(2));
        let (sender, state) = build_mock_tx_sender(config);
        state.block_height.store(501, Ordering::Relaxed);
        *state.signature_statuses.lock().unwrap() =
            VecDeque::from([MockSignatureStatus::NotFound, MockSignatureStatus::NotFound]);

        let err = sender
            .send_and_confirm(&payer, &[ix], &[])
            .await
            .expect_err("must expire once block_height > last_valid_block_height");
        assert!(err.is_blockhash_expired());
        assert_eq!(state.is_blockhash_valid_calls.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn typed_auction_error_extracted_from_preflight_onchain_and_log_failures() {
        let payer = Keypair::new();
        let claim_ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };
        let config = TxSendConfig::default()
            .with_compute_unit_limit(200_000)
            .with_compute_unit_price(1_000);
        let (sender, state) = build_mock_tx_sender(config);

        // 1. Structured preflight failure at wire index 2 (after 2 compute budget instructions).
        *state.preflight_error.lock().unwrap() = Some(TransactionError::InstructionError(
            2,
            InstructionError::Custom(AuctionError::RewardAlreadyClaimed.code()),
        ));
        let preflight_err = sender
            .send_and_confirm(&payer, std::slice::from_ref(&claim_ix), &[])
            .await
            .unwrap_err();
        assert!(preflight_err.is_already_claimed());
        assert!(preflight_err.is_terminal_claim_error());
        assert_eq!(
            preflight_err.auction_error(),
            Some(AuctionError::RewardAlreadyClaimed)
        );
        assert_eq!(
            preflight_err
                .auction_transaction_error()
                .unwrap()
                .instruction_index,
            2
        );
        assert_eq!(
            preflight_err
                .caller_auction_transaction_error()
                .unwrap()
                .instruction_index,
            0
        );

        // 2. Confirmed on-chain failure at wire index 2.
        *state.signature_statuses.lock().unwrap() =
            VecDeque::from([MockSignatureStatus::Confirmed(Err(
                TransactionError::InstructionError(
                    2,
                    InstructionError::Custom(AuctionError::VerificationDeadlinePassed.code()),
                ),
            ))]);
        let onchain_err = sender
            .send_and_confirm(&payer, std::slice::from_ref(&claim_ix), &[])
            .await
            .unwrap_err();
        assert_eq!(
            onchain_err.auction_error(),
            Some(AuctionError::VerificationDeadlinePassed)
        );
        assert_eq!(onchain_err.caller_instruction_index(), Some(0));

        // 3. Fallback custom hex code in RPC simulation message when structured err is absent.
        *state.custom_rpc_message_error.lock().unwrap() = Some(format!(
            "Simulation failed: custom program error: 0x{:x}",
            AuctionError::ClaimDeadlinePassed.code()
        ));
        let log_err = sender
            .send_and_confirm(&payer, &[claim_ix], &[])
            .await
            .unwrap_err();
        assert!(log_err.is_claim_deadline_passed());
        assert!(log_err.is_terminal_claim_error());
    }

    fn compiled_claim() -> (TxSender, Arc<MockRpcState>, CompiledV0Transaction) {
        let payer = Keypair::new();
        let program = Pubkey::new_unique();
        let claim = claim_winner_lstake_v2(
            program,
            Pubkey::new_unique(),
            Pubkey::new_unique(),
            payer.pubkey(),
        );
        let config = TxSendConfig::default()
            .with_auction_program_id(program)
            .with_compute_unit_limit(200_000)
            .with_compute_unit_price(1_000)
            .with_poll_interval(Duration::from_millis(10))
            .with_rebroadcast_interval(Duration::ZERO);
        let (sender, state) = build_mock_tx_sender(config);
        let compiled = sender
            .compile_v0_transaction(&payer, &[claim], &[], &[], state.latest_blockhash)
            .unwrap();
        (sender, state, compiled)
    }

    #[tokio::test]
    async fn claim_requires_the_error_on_the_failing_auction_program_line() {
        let (sender, state, compiled) = compiled_claim();
        let program = sender.config().auction_program_id;
        let other = Pubkey::new_unique();
        for message in [
            format!(
                "Program {other} failed: unknown\nProgram log: Program {program} failed: custom program error: 0x2d"
            ),
            format!("Program {other} failed: custom program error: 0x2d"),
            "Simulation failed: custom program error: 0x44".to_owned(),
            format!(
                "Program {other} failed: custom program error: 0x2d\nProgram {program} failed: unknown"
            ),
            format!(
                "Program {program} failed: RewardAlreadyClaimed\nProgram {other} failed: unknown"
            ),
            format!(
                "Error processing Instruction 0: Program {program} failed: custom program error: 0x44"
            ),
        ] {
            *state.custom_rpc_message_error.lock().unwrap() = Some(message.clone());
            let err = sender
                .send_and_confirm_compiled_claim(
                    &compiled,
                    state.latest_blockhash,
                    state.last_valid_block_height,
                    None,
                )
                .await
                .unwrap_err();
            assert!(!err.is_terminal_claim_error(), "misattributed {message}");
        }
        for failure in [
            "custom program error: 0x44",
            "ClaimDeadlinePassed",
            "Claim deadline has passed",
        ] {
            *state.custom_rpc_message_error.lock().unwrap() = Some(format!(
                "Program {other} failed: custom program error: 0x2d\nProgram {program} failed: {failure}"
            ));
            let err = sender
                .send_and_confirm_compiled_claim(
                    &compiled,
                    state.latest_blockhash,
                    state.last_valid_block_height,
                    None,
                )
                .await
                .unwrap_err();
            assert!(err.is_claim_deadline_passed());
            assert_eq!(err.caller_instruction_index(), Some(0));
        }
    }

    #[tokio::test]
    async fn claim_rejects_a_different_signed_transaction_before_sending() {
        let (sender, state, mut compiled) = compiled_claim();
        let (_, _, other) = compiled_claim();
        compiled.transaction = other.transaction;
        let result = sender
            .send_and_confirm_compiled_claim(
                &compiled,
                state.latest_blockhash,
                state.last_valid_block_height,
                None,
            )
            .await;
        assert!(matches!(result, Err(TxSendError::InvalidClaimInstruction)));
        assert!(state.sent_transactions.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn claim_cancellation_during_height_lookup_stops_rebroadcast() {
        let (sender, state, compiled) = compiled_claim();
        state
            .signature_statuses
            .lock()
            .unwrap()
            .push_back(MockSignatureStatus::NotFound);
        let result = sender
            .send_and_confirm_compiled_claim(
                &compiled,
                state.latest_blockhash,
                state.last_valid_block_height,
                Some(&state.height_requested),
            )
            .await;
        assert!(matches!(result, Err(TxSendError::Cancelled { .. })));
        assert_eq!(state.sent_transactions.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn claim_rebroadcast_only_stops_on_an_attributed_terminal_error() {
        let (sender, state, compiled) = compiled_claim();
        let program = sender.config().auction_program_id;
        for (failed_program, terminal) in [(Pubkey::new_unique(), false), (program, true)] {
            *state.rebroadcast_error.lock().unwrap() = Some(format!(
                "Program {failed_program} failed: custom program error: 0x2d"
            ));
            state
                .signature_statuses
                .lock()
                .unwrap()
                .push_back(MockSignatureStatus::NotFound);
            let result = sender
                .send_and_confirm_compiled_claim(
                    &compiled,
                    state.latest_blockhash,
                    state.last_valid_block_height,
                    None,
                )
                .await;
            if terminal {
                assert!(result.is_err_and(|err| err.is_already_claimed()));
            } else {
                assert_eq!(result.unwrap(), compiled.transaction.signatures[0]);
            }
        }
    }

    #[test]
    fn extract_custom_error_only_blames_auction_program_instructions() {
        let other_program = Pubkey::new_unique();
        let cu_limit = ComputeBudgetInstruction::set_compute_unit_limit(200_000);
        let other_ix = Instruction {
            program_id: other_program,
            accounts: Vec::new(),
            data: vec![1],
        };
        let auction_ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };

        let other_failed = RpcClientError::new_with_request(
            RpcClientErrorKind::RpcError(RpcError::ForUser(format!(
                "Transaction simulation failed: Error processing Instruction 1: custom program error: 0x{:x}",
                AuctionError::RewardAlreadyClaimed.code()
            ))),
            RpcRequest::SendTransaction,
        );
        assert_eq!(
            extract_custom_error_from_rpc_message(
                &other_failed,
                &[cu_limit.clone(), other_ix.clone(), auction_ix.clone()],
                crate::ID,
            ),
            None,
            "must not blame another program's custom error on the auction program"
        );

        let second_auction_failed = RpcClientError::new_with_request(
            RpcClientErrorKind::RpcError(RpcError::ForUser(format!(
                "Transaction simulation failed: Error processing Instruction 2: custom program error: 0x{:x}",
                AuctionError::ClaimDeadlinePassed.code()
            ))),
            RpcRequest::SendTransaction,
        );
        assert_eq!(
            extract_custom_error_from_rpc_message(
                &second_auction_failed,
                &[cu_limit.clone(), auction_ix.clone(), auction_ix.clone()],
                crate::ID,
            ),
            Some((2, AuctionError::ClaimDeadlinePassed.code())),
            "must use the parsed instruction index when present"
        );

        let ambiguous_no_index = RpcClientError::new_with_request(
            RpcClientErrorKind::RpcError(RpcError::ForUser(format!(
                "Simulation failed: custom program error: 0x{:x}",
                AuctionError::RewardAlreadyClaimed.code()
            ))),
            RpcRequest::SendTransaction,
        );
        assert_eq!(
            extract_custom_error_from_rpc_message(
                &ambiguous_no_index,
                &[cu_limit.clone(), other_ix, auction_ix.clone()],
                crate::ID,
            ),
            None,
            "must return None when no instruction index appears and another non-compute-budget program is present"
        );

        assert_eq!(
            extract_custom_error_from_rpc_message(
                &ambiguous_no_index,
                &[cu_limit, auction_ix],
                crate::ID,
            ),
            Some((1, AuctionError::RewardAlreadyClaimed.code()))
        );
    }

    #[tokio::test]
    async fn processed_only_error_does_not_finalize_under_confirmed_commitment() {
        let payer = Keypair::new();
        let ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };
        let config = TxSendConfig::default()
            .with_commitment(CommitmentConfig::confirmed())
            .with_poll_interval(Duration::from_millis(10));
        let (sender, state) = build_mock_tx_sender(config);

        *state.signature_statuses.lock().unwrap() = VecDeque::from([
            MockSignatureStatus::Processed(Err(TransactionError::InstructionError(
                0,
                InstructionError::Custom(AuctionError::RewardAlreadyClaimed.code()),
            ))),
            MockSignatureStatus::Confirmed(Ok(())),
        ]);

        let result = sender.send_and_confirm(&payer, &[ix], &[]).await;
        assert!(
            result.is_ok(),
            "processed-only error must not terminate confirmation when commitment is confirmed: {result:?}"
        );
    }

    #[tokio::test]
    async fn load_lookup_tables_does_not_block_readers_during_rpc_and_deduplicates_concurrent_loads()
     {
        let alt_key = Pubkey::new_unique();
        let config = TxSendConfig::default().with_lookup_table_addresses([alt_key]);
        let (sender, state) = build_mock_tx_sender(config);
        let sender = Arc::new(sender);
        state.insert_lookup_table(alt_key, vec![crate::ID]);

        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        *state.multiple_accounts_gate.lock().unwrap() =
            Some((Arc::clone(&entered), Arc::clone(&release)));

        let loader_a = {
            let sender = Arc::clone(&sender);
            tokio::spawn(async move { sender.load_lookup_tables().await })
        };
        entered.notified().await;

        let cached_during_rpc = timeout(Duration::from_millis(100), sender.cached_lookup_tables())
            .await
            .expect("cached_lookup_tables must not block on in-flight RPC load");
        assert!(cached_during_rpc.is_none());

        let loader_b = {
            let sender = Arc::clone(&sender);
            tokio::spawn(async move { sender.load_lookup_tables().await })
        };
        tokio::task::yield_now().await;
        release.notify_one();

        let tables_a = loader_a.await.unwrap().unwrap();
        let tables_b = loader_b.await.unwrap().unwrap();
        assert_eq!(tables_a.len(), 1);
        assert_eq!(tables_b.len(), 1);
        assert_eq!(
            state.get_multiple_accounts_calls.load(Ordering::Relaxed),
            1,
            "concurrent load_lookup_tables must share a single RPC fetch"
        );
    }

    #[tokio::test]
    async fn confirmation_loop_retries_transient_rpc_errors_and_rebroadcasts_with_skip_preflight_zero_retries()
     {
        let payer = Keypair::new();
        let ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };
        let config = TxSendConfig::default()
            .with_skip_preflight(false)
            .with_poll_interval(Duration::from_millis(10))
            .with_rebroadcast_interval(Duration::from_millis(10))
            .with_confirmation_timeout(Duration::from_secs(5));
        let (sender, state) = build_mock_tx_sender(config);

        *state.signature_statuses.lock().unwrap() = VecDeque::from([
            MockSignatureStatus::RpcError("transient status timeout".to_string()),
            MockSignatureStatus::NotFound,
            MockSignatureStatus::Confirmed(Ok(())),
        ]);
        *state.block_height_errors.lock().unwrap() =
            VecDeque::from(["transient block height timeout".to_string()]);

        let sig = sender
            .send_and_confirm(&payer, &[ix], &[])
            .await
            .expect("transient polling RPC blips must be retried until confirmation");
        assert_ne!(sig, Signature::default());

        let sent = state.sent_transactions.lock().unwrap();
        assert!(
            sent.len() >= 2,
            "expected initial send plus at least one rebroadcast, got {}",
            sent.len()
        );
        assert_eq!(sent[0].config["skipPreflight"], json!(false));
        assert_eq!(sent[1].config["skipPreflight"], json!(true));
        assert_eq!(sent[1].config["maxRetries"], json!(0));
    }

    #[tokio::test]
    async fn zero_poll_interval_is_clamped_to_prevent_busy_spin() {
        let payer = Keypair::new();
        let ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };
        let config = TxSendConfig::default()
            .with_poll_interval(Duration::ZERO)
            .with_rebroadcast_interval(Duration::from_secs(60));
        let (sender, state) = build_mock_tx_sender(config);

        *state.signature_statuses.lock().unwrap() = VecDeque::from([
            MockSignatureStatus::NotFound,
            MockSignatureStatus::NotFound,
            MockSignatureStatus::Confirmed(Ok(())),
        ]);

        let started = Instant::now();
        sender.send_and_confirm(&payer, &[ix], &[]).await.unwrap();
        assert!(
            started.elapsed() >= Duration::from_millis(15),
            "Duration::ZERO poll_interval must be clamped to at least 10ms per poll, elapsed {:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn fetch_lookup_tables_rejects_short_rpc_response() {
        let alt_a = Pubkey::new_unique();
        let alt_b = Pubkey::new_unique();
        let config = TxSendConfig::default().with_lookup_table_addresses([alt_a, alt_b]);
        let (sender, state) = build_mock_tx_sender(config);
        state.insert_lookup_table(alt_a, vec![crate::ID]);
        state.insert_lookup_table(alt_b, vec![crate::ID]);
        *state.truncate_multiple_accounts.lock().unwrap() = Some(1);

        let err = sender.load_lookup_tables().await.expect_err(
            "truncated getMultipleAccounts response must error instead of silently truncating",
        );
        assert!(
            matches!(
                err,
                TxSendError::LookupTableResponseLengthMismatch {
                    expected: 2,
                    actual: 1,
                }
            ),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn tx_sender_debug_and_transaction_failure_details_error_chain() {
        use std::error::Error as _;

        let (sender, _) = build_mock_tx_sender(TxSendConfig::default());
        let debug_text = format!("{sender:?}");
        assert!(debug_text.contains("TxSender"), "debug text: {debug_text}");
        assert!(
            debug_text.contains("mock://tx-sender"),
            "debug text: {debug_text}"
        );

        let signature = Signature::from([7u8; 64]);
        let decoded = decode_transaction_error_with_instructions(
            TransactionError::InstructionError(
                0,
                InstructionError::Custom(AuctionError::RewardAlreadyClaimed.code()),
            ),
            &[Instruction {
                program_id: crate::ID,
                accounts: Vec::new(),
                data: vec![16],
            }],
            crate::ID,
        );
        let details_with_sig = TransactionFailureDetails {
            signature: Some(signature),
            decoded: decoded.clone(),
            caller_instruction_index: Some(0),
        };
        assert!(
            details_with_sig
                .to_string()
                .contains(&signature.to_string())
        );
        assert!(
            details_with_sig
                .to_string()
                .contains("RewardAlreadyClaimed")
        );
        let details_source = details_with_sig
            .source()
            .expect("TransactionFailureDetails must expose decoded as source");
        assert_eq!(
            details_source.downcast_ref::<DecodedTransactionError>(),
            Some(&decoded)
        );

        let details_without_sig = TransactionFailureDetails {
            signature: None,
            decoded: decoded.clone(),
            caller_instruction_index: Some(0),
        };
        assert_eq!(details_without_sig.to_string(), decoded.to_string());

        let send_err = TxSendError::TransactionFailed(Box::new(details_with_sig.clone()));
        let send_source = send_err.source().expect(
            "TxSendError::TransactionFailed must expose TransactionFailureDetails as source",
        );
        assert_eq!(send_source.to_string(), details_with_sig.to_string());
        assert_eq!(
            send_source
                .downcast_ref::<TransactionFailureDetails>()
                .or_else(|| send_source
                    .downcast_ref::<Box<TransactionFailureDetails>>()
                    .map(Box::as_ref)),
            Some(&details_with_sig)
        );
        assert_eq!(
            send_source
                .source()
                .and_then(|err| err.downcast_ref::<DecodedTransactionError>()),
            Some(&decoded)
        );
    }

    #[tokio::test]
    async fn processed_error_waits_for_confirmed_error_and_post_expiry_status_blip_retries() {
        let payer = Keypair::new();
        let ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };
        let config = TxSendConfig::default()
            .with_commitment(CommitmentConfig::confirmed())
            .with_poll_interval(Duration::from_millis(10));
        let (sender, state) = build_mock_tx_sender(config);

        *state.signature_statuses.lock().unwrap() = VecDeque::from([
            MockSignatureStatus::Processed(Err(TransactionError::InstructionError(
                0,
                InstructionError::Custom(AuctionError::RewardAlreadyClaimed.code()),
            ))),
            MockSignatureStatus::Confirmed(Err(TransactionError::InstructionError(
                0,
                InstructionError::Custom(AuctionError::ClaimDeadlinePassed.code()),
            ))),
        ]);
        let err = sender
            .send_and_confirm(&payer, std::slice::from_ref(&ix), &[])
            .await
            .unwrap_err();
        assert_eq!(err.auction_error(), Some(AuctionError::ClaimDeadlinePassed));

        // A failed request or an empty list cannot prove that a signature expired.
        // Only a valid response containing a null status can establish that.
        state.block_height.store(501, Ordering::Relaxed);
        *state.signature_statuses.lock().unwrap() = VecDeque::from([
            MockSignatureStatus::NotFound,
            MockSignatureStatus::RpcError("transient final status blip".to_string()),
            MockSignatureStatus::NotFound,
            MockSignatureStatus::EmptyReply,
            MockSignatureStatus::Confirmed(Ok(())),
        ]);
        sender
            .send_and_confirm(&payer, &[ix], &[])
            .await
            .expect("landed tx must confirm after transient post-expiry status blip");
    }

    #[tokio::test]
    async fn processed_signature_after_expiry_waits_for_confirmation() {
        let payer = Keypair::new();
        let ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };
        let config = TxSendConfig::default()
            .with_commitment(CommitmentConfig::confirmed())
            .with_poll_interval(Duration::from_millis(2));
        let (sender, state) = build_mock_tx_sender(config);
        state.block_height.store(501, Ordering::Relaxed);
        *state.signature_statuses.lock().unwrap() = VecDeque::from([
            MockSignatureStatus::NotFound,
            MockSignatureStatus::Processed(Ok(())),
            MockSignatureStatus::Processed(Err(TransactionError::AccountInUse)),
            MockSignatureStatus::Confirmed(Ok(())),
        ]);
        sender
            .send_and_confirm(&payer, &[ix], &[])
            .await
            .expect("a processed signature can still confirm after blockhash expiry");
        assert!(state.signature_statuses.lock().unwrap().is_empty());
    }

    #[test]
    fn extract_custom_error_rejects_out_of_bounds_and_malformed_instruction_indices() {
        let auction_ix = Instruction {
            program_id: crate::ID,
            accounts: Vec::new(),
            data: vec![16],
        };
        for message in [
            "Error processing Instruction 9: custom program error: 0x2d",
            "Error processing Instruction 999: custom program error: 0x2d",
            "Error processing Instruction abc: custom program error: 0x2d",
        ] {
            let err = RpcClientError::new_with_request(
                RpcClientErrorKind::RpcError(RpcError::ForUser(message.to_string())),
                RpcRequest::SendTransaction,
            );
            assert_eq!(
                extract_custom_error_from_rpc_message(
                    &err,
                    std::slice::from_ref(&auction_ix),
                    crate::ID
                ),
                None,
                "message: {message}"
            );
        }
    }
}
