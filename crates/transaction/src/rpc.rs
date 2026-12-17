use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::json;
use solana_rpc_client::nonblocking::rpc_client::RpcClient;
use solana_rpc_client_api::{
    client_error::{Error as RpcClientError, ErrorKind},
    config::{RpcSendTransactionConfig, RpcSimulateTransactionConfig},
    request::RpcRequest,
    response::{RpcResult, RpcSimulateTransactionResult},
};
use solana_sdk::{commitment_config::CommitmentConfig, signature::Signature};
use solana_transaction_status_client_types::{
    TransactionConfirmationStatus, TransactionStatus, UiTransactionEncoding,
};
use tokio::time::{Instant, sleep, timeout};

use crate::{Error, PreparedTransaction, SignedTransaction};

fn rpc_error(request: RpcRequest, message: &str) -> RpcClientError {
    RpcClientError::new_with_request(ErrorKind::Custom(message.into()), request)
}

/// Simulate the prepared message with its original blockhash and empty signature slots.
#[allow(
    clippy::result_large_err,
    reason = "preserve the Solana RPC client error type"
)]
pub async fn simulate(
    rpc: &RpcClient,
    tx: &PreparedTransaction,
    mut config: RpcSimulateTransactionConfig,
) -> RpcResult<RpcSimulateTransactionResult> {
    if config.replace_recent_blockhash || config.sig_verify {
        return Err(rpc_error(
            RpcRequest::SimulateTransaction,
            "unsigned simulation requires the original blockhash and sigVerify=false",
        ));
    }
    config.encoding = Some(UiTransactionEncoding::Base64);
    rpc.send(
        RpcRequest::SimulateTransaction,
        json!([BASE64_STANDARD.encode(tx.wire_bytes()), config]),
    )
    .await
}

/// Broadcast exactly these signed bytes. A failed RPC can still leave the transaction in flight.
#[allow(
    clippy::result_large_err,
    reason = "preserve the Solana RPC client error type"
)]
pub async fn broadcast(
    rpc: &RpcClient,
    tx: &SignedTransaction,
    mut config: RpcSendTransactionConfig,
) -> Result<Signature, RpcClientError> {
    config.encoding = Some(UiTransactionEncoding::Base64);
    let returned: String = rpc
        .send(
            RpcRequest::SendTransaction,
            json!([BASE64_STANDARD.encode(tx.wire_bytes()), config]),
        )
        .await?;
    let signature = tx.signature();
    if returned != signature.to_string() {
        return Err(rpc_error(
            RpcRequest::SendTransaction,
            "RPC returned a different transaction signature",
        ));
    }
    Ok(signature)
}

/// Only one explicit null response means the signature is absent.
#[allow(
    clippy::result_large_err,
    reason = "preserve the Solana RPC client error type"
)]
pub async fn signature_status(
    rpc: &RpcClient,
    signature: Signature,
    search_history: bool,
) -> Result<Option<TransactionStatus>, RpcClientError> {
    Ok(signature_status_with_slot(rpc, signature, search_history)
        .await?
        .1)
}

#[allow(
    clippy::result_large_err,
    reason = "preserve the Solana RPC client error type"
)]
async fn signature_status_with_slot(
    rpc: &RpcClient,
    signature: Signature,
    search_history: bool,
) -> Result<(u64, Option<TransactionStatus>), RpcClientError> {
    let response = if search_history {
        rpc.get_signature_statuses_with_history(&[signature])
            .await?
    } else {
        rpc.get_signature_statuses(&[signature]).await?
    };
    let [status]: [_; 1] = response.value.try_into().map_err(|_| {
        rpc_error(
            RpcRequest::GetSignatureStatuses,
            "expected one signature status",
        )
    })?;
    if let Some(entry) = &status
        && entry.status.as_ref().err() != entry.err.as_ref()
    {
        return Err(rpc_error(
            RpcRequest::GetSignatureStatuses,
            "inconsistent transaction status and error",
        ));
    }
    // The SDK uses a null count to infer finality, even when a provider
    // explicitly reports a lower commitment.
    if let Some(entry) = &status
        && let Some(level) = &entry.confirmation_status
        && (*level == TransactionConfirmationStatus::Finalized) != entry.confirmations.is_none()
    {
        return Err(rpc_error(
            RpcRequest::GetSignatureStatuses,
            "inconsistent confirmation status and count",
        ));
    }
    Ok((response.context.slot, status))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfirmationPolicy {
    /// Required for a reported transaction. Expiry always uses finalized state.
    pub commitment: CommitmentConfig,
    pub poll_interval: Duration,
    pub rebroadcast_interval: Duration,
    pub confirmation_timeout: Duration,
}

impl Default for ConfirmationPolicy {
    fn default() -> Self {
        Self {
            commitment: CommitmentConfig::confirmed(),
            poll_interval: Duration::from_millis(250),
            rebroadcast_interval: Duration::from_secs(2),
            confirmation_timeout: Duration::from_secs(60),
        }
    }
}

fn check_cancel(cancel: Option<&AtomicBool>) -> Result<(), Error> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

/// Send a signed transaction once, then follow its signature to the requested commitment.
pub async fn send_and_confirm(
    rpc: &RpcClient,
    tx: &SignedTransaction,
    last_valid_block_height: u64,
    config: RpcSendTransactionConfig,
    policy: ConfirmationPolicy,
    cancel: Option<&AtomicBool>,
) -> Result<Signature, Error> {
    check_cancel(cancel)?;
    broadcast(rpc, tx, config)
        .await
        .map_err(|err| Error::Rpc(Box::new(err)))?;
    confirm_with_rebroadcast(
        rpc,
        tx,
        last_valid_block_height,
        policy,
        cancel,
        config.min_context_slot,
        |_| Ok(()),
    )
    .await
}

/// Follow an existing submission. A timeout or cancellation leaves its outcome unknown.
pub async fn confirm(
    rpc: &RpcClient,
    tx: &SignedTransaction,
    last_valid_block_height: u64,
    policy: ConfirmationPolicy,
    cancel: Option<&AtomicBool>,
) -> Result<Signature, Error> {
    confirm_with_rebroadcast(
        rpc,
        tx,
        last_valid_block_height,
        policy,
        cancel,
        None,
        |_| Ok(()),
    )
    .await
}

/// Let a caller classify rebroadcast errors while retaining the original signed transaction.
/// Return `Ok(())` from the callback to keep polling after a transient error.
pub async fn confirm_with_rebroadcast(
    rpc: &RpcClient,
    tx: &SignedTransaction,
    last_valid_block_height: u64,
    policy: ConfirmationPolicy,
    cancel: Option<&AtomicBool>,
    min_context_slot: Option<u64>,
    mut on_rebroadcast_error: impl FnMut(RpcClientError) -> Result<(), Error>,
) -> Result<Signature, Error> {
    let signature = tx.signature();
    let poll = policy.poll_interval.max(Duration::from_millis(10));
    let config = RpcSendTransactionConfig {
        skip_preflight: true,
        preflight_commitment: Some(policy.commitment.commitment),
        max_retries: Some(0),
        min_context_slot,
        ..Default::default()
    };
    let mut last_broadcast = Instant::now();
    let confirmation = async {
        let mut expired_at = None;
        let mut latest_slot = min_context_slot.unwrap_or_default();
        loop {
            check_cancel(cancel)?;
            let mut status = signature_status_with_slot(rpc, signature, false).await;
            if let Ok((slot, _)) = &status {
                latest_slot = latest_slot.max(*slot);
            }
            if matches!(status, Ok((_, None))) {
                // A processed fork can pass the limit while the transaction is
                // still valid. Read height and slot together from one finalized bank.
                if expired_at.is_none()
                    && let Ok(bank) = rpc
                        .get_epoch_info_with_commitment(CommitmentConfig::finalized())
                        .await
                    && bank.block_height > last_valid_block_height
                {
                    expired_at = Some(bank.block_height);
                    latest_slot = latest_slot.max(bank.absolute_slot);
                }
                if let Some(block_height) = expired_at {
                    // An RPC pool can route the history lookup to a lagging node.
                    status = signature_status_with_slot(rpc, signature, true).await;
                    if let Ok((slot, None)) = &status
                        && *slot >= latest_slot
                    {
                        return Err(Error::BlockhashExpired {
                            block_height,
                            last_valid_block_height,
                        });
                    }
                    if let Ok((slot, _)) = &status {
                        latest_slot = latest_slot.max(*slot);
                    }
                }
            }
            if let Ok((slot, Some(entry))) = &status
                && *slot >= latest_slot
                && entry.satisfies_commitment(policy.commitment)
            {
                return entry
                    .status
                    .clone()
                    .map(|()| signature)
                    .map_err(Error::TransactionFailed);
            }
            sleep(poll).await;
            check_cancel(cancel)?;
            if expired_at.is_none()
                && !matches!(status, Ok((_, Some(_))))
                && last_broadcast.elapsed() >= policy.rebroadcast_interval
            {
                if let Err(error) = broadcast(rpc, tx, config).await {
                    on_rebroadcast_error(error)?;
                }
                last_broadcast = Instant::now();
            }
        }
    };
    timeout(policy.confirmation_timeout, confirmation)
        .await
        .map_err(|_| Error::ConfirmationTimeout)?
}
