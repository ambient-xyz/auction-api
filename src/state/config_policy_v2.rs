use super::{AccountLayoutVersion, Pubkey, ReplayPolicyV1, RequestTier};
use crate::MAX_VERIFIERS_PER_AUCTION;
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

pub const CONFIG_POLICY_V2_ADMIN_CAPACITY: usize = 8;
pub const CONFIG_POLICY_V2_SERVICE_CAPACITY: usize = 16;
pub const CONFIG_POLICY_V2_TIER_CONFIG_COUNT: usize = 5;
const PRODUCTION_V2_VERIFIER_QUORUM: u8 = 2;
const PRODUCTION_MAX_AUCTION_CREDITS_PER_UPDATE: u64 = 1_000_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(u8)]
pub enum ConfigPolicyV2Flag {
    AllowServiceOpenEscrowArgsBypass = 0,
    AllowServiceCommitOverride = 1,
    AllowServiceResultPostOverride = 2,
    AllowServiceFinalizeOverride = 3,
    AllowServicePageBackedFinalizeBypass = 4,
    AllowServicePageBackedFinalizePayout = 5,
}

impl ConfigPolicyV2Flag {
    pub const fn mask(self) -> ConfigPolicyV2Flags {
        ConfigPolicyV2Flags(1u64 << self as u8)
    }
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
#[repr(transparent)]
pub struct ConfigPolicyV2Flags(u64);

impl ConfigPolicyV2Flags {
    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn from_flag(flag: ConfigPolicyV2Flag) -> Self {
        flag.mask()
    }

    pub const fn bits(self) -> u64 {
        self.0
    }

    pub const fn contains(self, flag: ConfigPolicyV2Flag) -> bool {
        self.0 & flag.mask().0 != 0
    }

    pub const fn contains_all(self, flags: Self) -> bool {
        self.0 & flags.0 == flags.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

pub const CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES: usize = 64;
pub const CONFIG_POLICY_V2_BUNDLE_VERIFIER_PAGE_RESERVED_BYTES: usize = 64;
pub const CONFIG_POLICY_V2_TYPED_RESERVED_LAYOUT_PADDING_BYTES: usize = 7;
pub const CONFIG_POLICY_V2_TYPED_RESERVED_TAIL_BYTES: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
pub struct SmallCreditSettings {
    pub enabled: bool,
    pub mint: Pubkey,
}

impl SmallCreditSettings {
    pub fn validate(&self) -> bool {
        !self.enabled || self.mint != Pubkey::default()
    }
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct RequestTierConfigV2 {
    pub bid_reveal_duration: u64,
    pub active_auction_duration: u64,
    pub bundle_duration: u64,
    pub requests_per_bundle: u64,
    pub max_context_length_tokens: u64,
    pub job_submission_duration_slots: u64,
    pub bid_commitment_amount_multiplier: u64,
    pub auction_credits_multiplier: u64,
    pub settlement_window_slots: u64,
    pub result_window_slots: u64,
    pub verification_window_slots: u64,
    pub claim_window_slots: u64,
}

impl RequestTierConfigV2 {
    pub fn production_default_for_tier(tier: RequestTier) -> Self {
        Self {
            bid_reveal_duration: tier.get_bid_reveal_duration(),
            active_auction_duration: tier.get_active_auction_duration(),
            bundle_duration: tier.get_bundle_duration(),
            requests_per_bundle: tier.get_request_per_bundle(),
            max_context_length_tokens: tier.get_max_context_length_tokens(),
            job_submission_duration_slots: tier.get_job_submission_duration_slots(),
            bid_commitment_amount_multiplier: tier.get_bid_commitment_amount_multiplier(),
            auction_credits_multiplier: tier.get_auction_credits_multiplier(),
            settlement_window_slots: tier.production_default_v2_settlement_window_slots(),
            result_window_slots: tier.production_default_v2_result_window_slots(),
            verification_window_slots: tier.production_default_v2_verification_window_slots(),
            claim_window_slots: tier.production_default_v2_claim_window_slots(),
        }
    }

    pub fn from_request_tier(tier: RequestTier) -> Self {
        Self::production_default_for_tier(tier)
    }

    pub fn validate(&self) -> bool {
        self.bid_reveal_duration != 0
            && self.active_auction_duration != 0
            && self.bundle_duration != 0
            && self.requests_per_bundle != 0
            && self.max_context_length_tokens != 0
            && self.job_submission_duration_slots != 0
            && self.bid_commitment_amount_multiplier != 0
            && self.auction_credits_multiplier != 0
            && self.settlement_window_slots != 0
            && self.result_window_slots != 0
            && self.verification_window_slots != 0
            && self.claim_window_slots != 0
    }

    pub fn settlement_window_slots(&self, _tier: RequestTier) -> u64 {
        self.settlement_window_slots
    }

    pub fn result_window_slots(&self, _tier: RequestTier) -> u64 {
        self.result_window_slots
    }

    pub fn verification_window_slots(&self, _tier: RequestTier) -> u64 {
        self.verification_window_slots
    }

    pub fn claim_window_slots(&self, _tier: RequestTier) -> u64 {
        self.claim_window_slots
    }
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct ConfigPolicyV2 {
    pub bump: u64,
    pub minimum_bundle_auction_pairs: u64,
    pub policy_flags: ConfigPolicyV2Flags,
    pub max_auction_credits_per_update: u64,
    pub admin_authorities: [Pubkey; CONFIG_POLICY_V2_ADMIN_CAPACITY],
    pub service_authorities: [Pubkey; CONFIG_POLICY_V2_SERVICE_CAPACITY],
    pub v2_verifiers_per_auction: u8,
    pub v2_verifier_quorum: u8,
    pub _reserved1: [u8; 6],
    pub tier_configs: [RequestTierConfigV2; CONFIG_POLICY_V2_TIER_CONFIG_COUNT],
    pub missed_verification_dispute_window_slots: u64,
    pub dispute_verification_window_slots: u64,
    pub paid_verification_dispute_window_slots: u64,
    pub paid_verification_dispute_bond_lamports: u64,
    // Padding preserves the deployed policy size and Small credit byte positions.
    pub small_credit_mint: Pubkey,
    pub small_credit_enabled: u8,
    pub _reserved_small_credit_enabled: [u8; 31],
    pub small_credit_slash_authority: Pubkey,
    pub small_credit_slash_sequence: u64,
    pub _reserved_small_credit_slash_sequence: [u8; 24],
    /// Exact-replay terms, in the three former reserved words. All zero (off) in existing policies.
    pub replay: ReplayPolicyV1,
    pub v2_account_layout_version: u8,
    pub _reserved2: [u8; CONFIG_POLICY_V2_TYPED_RESERVED_LAYOUT_PADDING_BYTES],
    pub reserved_tail: [u8; CONFIG_POLICY_V2_TYPED_RESERVED_TAIL_BYTES],
}

impl Default for ConfigPolicyV2 {
    fn default() -> Self {
        Self::production_default()
    }
}

impl ConfigPolicyV2 {
    pub fn paid_dispute_bond_bps(&self) -> u16 {
        u16::from_le_bytes([self._reserved1[0], self._reserved1[1]])
    }

    pub fn set_paid_dispute_bond_bps(&mut self, bps: u16) {
        self._reserved1[..2].copy_from_slice(&bps.to_le_bytes());
    }

    pub const LEN: usize = std::mem::size_of::<ConfigPolicyV2>();

    pub fn production_default() -> Self {
        Self {
            bump: 0,
            minimum_bundle_auction_pairs: 2,
            policy_flags: ConfigPolicyV2Flags::empty(),
            max_auction_credits_per_update: PRODUCTION_MAX_AUCTION_CREDITS_PER_UPDATE,
            admin_authorities: [Pubkey::default(); CONFIG_POLICY_V2_ADMIN_CAPACITY],
            service_authorities: [Pubkey::default(); CONFIG_POLICY_V2_SERVICE_CAPACITY],
            v2_verifiers_per_auction: MAX_VERIFIERS_PER_AUCTION as u8,
            v2_verifier_quorum: PRODUCTION_V2_VERIFIER_QUORUM,
            _reserved1: [0; 6],
            tier_configs: [
                RequestTierConfigV2::production_default_for_tier(RequestTier::Eco),
                RequestTierConfigV2::production_default_for_tier(RequestTier::Small),
                RequestTierConfigV2::production_default_for_tier(RequestTier::Standard),
                RequestTierConfigV2::production_default_for_tier(RequestTier::Pro),
                RequestTierConfigV2::production_default_for_tier(RequestTier::Large),
            ],
            missed_verification_dispute_window_slots: 0,
            dispute_verification_window_slots: 0,
            paid_verification_dispute_window_slots: 0,
            paid_verification_dispute_bond_lamports: 0,
            small_credit_mint: Pubkey::default(),
            small_credit_enabled: 0,
            _reserved_small_credit_enabled: [0; 31],
            small_credit_slash_authority: Pubkey::default(),
            small_credit_slash_sequence: 0,
            _reserved_small_credit_slash_sequence: [0; 24],
            replay: ReplayPolicyV1::default(),
            v2_account_layout_version: AccountLayoutVersion::V4 as u8,
            _reserved2: [0; CONFIG_POLICY_V2_TYPED_RESERVED_LAYOUT_PADDING_BYTES],
            reserved_tail: [0; CONFIG_POLICY_V2_TYPED_RESERVED_TAIL_BYTES],
        }
    }

    pub fn tier_config(&self, tier: RequestTier) -> &RequestTierConfigV2 {
        &self.tier_configs[match tier {
            RequestTier::Eco => 0,
            RequestTier::Small => 1,
            RequestTier::Standard => 2,
            RequestTier::Pro => 3,
            RequestTier::Large => 4,
        }]
    }

    pub fn configured_v2_account_layout_version(&self) -> Result<AccountLayoutVersion, u8> {
        match AccountLayoutVersion::try_from(self.v2_account_layout_version) {
            Ok(
                version @ (AccountLayoutVersion::V1
                | AccountLayoutVersion::V2
                | AccountLayoutVersion::V4),
            ) => Ok(version),
            _ => Err(self.v2_account_layout_version),
        }
    }

    pub fn small_credit_enabled(&self) -> bool {
        self.small_credit_enabled == 1
    }

    pub fn small_credit_mint(&self) -> Pubkey {
        self.small_credit_mint
    }

    pub fn small_credit_slash_authority(&self) -> Pubkey {
        self.small_credit_slash_authority
    }

    pub fn small_credit_slash_sequence(&self) -> u64 {
        self.small_credit_slash_sequence
    }

    pub fn small_credit_slash_sequence_word_is_canonical(&self) -> bool {
        self._reserved_small_credit_slash_sequence
            .iter()
            .all(|byte| *byte == 0)
    }

    pub fn small_credit_settings_word_is_canonical(&self) -> bool {
        self.small_credit_enabled <= 1
            && self
                ._reserved_small_credit_enabled
                .iter()
                .all(|byte| *byte == 0)
    }

    pub fn small_credit_settings(&self) -> SmallCreditSettings {
        SmallCreditSettings {
            enabled: self.small_credit_enabled(),
            mint: self.small_credit_mint(),
        }
    }

    pub fn set_small_credit_settings(&mut self, settings: SmallCreditSettings) {
        self.small_credit_mint = settings.mint;
        self.small_credit_enabled = u8::from(settings.enabled);
        self._reserved_small_credit_enabled.fill(0);
    }

    pub fn set_small_credit_slash_authority(&mut self, authority: Pubkey) {
        self.small_credit_slash_authority = authority;
    }

    pub fn replay_policy(&self) -> &ReplayPolicyV1 {
        &self.replay
    }

    /// Whether escrows of this tier open as exact-replay escrows.
    pub fn is_replay_tier(&self, tier: RequestTier) -> bool {
        self.replay.is_replay_tier(tier)
    }

    pub fn set_small_credit_slash_sequence(&mut self, sequence: u64) {
        self.small_credit_slash_sequence = sequence;
        self._reserved_small_credit_slash_sequence.fill(0);
    }
}
