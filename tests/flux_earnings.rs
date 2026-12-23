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
use bytemuck::Zeroable;

#[test]
fn native_units_carry_without_losing_a_fraction() {
    let balance = MinerFluxBalance::new()
        .credit(999_999_999, 999_999)
        .unwrap();
    let next = balance.credit(0, 1).unwrap();
    assert_eq!((next.amb, next.lamports, next.micro_lamports), (1, 0, 0));
    assert_eq!(next.whole_lamports(), Some(1_000_000_000));
    assert_eq!(balance.backing_lamports(), next.backing_lamports());

    let mut sum = MinerFluxBalance::new();
    for _ in 0..1_000 {
        sum = sum.credit(22, 48_000).unwrap();
    }
    assert_eq!(sum.whole_lamports(), Some(22_048));
    assert_eq!(sum.micro_lamports, 0);
    assert_eq!(
        MinerFluxBalance::from_bytes(bytemuck::bytes_of(&sum)),
        Some(&sum)
    );
    let max = MinerFluxBalance::new().credit(u64::MAX, 0).unwrap();
    assert_eq!(max.backing_lamports(), Some(u64::MAX));
    assert_eq!(max.credit(0, 1).unwrap().backing_lamports(), None);
    assert!(sum.credit(0, 1_000_000).is_none());
}

#[test]
fn paid_dispute_bond_includes_the_saved_flux_fraction() {
    let flux_size = BundleEscrowV2::LEN_V4;
    for (size, whole, micro, bps, expected) in [
        (flux_size, 1_900, 0, 100, Some(19)),
        (flux_size, 1_900, 48_000, 100, Some(20)),
        (flux_size, 1_900, 48_000, 0, Some(19)),
        (flux_size, 50, 10_000, 7_500, Some(38)),
        (BundleEscrowV2::LEN_V4_ORIGINAL, 1_901, 0, 100, Some(20)),
        (flux_size, u64::MAX, 1, 10_000, None),
    ] {
        let mut bytes = vec![0; size];
        let mut payout = BundleEscrowV2 {
            winner_payout_lamports: whole,
            ..Default::default()
        };
        payout.set_paid_dispute_bond_bps(bps);
        assert!(payout.write_bytes_with_layout(&mut bytes, AccountLayoutVersion::V4));
        let mut escrow = BundleEscrowV2::from_bytes_mut(&mut bytes).unwrap();
        if let Some(award) = escrow.flux_award_mut() {
            award.has_flux_pricing = 1;
            award.lamports = 22; // The rest of the whole payout comes from ordinary jobs.
            award.micro_lamports = micro;
        }
        assert_eq!(escrow.paid_dispute_bond_lamports(19), expected);
        let escrow = BundleEscrowV2::from_bytes(&bytes).unwrap();
        assert_eq!(escrow.paid_dispute_bond_lamports(19), expected);
    }
}

#[test]
fn exact_awards_bind_the_marked_rows_and_remainders() {
    let entries = [BundleJobPricingV4::default(); 2];
    let ordinary = BundlePricingCommitmentV4Message::new([1; 32], &entries).unwrap();
    let whole = BundleFluxPricingCommitmentMessage::new([1; 32], &entries, 1, &[0, 0]).unwrap();
    let exact = BundleFluxPricingCommitmentMessage::new([1; 32], &entries, 1, &[1, 0]).unwrap();
    assert_ne!(ordinary.domain, exact.pricing.domain);
    assert_ne!(whole.as_bytes(), exact.as_bytes());
    assert!(BundleFluxPricingCommitmentMessage::new([1; 32], &entries, 4, &[0, 0]).is_none());
    assert!(BundleFluxPricingCommitmentMessage::new([1; 32], &entries, 1, &[0, 1]).is_none());
    assert!(
        BundleFluxPricingCommitmentMessage::new([1; 32], &entries, 1, &[1_000_000, 0]).is_none()
    );
}

#[test]
fn old_v4_accounts_remain_readable_and_new_extensions_round_trip() {
    for size in [BundleEscrowV2::LEN_V4_ORIGINAL, BundleEscrowV2::LEN_V4] {
        let mut bytes = vec![0; size];
        assert!(
            BundleEscrowV2::default().write_bytes_with_layout(&mut bytes, AccountLayoutVersion::V4)
        );
        let mut escrow = BundleEscrowV2::from_bytes_mut(&mut bytes).unwrap();
        assert!(escrow.pricing().is_some());
        if let Some(award) = escrow.flux_award_mut() {
            award.has_flux_pricing = 1;
            award.micro_lamports = 48_000;
        }
        assert_eq!(
            BundleEscrowV2::from_bytes(&bytes)
                .unwrap()
                .flux_award()
                .map(|a| a.micro_lamports),
            (size == BundleEscrowV2::LEN_V4).then_some(48_000)
        );
    }
    for size in [
        BundleVerifierPageV2::LEN_V4_ORIGINAL,
        BundleVerifierPageV2::LEN_V4,
    ] {
        let mut bytes = vec![0; size];
        assert!(BundleVerifierPageV2::default()
            .write_bytes_with_layout(&mut bytes, AccountLayoutVersion::V4));
        let mut page = BundleVerifierPageV2::from_bytes_mut(&mut bytes).unwrap();
        assert!(page.pricing().is_some());
        if let Some(flux) = page.flux_pricing_mut() {
            flux.job_bitmap = 2;
            flux.micro_lamports[1] = 7;
            assert!(flux.is_valid(2));
            assert!(!flux.is_valid(1));
        }
        assert_eq!(
            BundleVerifierPageV2::from_bytes(&bytes)
                .unwrap()
                .flux_pricing()
                .map(|p| p.micro_lamports[1]),
            (size == BundleVerifierPageV2::LEN_V4).then_some(7)
        );
    }
}

#[test]
fn zero_and_nonzero_flux_remainders_have_distinct_signed_messages() {
    let msg = FinalizeBundleVerificationV2Message::new(
        [1; 32],
        7,
        [2; 32],
        [3; 32],
        [4; 32],
        [5; 32],
        VerificationVerdictV2::Verified,
        512,
        22,
        9_007_199_254_740_993,
    );
    assert_ne!(msg.to_bytes(), msg.with_flux_remainder(0).to_bytes());
    let bytes = msg.with_flux_remainder(48_000).to_bytes();
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(hex, include_str!("fixtures/finalize-flux.hex").trim());
    let args = FinalizeBundleVerificationV2Args::zeroed();
    assert_eq!(args.flux_remainder(), Some(None));
    assert_eq!(args.with_flux_remainder(0).flux_remainder(), Some(Some(0)));
    assert_eq!(args.with_flux_remainder(1_000_000).flux_remainder(), None);
}

#[test]
fn replay_dispute_round_preserves_the_replay_flag() {
    let mut lifecycle = ambient_auction_api::BundleEscrowLifecycleV4Data::default();
    bytemuck::bytes_of_mut(&mut lifecycle)[2] = 1; // Existing replay-lane flag on replay-enabled programs.
    lifecycle.set_replay_dispute_round(0x01020304);
    assert_eq!(&bytemuck::bytes_of(&lifecycle)[2..8], &[1, 0, 4, 3, 2, 1]);
    assert_eq!(lifecycle.replay_dispute_round(), 0x01020304);
    lifecycle.advance_replay_dispute_round();
    assert_eq!(lifecycle.replay_dispute_round(), 0x01020305);
    assert_eq!(&bytemuck::bytes_of(&lifecycle)[2..8], &[1, 0, 5, 3, 2, 1]);
}

#[test]
fn pre_replay_dispute_round_preserves_original_offsets() {
    let mut lifecycle = ambient_auction_api::BundleEscrowLifecycleV4Data::default();
    lifecycle.set_pre_replay_dispute_round(1);
    assert_eq!(lifecycle.pre_replay_dispute_round(), 1);
    assert_eq!(lifecycle.replay_dispute_round(), 0);
    bytemuck::bytes_of_mut(&mut lifecycle)[6] = 0xAA;
    bytemuck::bytes_of_mut(&mut lifecycle)[7] = 0xBB;
    lifecycle.set_pre_replay_dispute_round(0x01020304);
    assert_eq!(
        &bytemuck::bytes_of(&lifecycle)[2..8],
        &[4, 3, 2, 1, 0xAA, 0xBB]
    );
    assert_eq!(lifecycle.pre_replay_dispute_round(), 0x01020304);
    lifecycle.advance_pre_replay_dispute_round();
    assert_eq!(lifecycle.pre_replay_dispute_round(), 0x01020305);
    assert_eq!(
        &bytemuck::bytes_of(&lifecycle)[2..8],
        &[5, 3, 2, 1, 0xAA, 0xBB]
    );
}

#[test]
fn paid_dispute_bond_rejects_corrupt_flux_award_fields() {
    assert!(FluxEscrowAward::default().is_valid());
    assert!(FluxEscrowAward {
        lamports: 123,
        micro_lamports: MICRO_LAMPORTS_PER_LAMPORT - 1,
        has_flux_pricing: 1,
        claimed: 0,
        _reserved: [0; 2],
    }
    .is_valid());
    assert!(FluxEscrowAward {
        lamports: 123,
        micro_lamports: 0,
        has_flux_pricing: 1,
        claimed: 1,
        _reserved: [0; 2],
    }
    .is_valid());

    let mut bytes = vec![0u8; BundleEscrowV2::LEN_V4];
    let mut raw = BundleEscrowV2 {
        winner_payout_lamports: 10_000,
        ..BundleEscrowV2::default()
    };
    raw.set_paid_dispute_bond_bps(100);
    assert!(raw.write_bytes_with_layout(&mut bytes, AccountLayoutVersion::V4));

    for (label, corrupt_award) in [
        (
            "non-Flux with nonzero lamports",
            FluxEscrowAward {
                lamports: 50,
                micro_lamports: 0,
                has_flux_pricing: 0,
                claimed: 0,
                _reserved: [0; 2],
            },
        ),
        (
            "non-Flux with nonzero micro_lamports",
            FluxEscrowAward {
                lamports: 0,
                micro_lamports: 1,
                has_flux_pricing: 0,
                claimed: 0,
                _reserved: [0; 2],
            },
        ),
        (
            "non-Flux with nonzero claimed",
            FluxEscrowAward {
                lamports: 0,
                micro_lamports: 0,
                has_flux_pricing: 0,
                claimed: 1,
                _reserved: [0; 2],
            },
        ),
        (
            "has_flux_pricing > 1",
            FluxEscrowAward {
                lamports: 50,
                micro_lamports: 0,
                has_flux_pricing: 2,
                claimed: 0,
                _reserved: [0; 2],
            },
        ),
        (
            "Flux with claimed > 1",
            FluxEscrowAward {
                lamports: 50,
                micro_lamports: 0,
                has_flux_pricing: 1,
                claimed: 2,
                _reserved: [0; 2],
            },
        ),
        (
            "Flux with micro_lamports >= MICRO_LAMPORTS_PER_LAMPORT",
            FluxEscrowAward {
                lamports: 50,
                micro_lamports: MICRO_LAMPORTS_PER_LAMPORT,
                has_flux_pricing: 1,
                claimed: 0,
                _reserved: [0; 2],
            },
        ),
    ] {
        assert!(
            !corrupt_award.is_valid(),
            "{label}: FluxEscrowAward::is_valid must reject corrupt award"
        );
        let mut escrow = BundleEscrowV2::from_bytes_mut(&mut bytes).unwrap();
        *escrow.flux_award_mut().unwrap() = corrupt_award;
        assert_eq!(
            escrow.paid_dispute_bond_lamports(19),
            None,
            "{label}: paid_dispute_bond_lamports must reject corrupt FluxEscrowAward"
        );
    }
}

#[test]
fn dispute_round_advance_does_not_wrap_u32_max_to_zero() {
    let mut lifecycle = BundleEscrowLifecycleV4Data::default();
    lifecycle.set_replay_lane_enabled(true);
    assert_eq!(lifecycle.try_advance_replay_dispute_round(), Some(1));
    assert_eq!(lifecycle.replay_dispute_round(), 1);
    assert!(lifecycle.replay_lane_enabled());

    lifecycle.set_replay_dispute_round(u32::MAX);
    assert_eq!(lifecycle.try_advance_replay_dispute_round(), None);
    assert_eq!(lifecycle.replay_dispute_round(), u32::MAX);
    assert!(lifecycle.replay_lane_enabled());

    lifecycle.advance_replay_dispute_round();
    assert_eq!(
        lifecycle.replay_dispute_round(),
        u32::MAX,
        "advance_replay_dispute_round must not wrap u32::MAX to 0"
    );
    assert!(lifecycle.replay_lane_enabled());

    let mut pre_replay = BundleEscrowLifecycleV4Data::default();
    bytemuck::bytes_of_mut(&mut pre_replay)[6] = 0xAA;
    bytemuck::bytes_of_mut(&mut pre_replay)[7] = 0xBB;
    assert_eq!(pre_replay.try_advance_pre_replay_dispute_round(), Some(1));
    assert_eq!(pre_replay.pre_replay_dispute_round(), 1);
    assert_eq!(&bytemuck::bytes_of(&pre_replay)[6..8], &[0xAA, 0xBB]);

    pre_replay.set_pre_replay_dispute_round(u32::MAX);
    assert_eq!(pre_replay.try_advance_pre_replay_dispute_round(), None);
    assert_eq!(pre_replay.pre_replay_dispute_round(), u32::MAX);
    assert_eq!(&bytemuck::bytes_of(&pre_replay)[6..8], &[0xAA, 0xBB]);

    pre_replay.advance_pre_replay_dispute_round();
    assert_eq!(
        pre_replay.pre_replay_dispute_round(),
        u32::MAX,
        "advance_pre_replay_dispute_round must not wrap u32::MAX to 0"
    );
    assert_eq!(&bytemuck::bytes_of(&pre_replay)[6..8], &[0xAA, 0xBB]);
}
