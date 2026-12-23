#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::wildcard_enum_match_arm
)]

use ambient_auction_api::error::AuctionError;
use ambient_auction_api::{
    AccountLayoutVersion, ConfigPolicyV2, ConfigPolicyV2AuthorityKind, ConfigPolicyV2Flag,
    ConfigPolicyV2PatchKind, Pubkey, RequestTier, RequestTierConfigV2, SetConfigPolicyV2Args,
    SmallCreditSettings,
};
use bytemuck::Zeroable;
use memoffset::offset_of;
use std::mem::size_of;

#[test]
fn config_policy_v2_default_credit_cap_is_production_bounded() {
    let policy = ConfigPolicyV2::default();

    assert_eq!(policy.max_auction_credits_per_update, 1_000_000_000);
}

#[test]
fn config_policy_v2_default_windows_are_production_stage_windows() {
    let policy = ConfigPolicyV2::production_default();

    for tier in RequestTier::ALL {
        let tier_config = policy.tier_config(tier);
        assert_eq!(tier_config.settlement_window_slots, 32);
        assert_eq!(tier_config.result_window_slots, 32);
        assert_eq!(tier_config.verification_window_slots, 32);
        assert_eq!(tier_config.claim_window_slots, 32);
    }
}

#[test]
fn config_policy_v2_layout_size_stays_stable() {
    assert_eq!(ConfigPolicyV2::LEN, 1_568);
    assert_eq!(size_of::<ConfigPolicyV2>(), ConfigPolicyV2::LEN);
    assert_eq!(std::mem::align_of::<ConfigPolicyV2>(), 8);
    assert_eq!(offset_of!(ConfigPolicyV2, small_credit_mint), 1_320);
    assert_eq!(offset_of!(ConfigPolicyV2, small_credit_enabled), 1_352);
    assert_eq!(
        offset_of!(ConfigPolicyV2, small_credit_slash_authority),
        1_384
    );
    assert_eq!(
        offset_of!(ConfigPolicyV2, small_credit_slash_sequence),
        1_416
    );
    assert_eq!(offset_of!(ConfigPolicyV2, reserved_words), 1_448);
    assert_eq!(offset_of!(ConfigPolicyV2, v2_account_layout_version), 1_544);
    assert_eq!(
        offset_of!(ConfigPolicyV2, max_auction_credits_per_update),
        24
    );
    assert_eq!(
        offset_of!(ConfigPolicyV2, missed_verification_dispute_window_slots),
        1_288
    );
}

#[test]
fn config_policy_v2_round_trips_through_bytes() {
    let mut policy = ConfigPolicyV2 {
        max_auction_credits_per_update: 42,
        missed_verification_dispute_window_slots: 5,
        dispute_verification_window_slots: 7,
        paid_verification_dispute_window_slots: 11,
        paid_verification_dispute_bond_lamports: 13,
        ..ConfigPolicyV2::default()
    };

    assert_eq!(policy.paid_dispute_bond_bps(), 0);
    policy.set_paid_dispute_bond_bps(500);
    let decoded = *bytemuck::from_bytes::<ConfigPolicyV2>(bytemuck::bytes_of(&policy));
    assert_eq!(decoded.paid_dispute_bond_bps(), 500);
    assert_eq!(decoded, policy);
    assert_eq!(
        decoded.configured_v2_account_layout_version(),
        Ok(AccountLayoutVersion::V4)
    );
}

#[test]
fn config_policy_v2_rejects_unsupported_versions_and_keeps_the_v4_default() {
    let mut policy = ConfigPolicyV2::default();
    assert_eq!(
        policy.configured_v2_account_layout_version(),
        Ok(AccountLayoutVersion::V4)
    );

    assert_eq!(bytemuck::bytes_of(&policy)[1_544], 4);
    for version in [5, 6] {
        policy.v2_account_layout_version = version;
        assert_eq!(policy.configured_v2_account_layout_version(), Err(version));
    }

    policy.v2_account_layout_version = 3;
    assert_eq!(policy.configured_v2_account_layout_version(), Err(3));
}

#[test]
fn paid_dispute_bond_uses_the_saved_rate_and_rounds_up() {
    let mut escrow = ambient_auction_api::BundleEscrowV2 {
        winner_payout_lamports: u64::MAX,
        ..ambient_auction_api::BundleEscrowV2::default()
    };
    assert_eq!(escrow.paid_dispute_bond_lamports(19), Some(19));
    escrow.set_paid_dispute_bond_bps(10_000);
    assert_eq!(escrow.paid_dispute_bond_lamports(19), Some(u64::MAX));
    escrow.set_paid_dispute_bond_bps(100);
    escrow.winner_payout_lamports = 1_901;
    assert_eq!(escrow.paid_dispute_bond_lamports(19), Some(20));
    escrow.winner_payout_lamports = 0;
    assert_eq!(escrow.paid_dispute_bond_lamports(19), Some(19));
}

#[test]
fn config_policy_v2_validate_enforces_precedence_layout_and_slot_limit() {
    const MAX_SLOT_HISTORY: u64 = 512;

    let policy = ConfigPolicyV2::production_default();
    assert_eq!(
        policy.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Ok(())
    );

    // Legacy V2 policy passes for V2 callers and is rejected when V4 is required.
    let mut legacy = policy;
    legacy.v2_account_layout_version = u8::from(AccountLayoutVersion::V2);
    assert_eq!(
        legacy.validate(AccountLayoutVersion::V2, MAX_SLOT_HISTORY),
        Ok(())
    );
    legacy.v2_verifiers_per_auction = 0;
    assert_eq!(
        legacy.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Err(AuctionError::InvalidAccountLayoutVersion)
    );

    // Overlapping admin/service keys take precedence over layout version.
    let shared = Pubkey::from([7; 32]);
    let mut overlapping = legacy;
    overlapping.admin_authorities[0] = shared;
    overlapping.service_authorities[1] = shared;
    assert_eq!(
        overlapping.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Err(AuctionError::InvalidConfigPolicyV2Args)
    );

    // Runtime slot-history bound rejects windows exceeding the supplied limit.
    let mut over_limit = policy;
    over_limit.tier_configs[0].settlement_window_slots = MAX_SLOT_HISTORY;
    over_limit.tier_configs[0].result_window_slots = 1;
    assert_eq!(
        over_limit.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Err(AuctionError::InvalidTierConfig)
    );
}

#[test]
fn small_credit_patch_matches_the_enabled_flag_from_the_wire() {
    let mint = Pubkey::from([5; 32]);
    let patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::SMALL_CREDIT_SETTINGS,
        authority: mint,
        ..SetConfigPolicyV2Args::zeroed()
    };
    let mut policy = ConfigPolicyV2::production_default();
    policy.set_small_credit_settings(SmallCreditSettings {
        enabled: true,
        mint,
    });

    assert!(patch.matches_policy(&policy, Some(1)));
    assert!(!patch.matches_policy(&policy, Some(0)));
    assert!(!patch.matches_policy(&policy, None));
}

#[test]
fn config_policy_v2_validate_rejects_paid_dispute_bond_bps_above_10000() {
    const MAX_SLOT_HISTORY: u64 = 512;

    let mut policy = ConfigPolicyV2::production_default();
    policy.set_paid_dispute_bond_bps(0);
    assert_eq!(
        policy.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Ok(())
    );

    policy.set_paid_dispute_bond_bps(10_000);
    assert_eq!(
        policy.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Ok(())
    );

    policy.set_paid_dispute_bond_bps(10_001);
    assert_eq!(
        policy.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Err(AuctionError::InvalidTierConfig)
    );
}

#[test]
fn config_policy_v2_validate_rejects_unknown_flags_and_reserved1_padding() {
    const MAX_SLOT_HISTORY: u64 = 512;

    let mut unknown_flag = ConfigPolicyV2::production_default();
    unknown_flag.policy_flags = ambient_auction_api::ConfigPolicyV2Flags::from_bits_retain(1 << 6);
    assert_eq!(
        unknown_flag.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Err(AuctionError::InvalidConfigPolicyV2Args)
    );

    let mut high_flag = ConfigPolicyV2::production_default();
    high_flag.policy_flags = ambient_auction_api::ConfigPolicyV2Flags::from_bits_retain(1 << 63);
    assert_eq!(
        high_flag.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
        Err(AuctionError::InvalidConfigPolicyV2Args)
    );

    for reserved_idx in 2..6 {
        let mut dirty_reserved = ConfigPolicyV2::production_default();
        dirty_reserved._reserved1[reserved_idx] = 1;
        assert_eq!(
            dirty_reserved.validate(AccountLayoutVersion::V4, MAX_SLOT_HISTORY),
            Err(AuctionError::InvalidTierConfig),
            "_reserved1[{reserved_idx}] must be rejected when non-zero"
        );
    }
}

#[test]
fn set_config_policy_v2_matches_policy_covers_every_patch_kind() {
    let mut policy = ConfigPolicyV2::production_default();

    // 1. FLAGS
    let enabled_flags = ConfigPolicyV2Flag::AllowServiceOpenEscrowArgsBypass
        .mask()
        .union(ConfigPolicyV2Flag::AllowServiceResultPostOverride.mask());
    policy.policy_flags = enabled_flags;
    let flags_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::FLAGS,
        policy_flags: enabled_flags,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(flags_patch.matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        policy_flags: ConfigPolicyV2Flag::AllowServiceOpenEscrowArgsBypass.mask(),
        ..flags_patch
    }
    .matches_policy(&policy, None));

    // 2. AUTHORITY (admin and service slots, plus wrong slot / unknown authority kind)
    let admin_key = Pubkey::from([11; 32]);
    let service_key = Pubkey::from([22; 32]);
    policy.admin_authorities[1] = admin_key;
    policy.service_authorities[2] = service_key;
    let admin_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::AUTHORITY,
        authority_kind: ConfigPolicyV2AuthorityKind::ADMIN,
        authority_index: 1,
        authority: admin_key,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(admin_patch.matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        authority_index: 0,
        ..admin_patch
    }
    .matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        authority_kind: ConfigPolicyV2AuthorityKind::SERVICE,
        ..admin_patch
    }
    .matches_policy(&policy, None));
    let service_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::AUTHORITY,
        authority_kind: ConfigPolicyV2AuthorityKind::SERVICE,
        authority_index: 2,
        authority: service_key,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(service_patch.matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        authority_kind: ConfigPolicyV2AuthorityKind(99),
        ..service_patch
    }
    .matches_policy(&policy, None));

    // 3. VERIFIER_SETTINGS
    policy.v2_verifiers_per_auction = 3;
    policy.v2_verifier_quorum = 2;
    let verifier_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::VERIFIER_SETTINGS,
        v2_verifiers_per_auction: 3,
        v2_verifier_quorum: 2,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(verifier_patch.matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        v2_verifier_quorum: 1,
        ..verifier_patch
    }
    .matches_policy(&policy, None));

    // 4. TIER_CONFIG
    let mut tier_cfg = RequestTierConfigV2::production_default_for_tier(RequestTier::Large);
    tier_cfg.settlement_window_slots = 16;
    tier_cfg.result_window_slots = 24;
    tier_cfg.verification_window_slots = 40;
    tier_cfg.claim_window_slots = 80;
    policy.tier_configs[4] = tier_cfg;
    let tier_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::TIER_CONFIG,
        tier: u64::from(RequestTier::Large),
        tier_config: tier_cfg,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(tier_patch.matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        tier: u64::from(RequestTier::Standard),
        ..tier_patch
    }
    .matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        tier: 99,
        ..tier_patch
    }
    .matches_policy(&policy, None));

    // 5. MAX_AUCTION_CREDITS_PER_UPDATE
    policy.max_auction_credits_per_update = 777;
    let credits_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::MAX_AUCTION_CREDITS_PER_UPDATE,
        max_auction_credits_per_update: 777,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(credits_patch.matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        max_auction_credits_per_update: 778,
        ..credits_patch
    }
    .matches_policy(&policy, None));

    // 6. DISPUTE_SETTINGS
    policy.missed_verification_dispute_window_slots = 10;
    policy.dispute_verification_window_slots = 20;
    policy.paid_verification_dispute_window_slots = 30;
    policy.paid_verification_dispute_bond_lamports = 40;
    let dispute_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::DISPUTE_SETTINGS,
        missed_verification_dispute_window_slots: 10,
        dispute_verification_window_slots: 20,
        paid_verification_dispute_window_slots: 30,
        paid_verification_dispute_bond_lamports: 40,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(dispute_patch.matches_policy(&policy, None));
    assert!(!dispute_patch.matches_policy(&policy, Some(0)));
    assert!(!SetConfigPolicyV2Args {
        paid_verification_dispute_bond_lamports: 41,
        ..dispute_patch
    }
    .matches_policy(&policy, None));

    // 7. PAID_DISPUTE_BOND_RATE
    policy.set_paid_dispute_bond_bps(2_500);
    let mut bond_rate_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::PAID_DISPUTE_BOND_RATE,
        ..SetConfigPolicyV2Args::zeroed()
    };
    bond_rate_patch.set_paid_dispute_bond_bps(2_500);
    assert!(bond_rate_patch.matches_policy(&policy, None));
    assert!(!bond_rate_patch.matches_policy(&policy, Some(0)));
    let mut wrong_bond_rate_patch = bond_rate_patch;
    wrong_bond_rate_patch.set_paid_dispute_bond_bps(2_501);
    assert!(!wrong_bond_rate_patch.matches_policy(&policy, None));

    // 8. SMALL_CREDIT_SETTINGS
    let mint = Pubkey::from([33; 32]);
    policy.set_small_credit_settings(SmallCreditSettings {
        enabled: true,
        mint,
    });
    let small_settings_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::SMALL_CREDIT_SETTINGS,
        authority: mint,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(small_settings_patch.matches_policy(&policy, Some(1)));
    assert!(!small_settings_patch.matches_policy(&policy, Some(0)));
    assert!(!small_settings_patch.matches_policy(&policy, None));

    // 9. SMALL_CREDIT_SLASH_AUTHORITY
    let slash_auth = Pubkey::from([44; 32]);
    policy.set_small_credit_slash_authority(slash_auth);
    let slash_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind::SMALL_CREDIT_SLASH_AUTHORITY,
        authority: slash_auth,
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(slash_patch.matches_policy(&policy, Some(0)));
    assert!(!slash_patch.matches_policy(&policy, None));
    assert!(!SetConfigPolicyV2Args {
        authority: Pubkey::from([45; 32]),
        ..slash_patch
    }
    .matches_policy(&policy, Some(0)));

    // Unknown patch kind
    let unknown_patch = SetConfigPolicyV2Args {
        patch_kind: ConfigPolicyV2PatchKind(255),
        ..SetConfigPolicyV2Args::zeroed()
    };
    assert!(!unknown_patch.matches_policy(&policy, None));
}
