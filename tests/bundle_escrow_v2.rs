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
    AccountDiscriminator, AccountHeaderV1, AccountLayoutVersion, BundleEscrowLifecycleV4Data,
    BundleEscrowPricingV4Data, BundleEscrowV2, BundleEscrowV2ReservedData, BundleEscrowV2Status,
    InvalidBundleEscrowV2Transition, Pubkey, RequestTier, VERIFIERS_PER_AUCTION,
    VERIFIER_SELECTION_PHASE_INITIAL, VERIFIER_SELECTION_PHASE_REPLACEMENT,
};
use memoffset::offset_of;
use std::mem::size_of;

fn test_pubkey(byte: u8) -> Pubkey {
    [byte; 32].into()
}

#[test]
fn bundle_escrow_v2_status_round_trips_through_raw_values() {
    assert_eq!(
        BundleEscrowV2Status::try_from(0),
        Ok(BundleEscrowV2Status::Open)
    );
    assert_eq!(
        BundleEscrowV2Status::try_from(5),
        Ok(BundleEscrowV2Status::Expired)
    );
    assert_eq!(
        BundleEscrowV2Status::try_from(6),
        Ok(BundleEscrowV2Status::ProvisionalVerified)
    );
    assert_eq!(
        BundleEscrowV2Status::try_from(7),
        Ok(BundleEscrowV2Status::ProvisionalRejected)
    );
    assert_eq!(
        BundleEscrowV2Status::try_from(8),
        Ok(BundleEscrowV2Status::Disputed)
    );
    assert_eq!(u64::from(BundleEscrowV2Status::Awarded), 1);
    assert_eq!(BundleEscrowV2Status::try_from(99), Err(99));
}

#[test]
fn bundle_escrow_v2_status_identifies_terminal_states() {
    assert!(!BundleEscrowV2Status::Open.is_terminal());
    assert!(!BundleEscrowV2Status::Awarded.is_terminal());
    assert!(BundleEscrowV2Status::FinalizedVerified.is_terminal());
    assert!(BundleEscrowV2Status::FinalizedRejected.is_terminal());
    assert!(BundleEscrowV2Status::Expired.is_terminal());
    assert!(!BundleEscrowV2Status::ProvisionalVerified.is_terminal());
    assert!(!BundleEscrowV2Status::ProvisionalRejected.is_terminal());
    assert!(!BundleEscrowV2Status::Disputed.is_terminal());
}

#[test]
fn bundle_escrow_v2_status_matches_on_associated_constants() {
    let label = match BundleEscrowV2Status::ResultPosted {
        BundleEscrowV2Status::Open => "open",
        BundleEscrowV2Status::Awarded => "awarded",
        BundleEscrowV2Status::ResultPosted => "result-posted",
        BundleEscrowV2Status::FinalizedVerified => "finalized-verified",
        BundleEscrowV2Status::FinalizedRejected => "finalized-rejected",
        BundleEscrowV2Status::Expired => "expired",
        _ => "invalid",
    };

    assert_eq!(label, "result-posted");
}

#[test]
fn bundle_escrow_v2_v2_bytes_round_trip() {
    let bundle = BundleEscrowV2 {
        status: BundleEscrowV2Status::Awarded,
        reward_tier: u64::from(RequestTier::Standard),
        bundle_version: 13,
        total_input_tokens: 21,
        ..Default::default()
    };
    let mut bytes = vec![0u8; BundleEscrowV2::LEN_V2];

    assert!(bundle.write_v2_bytes(&mut bytes));

    let parsed = BundleEscrowV2::from_bytes(&bytes).unwrap();
    assert_eq!(parsed.layout().version, AccountLayoutVersion::V2);
    assert_eq!(parsed.status, BundleEscrowV2Status::Awarded);
    assert_eq!(parsed.bundle_version, 13);
    assert_eq!(parsed.total_input_tokens, 21);
    assert_eq!(parsed.provisional_challenge_deadline_slot(), 0);
}

#[test]
fn bundle_escrow_v2_reserved_metadata_round_trips() {
    let bundle = BundleEscrowV2::default();
    let mut bytes = vec![0u8; BundleEscrowV2::LEN_V2];
    assert!(bundle.write_v2_bytes(&mut bytes));

    {
        let mut parsed = BundleEscrowV2::from_bytes_mut(&mut bytes).unwrap();
        assert!(parsed.set_provisional_challenge_deadline_slot(77));
        assert!(parsed.begin_verifier_selection(88, 9, VERIFIER_SELECTION_PHASE_REPLACEMENT, 3, 2,));
        let reserved = parsed.reserved_v2_mut().unwrap();
        reserved.paid_verification_dispute_bond_lamports = 11;
        reserved.winner_auction_credits = 22;
        reserved.max_auction_credits_per_update = 33;
        reserved.missed_verification_dispute_window_slots = 44;
        reserved.replacement_verification_window_slots = 55;
        reserved.paid_verification_dispute_window_slots = 66;
        assert_ne!(parsed.reserved_v2().unwrap().verifier_selection_pending, 0);
        assert!(!parsed.begin_verifier_selection(99, 10, VERIFIER_SELECTION_PHASE_INITIAL, 1, 1,));
    }

    {
        let parsed = BundleEscrowV2::from_bytes(&bytes).unwrap();
        let reserved = parsed.reserved_v2().unwrap();
        assert_eq!(parsed.provisional_challenge_deadline_slot(), 77);
        assert_ne!(reserved.verifier_selection_pending, 0);
        assert_eq!(reserved.verifier_selection_slot, 88);
        assert_eq!(reserved.verifier_selection_epoch, 9);
        assert_eq!(
            reserved.verifier_selection_phase,
            VERIFIER_SELECTION_PHASE_REPLACEMENT
        );
        assert_eq!(reserved.verifier_count, 3);
        assert_eq!(reserved.verifier_quorum, 2);
        assert_eq!(reserved.paid_verification_dispute_bond_lamports, 11);
        assert_eq!(reserved.winner_auction_credits, 22);
        assert_eq!(reserved.max_auction_credits_per_update, 33);
        assert_eq!(reserved.missed_verification_dispute_window_slots, 44);
        assert_eq!(reserved.replacement_verification_window_slots, 55);
        assert_eq!(reserved.paid_verification_dispute_window_slots, 66);
    }

    let mut parsed = BundleEscrowV2::from_bytes_mut(&mut bytes).unwrap();
    assert!(parsed.complete_verifier_selection());
    assert!(!parsed.complete_verifier_selection());
    let reserved = parsed.reserved_v2().unwrap();
    assert_eq!(reserved.verifier_selection_pending, 0);
    assert_eq!(reserved.verifier_count, 3);
    assert_eq!(reserved.verifier_quorum, 2);
}

#[test]
fn bundle_escrow_v2_reserved_layout_is_typed_and_stable() {
    assert_eq!(size_of::<BundleEscrowV2ReservedData>(), 64);
    assert_eq!(
        size_of::<BundleEscrowV2ReservedData>(),
        ambient_auction_api::CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES
    );
    macro_rules! assert_offset {
        ($field:ident, $offset:literal) => {
            assert_eq!(offset_of!(BundleEscrowV2ReservedData, $field), $offset)
        };
    }
    assert_offset!(provisional_challenge_deadline_slot, 0);
    assert_offset!(verifier_selection_slot, 8);
    assert_offset!(verifier_selection_epoch, 16);
    assert_offset!(paid_verification_dispute_bond_lamports, 24);
    assert_offset!(winner_auction_credits, 32);
    assert_offset!(max_auction_credits_per_update, 40);
    assert_offset!(missed_verification_dispute_window_slots, 48);
    assert_offset!(replacement_verification_window_slots, 52);
    assert_offset!(paid_verification_dispute_window_slots, 56);
    assert_offset!(verifier_selection_phase, 60);
    assert_offset!(verifier_selection_pending, 61);
    assert_offset!(verifier_count, 62);
    assert_offset!(verifier_quorum, 63);
    assert_eq!(
        bytemuck::bytes_of(&BundleEscrowV2ReservedData::default()),
        &[0u8; 64]
    );
}

#[test]
fn bundle_escrow_v4_combined_layout_is_stable() {
    assert_eq!(size_of::<BundleEscrowLifecycleV4Data>(), 48);
    assert_eq!(size_of::<BundleEscrowPricingV4Data>(), 40);
    assert_eq!(
        offset_of!(BundleEscrowPricingV4Data, pricing_posted_page_bitmap),
        0
    );
    assert_eq!(offset_of!(BundleEscrowPricingV4Data, pricing_sealed), 1);
    assert_eq!(offset_of!(BundleEscrowPricingV4Data, _reserved0), 2);
    assert_eq!(offset_of!(BundleEscrowPricingV4Data, pricing_commitment), 8);
    assert_eq!(BundleEscrowV2::LEN_V4_ORIGINAL, 656);
    assert_eq!(
        BundleEscrowV2::LEN_V4,
        BundleEscrowV2::LEN_V4_ORIGINAL + size_of::<ambient_auction_api::FluxEscrowAward>()
    );
    assert_eq!(
        BundleEscrowV2::LEN_V4_ORIGINAL,
        BundleEscrowV2::LEN_V2
            + size_of::<BundleEscrowLifecycleV4Data>()
            + size_of::<BundleEscrowPricingV4Data>()
    );
    assert_eq!(
        BundleEscrowV2::account_len(AccountLayoutVersion::V4),
        BundleEscrowV2::LEN_V4
    );
}

#[test]
fn bundle_escrow_v4_round_trips_lifecycle_and_pricing() {
    let bundle = BundleEscrowV2 {
        bundle_version: 17,
        bundle_hash: [4; 32],
        max_output_tokens: 1_000,
        ..Default::default()
    };
    let mut bytes = vec![0xFF; BundleEscrowV2::LEN_V4];

    assert!(bundle.write_bytes_with_layout(&mut bytes, AccountLayoutVersion::V4));
    assert_eq!(bytes[1], 4);

    // A fresh V4 account clears both metadata slices.
    {
        let state = BundleEscrowV2::from_bytes(&bytes).unwrap();
        assert_eq!(state.layout().version, AccountLayoutVersion::V4);
        assert_eq!(state.bundle_version, 17);
        assert_eq!(state.bundle_hash, [4; 32]);
        assert_eq!(state.max_output_tokens, 1_000);
        assert_eq!(
            state.reserved_v2().unwrap(),
            &BundleEscrowV2ReservedData::default()
        );
        assert_eq!(
            state.lifecycle().unwrap(),
            &BundleEscrowLifecycleV4Data::default()
        );
        assert_eq!(
            state.pricing().unwrap(),
            &BundleEscrowPricingV4Data::default()
        );
    }

    {
        let mut state = BundleEscrowV2::from_bytes_mut(&mut bytes).unwrap();
        state.reserved_v2_mut().unwrap().verifier_quorum = 2;
        state.lifecycle_mut().unwrap().expected_page_count = 3;
        state.lifecycle_mut().unwrap().allocated_page_bitmap = 0b0000_0111;
        state.lifecycle_mut().unwrap().small_credit_mint = [5; 32].into();
        state.lifecycle_mut().unwrap().small_credit_amount = 1234;
        let pricing = state.pricing_mut().unwrap();
        pricing.pricing_posted_page_bitmap = 0b0000_0101;
        pricing.pricing_sealed = 1;
        pricing.pricing_commitment = [9; 32];
    }

    let state = BundleEscrowV2::from_bytes(&bytes).unwrap();
    assert_eq!(state.reserved_v2().unwrap().verifier_quorum, 2);
    assert_eq!(state.lifecycle().unwrap().expected_page_count, 3);
    assert_eq!(
        state.lifecycle().unwrap().allocated_page_bitmap,
        0b0000_0111
    );
    assert_eq!(state.lifecycle().unwrap().small_credit_mint, [5; 32]);
    assert_eq!(state.lifecycle().unwrap().small_credit_amount, 1234);
    assert_eq!(
        state.pricing().unwrap().pricing_posted_page_bitmap,
        0b0000_0101
    );
    assert_eq!(state.pricing().unwrap().pricing_sealed, 1);
    assert_eq!(state.pricing().unwrap().pricing_commitment, [9; 32]);
    assert_eq!(bytes[568], 3);
    assert_eq!(bytes[569], 0b0000_0111);
    assert_eq!(&bytes[576..608], &[5; 32]);
    assert_eq!(&bytes[608..616], &1234_u64.to_le_bytes());
    assert_eq!(&bytes[624..656], &[9; 32]);

    assert_eq!(bytes[616], 0b0000_0101);
    assert_eq!(bytes[617], 1);
}

#[test]
fn bundle_escrow_v2_v1_bytes_round_trip() {
    let bundle = BundleEscrowV2 {
        status: BundleEscrowV2Status::Awarded,
        reward_tier: u64::from(RequestTier::Standard),
        bundle_version: 7,
        total_input_tokens: 11,
        ..Default::default()
    };
    let mut bytes = vec![0u8; BundleEscrowV2::LEN];

    assert!(bundle.write_v1_bytes(&mut bytes));
    assert_eq!(
        &bytes[..AccountHeaderV1::LEN],
        bytemuck::bytes_of(&AccountHeaderV1::new(AccountDiscriminator::BundleEscrowV2))
    );

    let parsed = BundleEscrowV2::from_bytes(&bytes).unwrap();
    assert_eq!(parsed.status, BundleEscrowV2Status::Awarded);
    assert_eq!(parsed.bundle_version, 7);

    let copied = BundleEscrowV2::read(&bytes).unwrap();
    assert_eq!(copied, bundle);
}

#[test]
fn bundle_escrow_v2_rejects_wrong_discriminator() {
    let bundle = BundleEscrowV2::default();
    let mut bytes = vec![0u8; BundleEscrowV2::LEN];
    assert!(bundle.write_v1_bytes(&mut bytes));
    bytes[0] = AccountDiscriminator::BundleVerifierPageV2 as u8;

    assert!(BundleEscrowV2::from_bytes(&bytes).is_none());
}

#[test]
fn bundle_escrow_v2_rejects_wrong_version() {
    let bundle = BundleEscrowV2::default();
    let mut bytes = vec![0u8; BundleEscrowV2::LEN];
    assert!(bundle.write_v1_bytes(&mut bytes));
    bytes[1] = AccountLayoutVersion::LegacyV0 as u8;

    assert!(BundleEscrowV2::from_bytes(&bytes).is_none());
}

#[test]
fn bundle_escrow_v2_rejects_wrong_length() {
    let bytes = vec![0u8; BundleEscrowV2::LEN - 1];
    assert!(BundleEscrowV2::from_bytes(&bytes).is_none());
}

#[test]
fn bundle_version_is_not_layout_version() {
    let bundle = BundleEscrowV2 {
        bundle_version: 99,
        ..Default::default()
    };
    let mut bytes = vec![0u8; BundleEscrowV2::LEN];
    assert!(bundle.write_v1_bytes(&mut bytes));

    let parsed = BundleEscrowV2::from_bytes(&bytes).unwrap();
    assert_eq!(parsed.bundle_version, 99);
    assert_eq!(parsed.header().version, AccountLayoutVersion::V1 as u8);
}

#[test]
fn bundle_escrow_v2_award_updates_coupled_fields() {
    let mut bundle = BundleEscrowV2::default();
    let selected_verifiers = [test_pubkey(4), test_pubkey(5), test_pubkey(6)];

    bundle
        .commit_award([7; 32], test_pubkey(1), test_pubkey(2), 42)
        .unwrap();

    assert_eq!(bundle.status, BundleEscrowV2Status::Open);
    bundle.complete_award(selected_verifiers).unwrap();
    assert_eq!(bundle.status, BundleEscrowV2Status::Awarded);
    assert_eq!(bundle.auction_hash, [7; 32]);
    assert_eq!(bundle.winner_node_pubkey, test_pubkey(1));
    assert_eq!(bundle.winner_vote_account, test_pubkey(2));
    assert_eq!(bundle.clearing_price_per_output_token, 42);
    assert_eq!(bundle.selected_verifiers, selected_verifiers);
}

#[test]
fn bundle_escrow_v2_post_result_updates_coupled_fields() {
    let mut bundle = BundleEscrowV2 {
        status: BundleEscrowV2Status::Awarded,
        ..Default::default()
    };

    bundle.post_result([8; 32], 55).unwrap();

    assert_eq!(bundle.status, BundleEscrowV2Status::ResultPosted);
    assert_eq!(bundle.result_hash, [8; 32]);
    assert_eq!(bundle.posted_output_tokens, 55);
}

#[test]
fn bundle_escrow_v2_finalize_verified_updates_coupled_fields() {
    let mut bundle = BundleEscrowV2 {
        status: BundleEscrowV2Status::ResultPosted,
        ..Default::default()
    };

    bundle
        .finalize(
            BundleEscrowV2Status::FinalizedVerified,
            [9; 32],
            21,
            0,
            0b011,
            2,
            [5, 8, 0],
        )
        .unwrap();

    assert_eq!(bundle.status, BundleEscrowV2Status::FinalizedVerified);
    assert_eq!(bundle.verification_hash, [9; 32]);
    assert_eq!(bundle.accepted_output_tokens, 21);
    assert_eq!(bundle.verifier_page_count, 2);
    assert_eq!(bundle.verifier_reward_remaining, [5, 8, 0]);
    assert_eq!(bundle.quorum_verifier_bitmap, 0b011);
}

#[test]
fn bundle_escrow_v2_finalize_rejected_updates_coupled_fields() {
    let mut bundle = BundleEscrowV2 {
        status: BundleEscrowV2Status::ResultPosted,
        ..Default::default()
    };

    bundle
        .finalize(
            BundleEscrowV2Status::FinalizedRejected,
            [10; 32],
            0,
            0,
            0b101,
            0,
            [0; VERIFIERS_PER_AUCTION],
        )
        .unwrap();

    assert_eq!(bundle.status, BundleEscrowV2Status::FinalizedRejected);
    assert_eq!(bundle.verification_hash, [10; 32]);
    assert_eq!(bundle.accepted_output_tokens, 0);
    assert_eq!(bundle.quorum_verifier_bitmap, 0b101);
}

#[test]
fn bundle_escrow_v2_expire_accepts_each_preterminal_state() {
    for status in [
        BundleEscrowV2Status::Open,
        BundleEscrowV2Status::Awarded,
        BundleEscrowV2Status::ResultPosted,
    ] {
        let mut bundle = BundleEscrowV2 {
            status,
            ..Default::default()
        };
        bundle.expire().unwrap();
        assert_eq!(bundle.status, BundleEscrowV2Status::Expired);
    }
}

#[test]
fn bundle_escrow_v2_rejects_invalid_transitions() {
    let mut awarded = BundleEscrowV2 {
        status: BundleEscrowV2Status::Awarded,
        ..Default::default()
    };
    assert_eq!(
        awarded
            .award(
                [1; 32],
                test_pubkey(1),
                test_pubkey(2),
                1,
                [test_pubkey(3); 3]
            )
            .unwrap_err(),
        InvalidBundleEscrowV2Transition {
            from: BundleEscrowV2Status::Awarded,
            to: BundleEscrowV2Status::Awarded,
        }
    );

    let mut open = BundleEscrowV2::default();
    assert_eq!(
        open.post_result([2; 32], 5).unwrap_err(),
        InvalidBundleEscrowV2Transition {
            from: BundleEscrowV2Status::Open,
            to: BundleEscrowV2Status::ResultPosted,
        }
    );

    let mut result_posted = BundleEscrowV2 {
        status: BundleEscrowV2Status::ResultPosted,
        ..Default::default()
    };
    assert_eq!(
        result_posted
            .award(
                [3; 32],
                test_pubkey(1),
                test_pubkey(2),
                1,
                [test_pubkey(3); 3]
            )
            .unwrap_err(),
        InvalidBundleEscrowV2Transition {
            from: BundleEscrowV2Status::ResultPosted,
            to: BundleEscrowV2Status::Awarded,
        }
    );

    let mut finalized = BundleEscrowV2 {
        status: BundleEscrowV2Status::FinalizedVerified,
        ..Default::default()
    };
    assert_eq!(
        finalized.expire().unwrap_err(),
        InvalidBundleEscrowV2Transition {
            from: BundleEscrowV2Status::FinalizedVerified,
            to: BundleEscrowV2Status::Expired,
        }
    );
    assert_eq!(
        finalized
            .finalize(
                BundleEscrowV2Status::FinalizedRejected,
                [4; 32],
                0,
                0,
                0,
                0,
                [0; VERIFIERS_PER_AUCTION],
            )
            .unwrap_err(),
        InvalidBundleEscrowV2Transition {
            from: BundleEscrowV2Status::FinalizedVerified,
            to: BundleEscrowV2Status::FinalizedRejected,
        }
    );
}

#[test]
fn claim_verifier_reward_rejects_underflow_and_out_of_bounds_without_panicking() {
    let base = BundleEscrowV2 {
        status: BundleEscrowV2Status::FinalizedVerified,
        verifier_reward_remaining: [10, 20, 30],
        ..Default::default()
    };

    for (label, index, amount) in [
        ("out-of-bounds verifier index", VERIFIERS_PER_AUCTION, 1),
        ("shift-overflow verifier index", 8, 1),
        ("verifier reward underflow", 0, 11),
    ] {
        let mut escrow = base;
        assert_eq!(
            escrow.try_claim_verifier_reward(index, amount),
            None,
            "{label}: try_claim_verifier_reward should return None"
        );
        assert_eq!(
            escrow, base,
            "{label}: failed try_claim must leave escrow state unchanged"
        );

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            escrow.claim_verifier_reward(index, amount)
        }));
        assert!(result.is_ok(), "{label}: claim_verifier_reward panicked");
        assert!(!result.unwrap(), "{label}: should return false");
        assert_eq!(
            escrow, base,
            "{label}: failed claim must leave escrow state unchanged"
        );
    }

    let mut escrow = base;
    assert_eq!(escrow.try_claim_verifier_reward(1, 5), Some(false));
    assert_eq!(escrow.verifier_reward_remaining[1], 15);
    assert_eq!(escrow.verifier_reward_claimed_bitmap, 0);

    assert_eq!(escrow.try_claim_verifier_reward(1, 15), Some(true));
    assert_eq!(escrow.verifier_reward_remaining[1], 0);
    assert_eq!(escrow.verifier_reward_claimed_bitmap, 1u8 << 1);

    assert!(escrow.claim_verifier_reward(2, 30));
    assert_eq!(escrow.verifier_reward_remaining[2], 0);
    assert_eq!(
        escrow.verifier_reward_claimed_bitmap,
        (1u8 << 1) | (1u8 << 2)
    );
}

#[test]
fn bundle_escrow_pricing_v4_consistency_checks_all_invariants() {
    assert!(BundleEscrowPricingV4Data::default().is_consistent());
    assert!(BundleEscrowPricingV4Data {
        pricing_posted_page_bitmap: 0,
        pricing_sealed: 0,
        _reserved0: [0; 6],
        pricing_commitment: [7; 32],
    }
    .is_consistent());
    assert!(BundleEscrowPricingV4Data {
        pricing_posted_page_bitmap: 0b101,
        pricing_sealed: 0,
        _reserved0: [0; 6],
        pricing_commitment: [7; 32],
    }
    .is_consistent());
    assert!(BundleEscrowPricingV4Data {
        pricing_posted_page_bitmap: 0b111,
        pricing_sealed: 1,
        _reserved0: [0; 6],
        pricing_commitment: [7; 32],
    }
    .is_consistent());

    for (label, invalid) in [
        (
            "unpriced with pricing_sealed = 1",
            BundleEscrowPricingV4Data {
                pricing_sealed: 1,
                ..Default::default()
            },
        ),
        (
            "unpriced with posted page bitmap",
            BundleEscrowPricingV4Data {
                pricing_posted_page_bitmap: 1,
                ..Default::default()
            },
        ),
        (
            "unpriced with nonzero _reserved0",
            BundleEscrowPricingV4Data {
                _reserved0: [0, 0, 0, 0, 0, 1],
                ..Default::default()
            },
        ),
        (
            "priced with pricing_sealed > 1",
            BundleEscrowPricingV4Data {
                pricing_posted_page_bitmap: 0b111,
                pricing_sealed: 2,
                _reserved0: [0; 6],
                pricing_commitment: [7; 32],
            },
        ),
        (
            "priced with out-of-range page bitmap bit",
            BundleEscrowPricingV4Data {
                pricing_posted_page_bitmap: 0b1000,
                pricing_sealed: 0,
                _reserved0: [0; 6],
                pricing_commitment: [7; 32],
            },
        ),
        (
            "priced with nonzero _reserved0",
            BundleEscrowPricingV4Data {
                pricing_posted_page_bitmap: 0b001,
                pricing_sealed: 0,
                _reserved0: [1, 0, 0, 0, 0, 0],
                pricing_commitment: [7; 32],
            },
        ),
    ] {
        assert!(
            !invalid.is_consistent(),
            "{label}: BundleEscrowPricingV4Data::is_consistent must reject corrupt pricing state"
        );
    }
}
