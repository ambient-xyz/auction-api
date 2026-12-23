//! Exact-replay policy terms, stored in the three reserved words at byte 1448 of the configuration account.

use super::{ConfigPolicyV2, RequestTier};
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// The policy is off at version 0 (every byte zero) and on at version 1.
pub const REPLAY_POLICY_V1_VERSION: u8 = 1;
/// Penalty slots in [`ReplayPolicyV1::suspension_hours`]. Kinds past [`ReplayFaultKind::COUNT`] are reserved.
pub const REPLAY_FAULT_KIND_CAPACITY: usize = 15;
/// Upper bound on the off-chain arbitration round size.
pub const MAX_REPLAY_ARBITERS: u8 = 7;

/// A fault the exact-replay coordinator can record against a miner or a verifier. The index selects the penalty terms
/// in [`ReplayPolicyV1`]. The names match the coordinator's fault kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ReplayFaultKind {
    Mismatch = 0,
    IoMismatch = 1,
    InvalidOpening = 2,
    ClassMismatch = 3,
    UnsupportedPreemption = 4,
    MissingOpening = 5,
    DigestDisagrees = 6,
    CanaryPassed = 7,
    FalseFlag = 8,
    OutcomeDisagrees = 9,
    BadReveal = 10,
}

impl ReplayFaultKind {
    pub const COUNT: usize = 11;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Mismatch,
        Self::IoMismatch,
        Self::InvalidOpening,
        Self::ClassMismatch,
        Self::UnsupportedPreemption,
        Self::MissingOpening,
        Self::DigestDisagrees,
        Self::CanaryPassed,
        Self::FalseFlag,
        Self::OutcomeDisagrees,
        Self::BadReveal,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mismatch => "mismatch",
            Self::IoMismatch => "io_mismatch",
            Self::InvalidOpening => "invalid_opening",
            Self::ClassMismatch => "class_mismatch",
            Self::UnsupportedPreemption => "unsupported_preemption",
            Self::MissingOpening => "missing_opening",
            Self::DigestDisagrees => "digest_disagrees",
            Self::CanaryPassed => "canary_passed",
            Self::FalseFlag => "false_flag",
            Self::OutcomeDisagrees => "outcome_disagrees",
            Self::BadReveal => "bad_reveal",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }

    pub const fn bit(self) -> u16 {
        match self {
            Self::Mismatch => 1 << 0,
            Self::IoMismatch => 1 << 1,
            Self::InvalidOpening => 1 << 2,
            Self::ClassMismatch => 1 << 3,
            Self::UnsupportedPreemption => 1 << 4,
            Self::MissingOpening => 1 << 5,
            Self::DigestDisagrees => 1 << 6,
            Self::CanaryPassed => 1 << 7,
            Self::FalseFlag => 1 << 8,
            Self::OutcomeDisagrees => 1 << 9,
            Self::BadReveal => 1 << 10,
        }
    }
}

/// Exact-replay terms. In these 96 bytes, word 0 is the class, word 1 the lane and hold, word 2 the penalties.
#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct ReplayPolicyV1 {
    /// SHA-256 of the replay class name (model, engine, GPU and TP size) whose members verify replay-lane escrows.
    pub class_id: [u8; 32],
    /// 0: exact replay is off and every byte is zero. 1: on.
    pub version: u8,
    /// Bit `1 << tier` for each [`RequestTier`] that is an exact-replay lane. Small is never one.
    pub tier_mask: u8,
    /// Fresh verifiers in an off-chain arbitration round.
    pub arbiters: u8,
    pub _reserved0: [u8; 5],
    /// The vesting window: a replay-lane escrow finalizes provisionally and pays out only once it has passed. It is
    /// also the window in which its verdict can be disputed.
    pub hold_slots: u64,
    pub _reserved1: [u8; 16],
    /// Bit `1 << kind` for each [`ReplayFaultKind`] whose fault forfeits the party's unvested winnings.
    pub forfeit_mask: u16,
    /// Suspension per [`ReplayFaultKind`], in hours.
    pub suspension_hours: [u16; REPLAY_FAULT_KIND_CAPACITY],
}

impl ReplayPolicyV1 {
    pub const LEN: usize = std::mem::size_of::<Self>();

    pub fn enabled(&self) -> bool {
        self.version == REPLAY_POLICY_V1_VERSION
    }

    /// Whether escrows of this tier are exact-replay escrows under this policy.
    pub fn is_replay_tier(&self, tier: RequestTier) -> bool {
        self.enabled() && self.tier_mask & tier_bit(tier) != 0
    }

    pub fn forfeits(&self, kind: ReplayFaultKind) -> bool {
        self.forfeit_mask & kind.bit() != 0
    }

    pub fn suspension_hours(&self, kind: ReplayFaultKind) -> u16 {
        let [mismatch, io_mismatch, invalid_opening, class_mismatch, unsupported_preemption, missing_opening, digest_disagrees, canary_passed, false_flag, outcome_disagrees, bad_reveal, ..] =
            self.suspension_hours;
        match kind {
            ReplayFaultKind::Mismatch => mismatch,
            ReplayFaultKind::IoMismatch => io_mismatch,
            ReplayFaultKind::InvalidOpening => invalid_opening,
            ReplayFaultKind::ClassMismatch => class_mismatch,
            ReplayFaultKind::UnsupportedPreemption => unsupported_preemption,
            ReplayFaultKind::MissingOpening => missing_opening,
            ReplayFaultKind::DigestDisagrees => digest_disagrees,
            ReplayFaultKind::CanaryPassed => canary_passed,
            ReplayFaultKind::FalseFlag => false_flag,
            ReplayFaultKind::OutcomeDisagrees => outcome_disagrees,
            ReplayFaultKind::BadReveal => bad_reveal,
        }
    }

    /// Structural rules. Rules that relate the hold to other policy terms are checked with the whole policy, by the
    /// program.
    pub fn validate(&self) -> bool {
        const KNOWN_KINDS_MASK: u32 = (1u32 << ReplayFaultKind::COUNT) - 1;

        if self.version == 0 {
            return *self == Self::default();
        }
        let allowed_tiers = RequestTier::ALL
            .into_iter()
            .filter(|tier| *tier != RequestTier::Small)
            .fold(0u8, |mask, tier| mask | tier_bit(tier));
        self.version == REPLAY_POLICY_V1_VERSION
            && self.class_id != [0; 32]
            && self.tier_mask != 0
            && self.tier_mask & !allowed_tiers == 0
            && (1..=MAX_REPLAY_ARBITERS).contains(&self.arbiters)
            && self._reserved0 == [0; 5]
            && self.hold_slots != 0
            && self.hold_slots <= u64::from(u32::MAX)
            && self._reserved1 == [0; 16]
            && u32::from(self.forfeit_mask) & !KNOWN_KINDS_MASK == 0
            && self
                .suspension_hours
                .get(ReplayFaultKind::COUNT..)
                .is_some_and(|rest| rest.iter().all(|hours| *hours == 0))
    }
}

/// The tier's bit in [`ReplayPolicyV1::tier_mask`].
pub const fn tier_bit(tier: RequestTier) -> u8 {
    match tier {
        RequestTier::Eco => 1 << 0,
        RequestTier::Standard => 1 << 1,
        RequestTier::Pro => 1 << 2,
        RequestTier::Small => 1 << 3,
        RequestTier::Large => 1 << 4,
    }
}

impl ConfigPolicyV2 {
    /// Interpret the three reserved words only when using a replay-enabled program.
    pub fn replay_policy(&self) -> ReplayPolicyV1 {
        bytemuck::cast(self.reserved_words)
    }

    /// Store the replay terms without changing the size of the policy account.
    pub fn set_replay_policy(&mut self, policy: ReplayPolicyV1) {
        self.reserved_words = bytemuck::cast(policy);
    }
}
