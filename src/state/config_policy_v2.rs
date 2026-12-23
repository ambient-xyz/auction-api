use super::{AccountLayoutVersion, Pubkey, RequestTier};
use crate::error::AuctionError;
use crate::MAX_VERIFIERS_PER_AUCTION;
#[cfg(feature = "serde")]
use borsh::{BorshDeserialize, BorshSerialize};
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use std::ops::{BitAnd, BitOr, BitOrAssign};

pub const CONFIG_POLICY_V2_ADMIN_CAPACITY: usize = 8;
pub const CONFIG_POLICY_V2_SERVICE_CAPACITY: usize = 16;
pub const CONFIG_POLICY_V2_TIER_CONFIG_COUNT: usize = 5;
const PRODUCTION_V2_VERIFIER_QUORUM: u8 = 2;
const PRODUCTION_MAX_AUCTION_CREDITS_PER_UPDATE: u64 = 1_000_000_000;
const MAX_PAID_DISPUTE_BOND_BPS: u16 = 10_000;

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

bitflags::bitflags! {
    #[derive(Pod, Zeroable, Clone, Copy, Debug, Default, PartialEq, Eq)]
    #[repr(transparent)]
    struct RawConfigPolicyV2Flags: u64 {
        const ALLOW_SERVICE_OPEN_ESCROW_ARGS_BYPASS = 1 << 0;
        const ALLOW_SERVICE_COMMIT_OVERRIDE = 1 << 1;
        const ALLOW_SERVICE_RESULT_POST_OVERRIDE = 1 << 2;
        const ALLOW_SERVICE_FINALIZE_OVERRIDE = 1 << 3;
        const ALLOW_SERVICE_PAGE_BACKED_FINALIZE_BYPASS = 1 << 4;
        const ALLOW_SERVICE_PAGE_BACKED_FINALIZE_PAYOUT = 1 << 5;
    }
}

impl ConfigPolicyV2Flag {
    pub const fn mask(self) -> ConfigPolicyV2Flags {
        match self {
            Self::AllowServiceOpenEscrowArgsBypass => {
                ConfigPolicyV2Flags::ALLOW_SERVICE_OPEN_ESCROW_ARGS_BYPASS
            }
            Self::AllowServiceCommitOverride => ConfigPolicyV2Flags::ALLOW_SERVICE_COMMIT_OVERRIDE,
            Self::AllowServiceResultPostOverride => {
                ConfigPolicyV2Flags::ALLOW_SERVICE_RESULT_POST_OVERRIDE
            }
            Self::AllowServiceFinalizeOverride => {
                ConfigPolicyV2Flags::ALLOW_SERVICE_FINALIZE_OVERRIDE
            }
            Self::AllowServicePageBackedFinalizeBypass => {
                ConfigPolicyV2Flags::ALLOW_SERVICE_PAGE_BACKED_FINALIZE_BYPASS
            }
            Self::AllowServicePageBackedFinalizePayout => {
                ConfigPolicyV2Flags::ALLOW_SERVICE_PAGE_BACKED_FINALIZE_PAYOUT
            }
        }
    }
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[repr(transparent)]
pub struct ConfigPolicyV2Flags(RawConfigPolicyV2Flags);

#[cfg(feature = "serde")]
impl Serialize for ConfigPolicyV2Flags {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        Serialize::serialize(&self.bits(), serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de> Deserialize<'de> for ConfigPolicyV2Flags {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        <u64 as Deserialize>::deserialize(deserializer).map(Self::from_bits_retain)
    }
}

#[cfg(feature = "serde")]
impl BorshSerialize for ConfigPolicyV2Flags {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        BorshSerialize::serialize(&self.bits(), writer)
    }
}

#[cfg(feature = "serde")]
impl BorshDeserialize for ConfigPolicyV2Flags {
    fn deserialize_reader<R: std::io::Read>(reader: &mut R) -> std::io::Result<Self> {
        u64::deserialize_reader(reader).map(Self::from_bits_retain)
    }
}

impl ConfigPolicyV2Flags {
    pub const ALLOW_SERVICE_OPEN_ESCROW_ARGS_BYPASS: Self =
        Self(RawConfigPolicyV2Flags::ALLOW_SERVICE_OPEN_ESCROW_ARGS_BYPASS);
    pub const ALLOW_SERVICE_COMMIT_OVERRIDE: Self =
        Self(RawConfigPolicyV2Flags::ALLOW_SERVICE_COMMIT_OVERRIDE);
    pub const ALLOW_SERVICE_RESULT_POST_OVERRIDE: Self =
        Self(RawConfigPolicyV2Flags::ALLOW_SERVICE_RESULT_POST_OVERRIDE);
    pub const ALLOW_SERVICE_FINALIZE_OVERRIDE: Self =
        Self(RawConfigPolicyV2Flags::ALLOW_SERVICE_FINALIZE_OVERRIDE);
    pub const ALLOW_SERVICE_PAGE_BACKED_FINALIZE_BYPASS: Self =
        Self(RawConfigPolicyV2Flags::ALLOW_SERVICE_PAGE_BACKED_FINALIZE_BYPASS);
    pub const ALLOW_SERVICE_PAGE_BACKED_FINALIZE_PAYOUT: Self =
        Self(RawConfigPolicyV2Flags::ALLOW_SERVICE_PAGE_BACKED_FINALIZE_PAYOUT);

    pub const fn empty() -> Self {
        Self(RawConfigPolicyV2Flags::empty())
    }

    pub const fn all() -> Self {
        Self(RawConfigPolicyV2Flags::all())
    }

    pub const fn from_flag(flag: ConfigPolicyV2Flag) -> Self {
        flag.mask()
    }

    pub const fn from_bits(bits: u64) -> Option<Self> {
        match RawConfigPolicyV2Flags::from_bits(bits) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    pub const fn from_bits_truncate(bits: u64) -> Self {
        Self(RawConfigPolicyV2Flags::from_bits_truncate(bits))
    }

    pub const fn from_bits_retain(bits: u64) -> Self {
        Self(RawConfigPolicyV2Flags::from_bits_retain(bits))
    }

    pub const fn bits(self) -> u64 {
        self.0.bits()
    }

    pub const fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0.intersects(other.0)
    }

    pub const fn contains(self, flag: ConfigPolicyV2Flag) -> bool {
        self.0.contains(flag.mask().0)
    }

    pub const fn contains_all(self, flags: Self) -> bool {
        self.0.contains(flags.0)
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0.union(other.0))
    }

    pub fn insert(&mut self, other: Self) {
        self.0.insert(other.0);
    }

    pub fn remove(&mut self, other: Self) {
        self.0.remove(other.0);
    }
}

impl BitOr for ConfigPolicyV2Flags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        self.union(rhs)
    }
}

impl BitAnd for ConfigPolicyV2Flags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0.intersection(rhs.0))
    }
}

impl BitOrAssign for ConfigPolicyV2Flags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.insert(rhs);
    }
}

pub const CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES: usize = 64;
pub const CONFIG_POLICY_V2_BUNDLE_VERIFIER_PAGE_RESERVED_BYTES: usize = 64;
pub const CONFIG_POLICY_V2_TYPED_RESERVED_WORDS: usize = 3;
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
    pub reserved_words: [[u8; 32]; CONFIG_POLICY_V2_TYPED_RESERVED_WORDS],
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
        let [b0, b1, ..] = self._reserved1;
        u16::from_le_bytes([b0, b1])
    }

    pub fn set_paid_dispute_bond_bps(&mut self, bps: u16) {
        let [b0, b1] = bps.to_le_bytes();
        let [dst0, dst1, ..] = &mut self._reserved1;
        *dst0 = b0;
        *dst1 = b1;
    }

    pub const LEN: usize = std::mem::size_of::<ConfigPolicyV2>();

    pub fn production_default() -> Self {
        const MAX_VERIFIERS_PER_AUCTION_U8: u8 = 3;
        const _: () = assert!(MAX_VERIFIERS_PER_AUCTION == 3);

        Self {
            bump: 0,
            minimum_bundle_auction_pairs: 2,
            policy_flags: ConfigPolicyV2Flags::empty(),
            max_auction_credits_per_update: PRODUCTION_MAX_AUCTION_CREDITS_PER_UPDATE,
            admin_authorities: [Pubkey::default(); CONFIG_POLICY_V2_ADMIN_CAPACITY],
            service_authorities: [Pubkey::default(); CONFIG_POLICY_V2_SERVICE_CAPACITY],
            v2_verifiers_per_auction: MAX_VERIFIERS_PER_AUCTION_U8,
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
            reserved_words: [[0; 32]; CONFIG_POLICY_V2_TYPED_RESERVED_WORDS],
            v2_account_layout_version: AccountLayoutVersion::V4.to_u8(),
            _reserved2: [0; CONFIG_POLICY_V2_TYPED_RESERVED_LAYOUT_PADDING_BYTES],
            reserved_tail: [0; CONFIG_POLICY_V2_TYPED_RESERVED_TAIL_BYTES],
        }
    }

    pub fn tier_config(&self, tier: RequestTier) -> &RequestTierConfigV2 {
        let [eco, small, standard, pro, large] = &self.tier_configs;
        match tier {
            RequestTier::Eco => eco,
            RequestTier::Small => small,
            RequestTier::Standard => standard,
            RequestTier::Pro => pro,
            RequestTier::Large => large,
        }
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

    pub fn set_small_credit_slash_sequence(&mut self, sequence: u64) {
        self.small_credit_slash_sequence = sequence;
        self._reserved_small_credit_slash_sequence.fill(0);
    }

    /// Checks the policy for the required account layout and available slot history.
    pub fn validate(
        &self,
        required_layout: AccountLayoutVersion,
        max_slot_history_entries: u64,
    ) -> Result<(), AuctionError> {
        // Service signers must never control the policy that grants their privileges.
        if self
            .admin_authorities
            .iter()
            .any(|admin| *admin != Pubkey::default() && self.service_authorities.contains(admin))
        {
            return Err(AuctionError::InvalidConfigPolicyV2Args);
        }

        if self.configured_v2_account_layout_version() != Ok(required_layout) {
            return Err(AuctionError::InvalidAccountLayoutVersion);
        }

        let verifier_count = usize::from(self.v2_verifiers_per_auction);
        if !(1..=MAX_VERIFIERS_PER_AUCTION).contains(&verifier_count) {
            return Err(AuctionError::InvalidVerifierCount);
        }

        let verifier_quorum = usize::from(self.v2_verifier_quorum);
        if !(1..=verifier_count).contains(&verifier_quorum) || verifier_quorum > 2 {
            return Err(AuctionError::InvalidVerifierQuorum);
        }

        if ConfigPolicyV2Flags::from_bits(self.policy_flags.bits()).is_none() {
            return Err(AuctionError::InvalidConfigPolicyV2Args);
        }

        if !self.small_credit_settings_word_is_canonical()
            || !self.small_credit_settings().validate()
            || !self.small_credit_slash_sequence_word_is_canonical()
        {
            return Err(AuctionError::InvalidTierConfig);
        }
        if self.max_auction_credits_per_update == 0 {
            return Err(AuctionError::InvalidTierConfig);
        }

        if self
            .tier_configs
            .iter()
            .any(|tier_config| !tier_config.validate())
        {
            return Err(AuctionError::InvalidTierConfig);
        }
        if self.tier_configs.iter().any(|tier_config| {
            tier_config
                .settlement_window_slots
                .checked_add(tier_config.result_window_slots)
                .is_none_or(|window| window > max_slot_history_entries)
        }) {
            return Err(AuctionError::InvalidTierConfig);
        }

        let dispute_window = self.dispute_verification_window_slots;
        let missed_window = self.missed_verification_dispute_window_slots;
        let paid_window = self.paid_verification_dispute_window_slots;
        let paid_bond = self.paid_verification_dispute_bond_lamports;
        if missed_window > u64::from(u32::MAX)
            || dispute_window > u64::from(u32::MAX)
            || paid_window > u64::from(u32::MAX)
            || dispute_window > max_slot_history_entries
        {
            return Err(AuctionError::InvalidTierConfig);
        }
        if (missed_window != 0 || paid_window != 0) && dispute_window == 0 {
            return Err(AuctionError::InvalidTierConfig);
        }
        if paid_window != 0 && paid_bond == 0 {
            return Err(AuctionError::InvalidTierConfig);
        }
        if self.paid_dispute_bond_bps() > MAX_PAID_DISPUTE_BOND_BPS {
            return Err(AuctionError::InvalidTierConfig);
        }
        let [_, _, r2, r3, r4, r5] = self._reserved1;
        if [r2, r3, r4, r5] != [0; 4] {
            return Err(AuctionError::InvalidTierConfig);
        }
        let dispute_timeline = dispute_window
            .checked_add(missed_window.max(paid_window))
            .ok_or(AuctionError::InvalidTierConfig)?;
        if self
            .tier_configs
            .iter()
            .any(|tier_config| dispute_timeline > tier_config.claim_window_slots)
        {
            return Err(AuctionError::InvalidTierConfig);
        }

        Ok(())
    }
}
