use super::*;
use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use solana_rpc_client::{
    nonblocking::rpc_client::RpcClient,
    rpc_client::RpcClientConfig,
    rpc_sender::{RpcSender, RpcTransportStats},
};
use solana_rpc_client_api::{
    config::{RpcSendTransactionConfig, RpcSimulateTransactionConfig},
    request::RpcRequest,
};
use solana_sdk::{instruction::AccountMeta, signature::Keypair};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::Duration,
};

const BUDGET: Budget = Budget {
    compute_unit_limit: 400_000,
    loaded_accounts_data_size_limit: 1_048_576,
    priority_fee_lamports: 2_000,
};

fn instruction(size: usize) -> Instruction {
    Instruction::new_with_bytes(Pubkey::new_unique(), &vec![7; size], vec![])
}

#[test]
fn v1_preserves_the_simulated_message_and_signer_order() {
    let payer = Keypair::new();
    let second = Keypair::new();
    let blockhash = Hash::new_unique();
    let mut ix = instruction(1_300);
    ix.accounts
        .push(AccountMeta::new_readonly(second.pubkey(), true));
    let prepared = prepare(payer.pubkey(), std::slice::from_ref(&ix), blockhash, BUDGET).unwrap();
    let unsigned: VersionedTransaction = wincode::deserialize(prepared.wire_bytes()).unwrap();
    assert_eq!(prepared.wire_bytes()[0], 0x81);
    assert_eq!(unsigned.signatures, vec![Default::default(); 2]);
    let VersionedMessage::V1(message) = &unsigned.message else {
        panic!("expected v1")
    };
    assert_eq!(message.config.priority_fee, Some(2_000));
    assert_eq!(message.config.compute_unit_limit, Some(400_000));
    assert_eq!(
        message.config.loaded_accounts_data_size_limit,
        Some(1_048_576)
    );
    assert_eq!(message.instructions.len(), 1);
    assert!(prepared.sign(&[&payer]).is_err());
    let signed = prepared.sign(&[&second, &payer]).unwrap();
    let decoded: VersionedTransaction = wincode::deserialize(signed.wire_bytes()).unwrap();
    decoded.verify_and_hash_message().unwrap();
    assert_eq!(decoded.message, unsigned.message);
    assert_eq!(signed.version(), Some(1));
    assert_eq!(signed.blockhash(), blockhash);
    assert_eq!(prepared.instructions(), &[ix]);
    assert_eq!(signed.wire_bytes().len(), prepared.wire_bytes().len());
}

#[test]
fn size_limit_includes_signatures_and_precedes_signing() {
    let payer = Pubkey::new_unique();
    let build = |size| prepare(payer, &[instruction(size)], Hash::new_unique(), BUDGET);
    let payload = 4096 - build(0).unwrap().wire_bytes().len();
    assert_eq!(build(payload).unwrap().wire_bytes().len(), 4096);
    assert!(matches!(
        build(payload + 1),
        Err(Error::TooLarge {
            serialized_len: 4097,
            limit: 4096
        })
    ));
}

#[test]
fn refuses_empty_or_excessive_limits_and_compute_instructions() {
    let build = |ix, budget| prepare(Pubkey::new_unique(), &[ix], Hash::new_unique(), budget);
    for budget in [
        Budget {
            compute_unit_limit: 0,
            ..BUDGET
        },
        Budget {
            compute_unit_limit: 1_400_001,
            ..BUDGET
        },
        Budget {
            loaded_accounts_data_size_limit: 0,
            ..BUDGET
        },
        Budget {
            loaded_accounts_data_size_limit: 64 * 1024 * 1024 + 1,
            ..BUDGET
        },
    ] {
        assert!(matches!(
            build(instruction(2), budget),
            Err(Error::InvalidBudget)
        ));
    }
    let limit =
        solana_compute_budget_interface::ComputeBudgetInstruction::set_compute_unit_limit(1);
    assert!(matches!(
        build(limit, BUDGET),
        Err(Error::ComputeBudgetInstruction)
    ));
}

#[test]
fn restores_verified_legacy_and_v0_receipts_including_loaded_addresses() {
    use solana_sdk::{
        message::{AddressLookupTableAccount, Message, VersionedMessage as OldMessage, v0},
        transaction::VersionedTransaction as OldTransaction,
    };
    let payer = Keypair::new();
    let hash = Hash::new_unique();
    let keys = [Pubkey::new_unique(), Pubkey::new_unique()];
    let mut ix = instruction(3);
    ix.accounts = vec![
        AccountMeta::new(keys[0], false),
        AccountMeta::new_readonly(keys[1], false),
    ];
    let table = AddressLookupTableAccount {
        key: Pubkey::new_unique(),
        addresses: keys.to_vec(),
    };
    let legacy =
        Message::new_with_blockhash(std::slice::from_ref(&ix), Some(&payer.pubkey()), &hash);
    let v0 = v0::Message::try_compile(&payer.pubkey(), std::slice::from_ref(&ix), &[table], hash)
        .unwrap();
    for (message, version, counts) in [
        (OldMessage::Legacy(legacy), None, (0, 0)),
        (OldMessage::V0(v0), Some(0), (1, 1)),
    ] {
        let old = OldTransaction::try_new(message, &[&payer]).unwrap();
        let wire = bincode::serialize(&old).unwrap();
        let tx = SignedTransaction::from_wire(&wire).unwrap();
        assert_eq!(tx.wire_bytes(), wire);
        assert_eq!(tx.signature(), old.signatures[0]);
        assert_eq!(tx.version(), version);
        assert_eq!(tx.blockhash(), hash);
        assert_eq!(tx.static_account_keys(), old.message.static_account_keys());
        assert_eq!(tx.instructions(), old.message.instructions());
        assert_eq!(tx.loaded_address_counts(), counts);
        let mut invalid = old;
        invalid.signatures.clear();
        assert!(SignedTransaction::from_wire(&bincode::serialize(&invalid).unwrap()).is_err());
        invalid.signatures = vec![tx.signature(); 2];
        assert!(SignedTransaction::from_wire(&bincode::serialize(&invalid).unwrap()).is_err());
    }
}

#[test]
fn replay_rejects_missing_signatures_tampering_and_trailing_bytes() {
    let (unsigned, tx) = fixture();
    let restored = SignedTransaction::from_wire(tx.wire_bytes()).unwrap();
    assert_eq!(restored, tx);
    assert_eq!(restored.loaded_address_counts(), (0, 0));
    assert!(SignedTransaction::from_wire(unsigned.wire_bytes()).is_err());
    let mut wire = tx.wire_bytes().to_vec();
    wire.extend_from_slice(tx.signature().as_ref());
    assert!(SignedTransaction::from_wire(&wire).is_err());
    wire.truncate(tx.wire_bytes().len() - 64);
    assert!(SignedTransaction::from_wire(&wire).is_err());
    wire = tx.wire_bytes().to_vec();
    *wire.last_mut().unwrap() ^= 1;
    assert!(SignedTransaction::from_wire(&wire).is_err());
}

#[derive(Default, Clone)]
struct Mock {
    replies: Arc<Mutex<VecDeque<(RpcRequest, Value)>>>,
    requests: Arc<Mutex<Vec<(RpcRequest, Value)>>>,
}

impl Mock {
    fn reply(&self, request: RpcRequest, value: Value) {
        self.replies.lock().unwrap().push_back((request, value));
    }

    fn client(&self) -> RpcClient {
        RpcClient::new_sender(self.clone(), RpcClientConfig::default())
    }

    fn finalized_bank(&self, slot: u64, height: u64) {
        self.reply(
            RpcRequest::GetEpochInfo,
            json!({"epoch": 0, "slotIndex": slot, "slotsInEpoch": 432000,
                   "absoluteSlot": slot, "blockHeight": height}),
        );
    }

    fn statuses(&self, value: Value) {
        self.statuses_at(100, value);
    }

    fn statuses_at(&self, slot: u64, value: Value) {
        self.reply(
            RpcRequest::GetSignatureStatuses,
            json!({"context":{"slot":slot}, "value":value}),
        );
    }
}

#[async_trait::async_trait]
impl RpcSender for Mock {
    async fn send(&self, request: RpcRequest, params: Value) -> Result<Value, RpcClientError> {
        let (expected, value) = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected RPC");
        assert_eq!(expected, request);
        if request == RpcRequest::GetEpochInfo {
            assert_eq!(params[0]["commitment"], "finalized");
        }
        self.requests.lock().unwrap().push((request, params));
        Ok(value)
    }

    fn get_transport_stats(&self) -> RpcTransportStats {
        Default::default()
    }
    fn url(&self) -> String {
        "mock://test".to_string()
    }
}

fn fixture() -> (PreparedTransaction, SignedTransaction) {
    let payer = Keypair::new();
    let prepared = prepare(
        payer.pubkey(),
        &[instruction(1300)],
        Hash::new_unique(),
        BUDGET,
    )
    .unwrap();
    let signed = prepared.sign(&[&payer]).unwrap();
    (prepared, signed)
}

fn status(level: &str, err: Option<TransactionError>) -> Value {
    let status = err.clone().map_or(Ok(()), Err);
    json!({"slot":100, "confirmations":1, "status":status, "err":err, "confirmationStatus":level})
}

#[tokio::test]
async fn simulation_and_broadcast_keep_config_and_require_the_signed_identity() {
    let (prepared, tx) = fixture();
    let mock = Mock::default();
    let rpc = mock.client();
    mock.reply(
        RpcRequest::SimulateTransaction,
        json!({"context":{"slot":100}, "value":{"err":null, "unitsConsumed":42}}),
    );
    let config = RpcSimulateTransactionConfig {
        min_context_slot: Some(81),
        ..Default::default()
    };
    assert_eq!(
        simulate(&rpc, &prepared, config)
            .await
            .unwrap()
            .value
            .units_consumed,
        Some(42)
    );
    mock.reply(
        RpcRequest::SendTransaction,
        json!(Signature::default().to_string()),
    );
    assert!(broadcast(&rpc, &tx, Default::default()).await.is_err());
    let calls = mock.requests.lock().unwrap();
    assert_eq!(calls[0].1[0], BASE64_STANDARD.encode(prepared.wire_bytes()));
    assert_eq!(calls[0].1[1]["minContextSlot"], 81);
    assert_eq!(calls[0].1[1]["encoding"], "base64");
    assert_eq!(calls[1].1[0], BASE64_STANDARD.encode(tx.wire_bytes()));
    assert_eq!(calls[1].1[1]["encoding"], "base64");
    assert_eq!(calls[1].1[1]["skipPreflight"], false);
}

#[tokio::test]
async fn a_processed_signature_with_no_confirmation_count_cannot_prove_finality() {
    let mock = Mock::default();
    let rpc = mock.client();
    let signature = Signature::default();
    for history in [false, true] {
        for level in ["processed", "confirmed"] {
            let mut entry = status(level, None);
            entry["confirmations"] = Value::Null;
            mock.statuses(json!([entry]));
            assert!(signature_status(&rpc, signature, history).await.is_err());
        }
        mock.statuses(json!([status("finalized", None)]));
        assert!(signature_status(&rpc, signature, history).await.is_err());
        let mut finalized = status("finalized", None);
        finalized["confirmations"] = Value::Null;
        mock.statuses(json!([finalized]));
        assert!(
            signature_status(&rpc, signature, history)
                .await
                .unwrap()
                .is_some()
        );
    }
}

#[tokio::test]
async fn only_one_explicit_null_is_a_missing_signature() {
    let mock = Mock::default();
    let rpc = mock.client();
    let signature = Signature::default();
    let mut inconsistent = status("confirmed", None);
    inconsistent["err"] = json!(TransactionError::AccountInUse);
    for malformed in [json!([]), json!([null, null]), json!([inconsistent])] {
        mock.statuses(malformed);
        assert!(signature_status(&rpc, signature, true).await.is_err());
    }
    mock.statuses(json!([null]));
    assert!(
        signature_status(&rpc, signature, true)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        mock.requests.lock().unwrap()[0].1[1]["searchTransactionHistory"],
        true
    );
}

#[tokio::test(start_paused = true)]
async fn retry_reuses_bytes_and_waits_for_requested_commitment_after_expiry() {
    let (_, tx) = fixture();
    let mock = Mock::default();
    mock.reply(
        RpcRequest::SendTransaction,
        json!(tx.signature().to_string()),
    );
    mock.statuses(json!([null]));
    mock.finalized_bank(100, 100);
    mock.reply(
        RpcRequest::SendTransaction,
        json!(tx.signature().to_string()),
    );
    mock.statuses(json!([null]));
    mock.finalized_bank(100, 101);
    mock.statuses(json!([status(
        "processed",
        Some(TransactionError::AccountInUse)
    )]));
    mock.statuses(json!([status("confirmed", None)]));
    let policy = ConfirmationPolicy {
        rebroadcast_interval: Duration::ZERO,
        ..Default::default()
    };
    let signature = send_and_confirm(
        &mock.client(),
        &tx,
        100,
        RpcSendTransactionConfig {
            min_context_slot: Some(45),
            ..Default::default()
        },
        policy,
        None,
    )
    .await
    .unwrap();
    assert_eq!(signature, tx.signature());
    let calls = mock.requests.lock().unwrap();
    assert_eq!(calls[0].1[0], calls[3].1[0]);
    assert_eq!(calls[3].1[1]["maxRetries"], 0);
    assert_eq!(calls[3].1[1]["minContextSlot"], 45);
    assert_eq!(calls[3].1[1]["skipPreflight"], true);
    assert!(mock.replies.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn expiry_ignores_a_processed_fork_and_keeps_the_requested_success_level() {
    let (_, tx) = fixture();
    let mock = Mock::default();
    mock.statuses_at(1000, json!([null]));
    // The processed fork is at height 501, but finalized height is only 480.
    mock.finalized_bank(978, 480);
    mock.statuses_at(1001, json!([status("processed", None)]));
    let policy = ConfirmationPolicy {
        commitment: solana_sdk::commitment_config::CommitmentConfig::processed(),
        ..Default::default()
    };
    assert_eq!(
        confirm(&mock.client(), &tx, 500, policy, None)
            .await
            .unwrap(),
        tx.signature()
    );
}

#[tokio::test(start_paused = true)]
async fn expiry_requires_history_at_least_as_recent_as_the_cache_and_finalized_bank() {
    let (_, tx) = fixture();
    let mock = Mock::default();
    mock.statuses_at(1000, json!([null]));
    mock.finalized_bank(1002, 501);
    mock.statuses_at(1001, json!([null])); // Behind the finalized bank.
    mock.statuses_at(1004, json!([null]));
    mock.statuses_at(1003, json!([null])); // Behind the latest cache poll.
    mock.statuses_at(1005, json!([status("confirmed", None)]));
    assert_eq!(
        confirm(&mock.client(), &tx, 500, Default::default(), None)
            .await
            .unwrap(),
        tx.signature()
    );
}

#[tokio::test(start_paused = true)]
async fn a_stale_history_error_cannot_replace_a_later_success() {
    let (_, tx) = fixture();
    let mock = Mock::default();
    mock.statuses_at(1004, json!([null]));
    mock.finalized_bank(1002, 501);
    mock.statuses_at(
        999,
        json!([status("processed", Some(TransactionError::AccountInUse))]),
    );
    mock.statuses_at(1005, json!([status("processed", None)]));
    let policy = ConfirmationPolicy {
        commitment: solana_sdk::commitment_config::CommitmentConfig::processed(),
        ..Default::default()
    };
    assert_eq!(
        confirm(&mock.client(), &tx, 500, policy, None)
            .await
            .unwrap(),
        tx.signature()
    );
}

#[tokio::test(start_paused = true)]
async fn malformed_first_poll_cannot_expire_a_payment() {
    let (_, tx) = fixture();
    let mock = Mock::default();
    mock.statuses(json!([]));
    mock.statuses(json!([null]));
    mock.finalized_bank(100, 101);
    mock.statuses(json!([status("confirmed", None)]));
    assert_eq!(
        confirm(&mock.client(), &tx, 100, Default::default(), None)
            .await
            .unwrap(),
        tx.signature()
    );
    let requests = mock.requests.lock().unwrap();
    assert!(requests[1].1[1].is_null());
    assert_eq!(requests[3].1[1]["searchTransactionHistory"], true);
}

#[tokio::test(start_paused = true)]
async fn missing_history_after_valid_polls_expires_but_malformed_history_does_not() {
    let (_, tx) = fixture();
    let mock = Mock::default();
    mock.statuses(json!([null]));
    mock.finalized_bank(100, 101);
    mock.statuses(json!([]));
    mock.statuses(json!([]));
    mock.statuses(json!([null]));
    mock.statuses(json!([null]));
    let policy = ConfirmationPolicy {
        rebroadcast_interval: Duration::ZERO,
        ..Default::default()
    };
    assert!(matches!(
        confirm(&mock.client(), &tx, 100, policy, None).await,
        Err(Error::BlockhashExpired {
            block_height: 101,
            last_valid_block_height: 100
        })
    ));
    assert!(mock.replies.lock().unwrap().is_empty());
    let calls = mock.requests.lock().unwrap();
    assert_eq!(calls[2].1[1]["searchTransactionHistory"], true);
    assert_eq!(calls[5].1[1]["searchTransactionHistory"], true);
}

#[tokio::test(start_paused = true)]
async fn pending_commitment_times_out_without_rebroadcast_or_expiry() {
    let (_, tx) = fixture();
    let mock = Mock::default();
    mock.statuses(json!([status("processed", None)]));
    let policy = ConfirmationPolicy {
        confirmation_timeout: Duration::from_millis(50),
        ..Default::default()
    };
    assert!(matches!(
        confirm(&mock.client(), &tx, 100, policy, None).await,
        Err(Error::ConfirmationTimeout)
    ));
}

#[tokio::test(start_paused = true)]
async fn caller_can_stop_on_a_rebroadcast_error() {
    let (_, tx) = fixture();
    let mock = Mock::default();
    mock.statuses(json!([null]));
    mock.finalized_bank(100, 99);
    mock.reply(
        RpcRequest::SendTransaction,
        json!(Signature::default().to_string()),
    );
    let policy = ConfirmationPolicy {
        rebroadcast_interval: Duration::ZERO,
        ..Default::default()
    };
    let result = confirm_with_rebroadcast(&mock.client(), &tx, 100, policy, None, None, |error| {
        Err(Error::Rpc(Box::new(error)))
    })
    .await;
    assert!(matches!(result, Err(Error::Rpc(_))));
}

#[tokio::test]
async fn cancelled_before_broadcast_sends_nothing() {
    let (_, tx) = fixture();
    let result = send_and_confirm(
        &Mock::default().client(),
        &tx,
        100,
        Default::default(),
        Default::default(),
        Some(&AtomicBool::new(true)),
    )
    .await;
    assert!(matches!(result, Err(Error::Cancelled)));
}
