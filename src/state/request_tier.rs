use crate::error::AuctionError;
use bytemuck::{checked::try_pod_read_unaligned, CheckedBitPattern, NoUninit};
use num_enum::{IntoPrimitive, TryFromPrimitive};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    TryFromPrimitive,
    IntoPrimitive,
    CheckedBitPattern,
    NoUninit,
    Hash,
)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(u64)]
pub enum RequestTier {
    #[default]
    Eco = 0,
    Small = 3,
    Standard = 1,
    Pro = 2,
    Large = 4,
}

impl RequestTier {
    pub const ALL: [RequestTier; 5] = [
        RequestTier::Eco,
        RequestTier::Small,
        RequestTier::Standard,
        RequestTier::Pro,
        RequestTier::Large,
    ];

    /// Decodes an 8-byte little-endian `RequestTier` discriminant without undefined behavior.
    pub fn try_from_bytes(bytes: &[u8]) -> Result<Self, AuctionError> {
        try_pod_read_unaligned::<Self>(bytes)
            .map_err(|_| AuctionError::InvalidOpenBundleEscrowV2Args)
    }

    pub fn get_verifiers_per_auction(&self) -> u64 {
        match self {
            RequestTier::Eco => 3,
            RequestTier::Standard => 3,
            RequestTier::Pro => 3,
            RequestTier::Large => 3,
            RequestTier::Small => 3,
        }
    }

    pub fn get_bid_reveal_duration(&self) -> u64 {
        match self {
            RequestTier::Eco => 3,
            RequestTier::Standard => 3,
            RequestTier::Pro => 3,
            RequestTier::Large => 3,
            RequestTier::Small => 3,
        }
    }

    pub fn get_active_auction_duration(&self) -> u64 {
        match self {
            RequestTier::Eco => 3,
            RequestTier::Standard => 3,
            RequestTier::Pro => 3,
            RequestTier::Large => 3,
            RequestTier::Small => 3,
        }
    }

    pub fn get_bundle_duration(&self) -> u64 {
        match self {
            RequestTier::Eco => 25,
            RequestTier::Standard => 25,
            RequestTier::Pro => 25,
            RequestTier::Large => 25,
            RequestTier::Small => 25,
        }
    }

    /// The maximum number of requests per bundle
    pub fn get_request_per_bundle(&self) -> u64 {
        match self {
            RequestTier::Eco => 30,
            RequestTier::Small => 12,
            RequestTier::Standard => 5,
            RequestTier::Pro => 2,
            RequestTier::Large => 1,
        }
    }

    /// Maximum allowed context length (in tokens) per tier
    pub fn get_max_context_length_tokens(&self) -> u64 {
        match self {
            RequestTier::Eco => 2_000,
            RequestTier::Small => 16_000,
            RequestTier::Standard => 32_000,
            RequestTier::Pro => 64_000,
            RequestTier::Large => 202_752,
        }
    }

    pub fn get_job_submission_duration_slots(&self) -> u64 {
        match self {
            RequestTier::Eco => 155,
            RequestTier::Standard => 145,
            RequestTier::Small => 145,
            RequestTier::Pro => 135,
            RequestTier::Large => 125,
        }
    }

    pub fn get_bid_commitment_amount_multiplier(&self) -> u64 {
        match self {
            RequestTier::Eco => 1,
            RequestTier::Standard => 2,
            RequestTier::Small => 2,
            RequestTier::Pro => 3,
            RequestTier::Large => 3,
        }
    }

    pub fn get_auction_credits_multiplier(&self) -> u64 {
        match self {
            RequestTier::Eco => 1,
            RequestTier::Standard => 2,
            RequestTier::Small => 2,
            RequestTier::Pro => 3,
            RequestTier::Large => 3,
        }
    }

    pub fn production_default_v2_settlement_window_slots(&self) -> u64 {
        32
    }

    pub fn production_default_v2_result_window_slots(&self) -> u64 {
        32
    }

    pub fn production_default_v2_verification_window_slots(&self) -> u64 {
        32
    }

    pub fn production_default_v2_claim_window_slots(&self) -> u64 {
        32
    }

    pub fn get_v2_settlement_window_slots(&self) -> u64 {
        self.production_default_v2_settlement_window_slots()
    }

    pub fn get_v2_result_window_slots(&self) -> u64 {
        self.production_default_v2_result_window_slots()
    }

    pub fn get_v2_verification_window_slots(&self) -> u64 {
        self.production_default_v2_verification_window_slots()
    }

    pub fn get_v2_claim_window_slots(&self) -> u64 {
        self.production_default_v2_claim_window_slots()
    }

    pub fn context_tier_for_tokens(tokens: u64) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|tier| tokens <= tier.get_max_context_length_tokens())
            .copied()
    }
}
