#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::wildcard_enum_match_arm
)]

use ambient_auction_api::*;
use memoffset::offset_of;

const _: () = assert!(ReplayFaultKind::COUNT <= REPLAY_FAULT_KIND_CAPACITY);

fn policy() -> ReplayPolicyV1 {
    let mut suspension_hours = [0; REPLAY_FAULT_KIND_CAPACITY];
    suspension_hours[ReplayFaultKind::Mismatch as usize] = 168;
    suspension_hours[ReplayFaultKind::FalseFlag as usize] = 24;
    ReplayPolicyV1 {
        class_id: [7; 32],
        version: REPLAY_POLICY_V1_VERSION,
        tier_mask: tier_bit(RequestTier::Large),
        arbiters: 3,
        hold_slots: 9_000,
        forfeit_mask: 1 << ReplayFaultKind::Mismatch as u16,
        suspension_hours,
        ..ReplayPolicyV1::default()
    }
}

#[test]
fn replay_policy_fills_the_former_reserved_words() {
    assert_eq!(ReplayPolicyV1::LEN, 96);
    assert_eq!(std::mem::align_of::<ReplayPolicyV1>(), 8);
    assert_eq!(offset_of!(ReplayPolicyV1, class_id), 0);
    assert_eq!(offset_of!(ReplayPolicyV1, version), 32);
    assert_eq!(offset_of!(ReplayPolicyV1, tier_mask), 33);
    assert_eq!(offset_of!(ReplayPolicyV1, arbiters), 34);
    assert_eq!(offset_of!(ReplayPolicyV1, hold_slots), 40);
    assert_eq!(offset_of!(ReplayPolicyV1, forfeit_mask), 64);
    assert_eq!(offset_of!(ReplayPolicyV1, suspension_hours), 66);
    assert_eq!(offset_of!(ConfigPolicyV2, reserved_words), 1_448);
    assert_eq!(ConfigPolicyV2::LEN, 1_568);
    let mut config = ConfigPolicyV2::production_default();
    config.set_replay_policy(policy());
    assert_eq!(config.replay_policy(), policy());
    assert_eq!(
        &bytemuck::bytes_of(&config)[1448..1544],
        bytemuck::bytes_of(&policy())
    );
    assert_eq!(
        ConfigPolicyV2::production_default().replay_policy(),
        ReplayPolicyV1::default()
    );
}

#[test]
fn replay_policy_validation() {
    assert!(ReplayPolicyV1::default().validate());
    assert!(!ReplayPolicyV1::default().enabled());
    let ok = policy();
    assert!(ok.validate());
    assert!(ok.is_replay_tier(RequestTier::Large));
    assert!(!ok.is_replay_tier(RequestTier::Standard));
    assert!(ok.forfeits(ReplayFaultKind::Mismatch));
    assert!(!ok.forfeits(ReplayFaultKind::FalseFlag));
    assert_eq!(ok.suspension_hours(ReplayFaultKind::FalseFlag), 24);

    let bad: [fn(&mut ReplayPolicyV1); 13] = [
        |p| p.version = 2,
        |p| p.class_id = [0; 32],
        |p| p.tier_mask = 0,
        |p| p.tier_mask = tier_bit(RequestTier::Small),
        |p| p.tier_mask |= 1 << 5,
        |p| p.arbiters = 0,
        |p| p.arbiters = MAX_REPLAY_ARBITERS + 1,
        |p| p._reserved0[4] = 1,
        |p| p.hold_slots = 0,
        |p| p.hold_slots = u64::from(u32::MAX) + 1,
        |p| p._reserved1[0] = 1,
        |p| p.forfeit_mask = 1 << ReplayFaultKind::COUNT,
        |p| p.suspension_hours[ReplayFaultKind::COUNT] = 1,
    ];
    for (case, mutate) in bad.iter().enumerate() {
        let mut p = ok;
        mutate(&mut p);
        assert!(!p.validate(), "case {case} should be invalid");
    }
    // Off means every byte is zero.
    let mut off = ReplayPolicyV1 { version: 0, ..ok };
    assert!(!off.validate());
    off = ReplayPolicyV1::default();
    off.hold_slots = 1;
    assert!(!off.validate());
}

#[test]
fn fault_kinds_round_trip_the_coordinator_names() {
    for kind in ReplayFaultKind::ALL {
        assert_eq!(ReplayFaultKind::from_name(kind.as_str()), Some(kind));
    }
    assert_eq!(ReplayFaultKind::from_name("verifier_timeout"), None);
}

#[test]
fn replay_anchor_matches_the_service_account_bytes() {
    let mut bytes = [0u8; 480];
    bytes[..2].copy_from_slice(&[11, 1]);
    bytes[8..40].fill(1);
    bytes[40..72].fill(2);
    bytes[72..80].copy_from_slice(&5_u64.to_le_bytes());
    bytes[80..88].copy_from_slice(&1_u64.to_le_bytes());
    bytes[88] = 254;
    bytes[96..104].copy_from_slice(&5_u64.to_le_bytes());
    bytes[104..112].copy_from_slice(&105_u64.to_le_bytes());
    bytes[112..144].fill(3);
    let mut state = ReplayAnchorV1::from_bytes(&bytes).unwrap();
    assert_eq!(state.miner_node.inner(), [1; 32]);
    assert_eq!(state.engine, [2; 32]);
    assert_eq!(state.bump, 254);
    assert_eq!(state.recent[0].span_id, 5);
    assert_eq!(state.recent[0].slot, 105);
    assert_eq!(state.recent[0].commit_sha256, [3; 32]);
    let mut copy = [0; 480];
    assert!(state.write_bytes(&mut copy));
    assert_eq!(copy, bytes);
    for span in 6..16 {
        assert!(state.push(ReplayAnchorEntryV1 {
            span_id: span,
            slot: 100 + span,
            commit_sha256: [span as u8; 32],
        }));
    }
    assert_eq!(state.first_span_id, 5);
    assert_eq!(state.anchor_count, 11);
    assert_eq!(state.recent[2].span_id, 15);
    state.anchor_count = u64::MAX;
    let before = state;
    assert!(!state.push(ReplayAnchorEntryV1::default()));
    assert_eq!(state, before);
    for offset in 0..8 {
        let mut invalid = bytes;
        invalid[offset] ^= 1;
        assert!(ReplayAnchorV1::from_bytes(&invalid).is_none());
    }
    assert!(ReplayAnchorV1::from_bytes(&bytes[..479]).is_none());
    let mut oversized = bytes.to_vec();
    oversized.push(0);
    assert!(ReplayAnchorV1::from_bytes(&oversized).is_none());
}

#[test]
fn replay_lane_and_dispute_round_use_separate_bytes() {
    let mut lifecycle = BundleEscrowLifecycleV4Data::default();
    lifecycle.set_replay_dispute_round(1);
    assert!(!lifecycle.replay_lane_enabled());
    lifecycle.set_replay_lane_enabled(true);
    assert_eq!(lifecycle.replay_dispute_round(), 1);
    lifecycle.advance_replay_dispute_round();
    assert!(lifecycle.replay_lane_enabled());
    assert_eq!(&bytemuck::bytes_of(&lifecycle)[2..8], &[1, 0, 2, 0, 0, 0]);
    lifecycle.set_replay_lane_enabled(false);
    assert_eq!(lifecycle.replay_dispute_round(), 2);
    assert!(!lifecycle.replay_lane_enabled());
}
