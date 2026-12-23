#![cfg(feature = "decoder")]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::wildcard_enum_match_arm
)]

use ambient_auction_api::{
    AccountLayoutVersion, BundleEscrowV2, BundleVerificationDisputeV2, BundleVerifierPageV2,
    ConfigPolicyV2, MinerFluxBalance, BOND_REFUNDABLE,
};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn run_decoder(subcommand: &str, bytes: &[u8]) -> serde_json::Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_decode-account"))
        .arg(subcommand)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{subcommand} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn bundle_escrow_decoder_shows_both_dispute_round_layouts() {
    for len in [BundleEscrowV2::LEN_V4_ORIGINAL, BundleEscrowV2::LEN_V4] {
        let mut bytes = vec![0; BundleEscrowV2::LEN_V4];
        assert!(
            BundleEscrowV2::default().write_bytes_with_layout(&mut bytes, AccountLayoutVersion::V4)
        );
        bytes.truncate(len);
        // The program revision determines which of the two overlapping fields applies.
        bytes[570..576].copy_from_slice(&[2, 0, 0, 0, 0, 0]);
        let decoded = run_decoder("bundle-escrow-v2", &bytes);
        assert_eq!(decoded["pre_replay_dispute_round"], 2);
        assert_eq!(decoded["replay_dispute_round"], 0);
        assert!(decoded.get("dispute_round").is_none());
        bytes[570..576].copy_from_slice(&[1, 0, 4, 3, 2, 1]);
        let decoded = run_decoder("bundle-escrow-v2", &bytes);
        assert_eq!(decoded["replay_dispute_round"], 0x01020304);
        assert_eq!(
            decoded["pages"]["dispute_round_bytes"],
            serde_json::json!([1, 0, 4, 3, 2, 1])
        );
    }
}

#[test]
fn bundle_escrow_decoder_includes_versioned_pricing() {
    for (version, has_prices) in [
        (AccountLayoutVersion::V4, true),
        (AccountLayoutVersion::V4, false),
        (AccountLayoutVersion::V2, false),
    ] {
        let mut bytes = vec![0; BundleEscrowV2::account_len(version)];
        assert!(BundleEscrowV2::default().write_bytes_with_layout(&mut bytes, version));
        if has_prices {
            let mut escrow = BundleEscrowV2::from_bytes_mut(&mut bytes).unwrap();
            let pricing = escrow.pricing_mut().unwrap();
            pricing.pricing_posted_page_bitmap = 5;
            pricing.pricing_sealed = 1;
            pricing.pricing_commitment = [9; 32];
        }

        let decoded = run_decoder("bundle-escrow-v2", &bytes);
        let expected = if version == AccountLayoutVersion::V4 {
            serde_json::json!({
                "pricing_posted_page_bitmap": if has_prices { 5 } else { 0 },
                "pricing_sealed": u8::from(has_prices),
                "_reserved0": [0, 0, 0, 0, 0, 0],
                "pricing_commitment": vec![if has_prices { 9 } else { 0 }; 32],
            })
        } else {
            serde_json::Value::Null
        };
        assert_eq!(decoded.get("pricing"), Some(&expected));
    }
}

#[test]
fn decode_account_supports_all_active_v2_and_v4_accounts() {
    // ConfigPolicyV2
    let mut policy = ConfigPolicyV2::production_default();
    policy.bump = 254;
    policy.set_paid_dispute_bond_bps(500);
    let decoded_policy = run_decoder("config-policy-v2", bytemuck::bytes_of(&policy));
    assert_eq!(decoded_policy["policy"]["bump"], 254);
    assert_eq!(decoded_policy["paid_dispute_bond_bps"], 500);

    // BundleVerifierPageV2 (V4)
    let mut page_bytes = vec![0; BundleVerifierPageV2::LEN_V4];
    let raw_page = BundleVerifierPageV2 {
        page_index: 2,
        entry_count: 3,
        ..Default::default()
    };
    assert!(raw_page.write_bytes_with_layout(&mut page_bytes, AccountLayoutVersion::V4));
    {
        let mut page_mut = BundleVerifierPageV2::from_bytes_mut(&mut page_bytes).unwrap();
        let flux = page_mut.flux_pricing_mut().unwrap();
        flux.job_bitmap = 0b101;
        flux.micro_lamports[0] = 42_000;
    }
    let decoded_page = run_decoder("bundle-verifier-page-v2", &page_bytes);
    assert_eq!(decoded_page["layout_version"], 4);
    assert_eq!(decoded_page["state"]["page_index"], 2);
    assert_eq!(decoded_page["state"]["entry_count"], 3);
    assert_eq!(decoded_page["flux_pricing"]["job_bitmap"], 0b101);
    assert_eq!(decoded_page["flux_pricing"]["micro_lamports"][0], 42_000);

    // BundleVerificationDisputeV2 (V4)
    let mut dispute_bytes = vec![0; BundleVerificationDisputeV2::LEN_V4];
    let raw_dispute = BundleVerificationDisputeV2 {
        bump: 251,
        bond_lamports: 9_000_000,
        ..Default::default()
    };
    assert!(raw_dispute.write_bytes_with_layout(&mut dispute_bytes, AccountLayoutVersion::V4));
    {
        let mut dispute_mut =
            BundleVerificationDisputeV2::from_bytes_mut(&mut dispute_bytes).unwrap();
        let evidence = dispute_mut.evidence_mut().unwrap();
        evidence.set_bond_disposition(BOND_REFUNDABLE);
        evidence.set_dispute_round(7);
    }
    let decoded_dispute = run_decoder("bundle-verification-dispute-v2", &dispute_bytes);
    assert_eq!(decoded_dispute["layout_version"], 4);
    assert_eq!(decoded_dispute["state"]["bump"], 251);
    assert_eq!(decoded_dispute["state"]["bond_lamports"], 9_000_000);
    assert_eq!(decoded_dispute["bond_disposition"], BOND_REFUNDABLE);
    assert_eq!(decoded_dispute["dispute_round"], 7);

    // MinerFluxBalance
    let mut balance = MinerFluxBalance::new();
    balance.amb = 12;
    balance.lamports = 345_000;
    balance.micro_lamports = 678;
    let decoded_balance = run_decoder("miner-flux-balance", bytemuck::bytes_of(&balance));
    assert_eq!(decoded_balance["layout_version"], 1);
    assert_eq!(decoded_balance["amb"], 12);
    assert_eq!(decoded_balance["lamports"], 345_000);
    assert_eq!(decoded_balance["micro_lamports"], 678);
}
