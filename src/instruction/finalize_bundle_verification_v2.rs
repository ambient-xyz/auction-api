use crate::error::AuctionError;
use crate::{InstructionAccounts, PUBKEY_BYTES};
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

const FINALIZE_BUNDLE_VERIFICATION_V2_DOMAIN_TEXT: &[u8] = b"ambient.bundle.verify.v2";

const fn pad_domain_to_32_bytes(domain: &[u8]) -> [u8; 32] {
    let mut padded = [0u8; 32];
    let mut index = 0;
    while index < domain.len() {
        padded[index] = domain[index];
        index += 1;
    }
    padded
}

pub const FINALIZE_BUNDLE_VERIFICATION_V2_DOMAIN: [u8; 32] =
    pad_domain_to_32_bytes(FINALIZE_BUNDLE_VERIFICATION_V2_DOMAIN_TEXT);

#[derive(Clone, Debug)]
#[repr(C)]
pub struct FinalizeBundleVerificationV2Accounts<'a, T> {
    pub coordinator: &'a T,
    pub bundle_escrow: &'a T,
    pub winner_node: &'a T,
    pub requester_refund_recipient: &'a T,
    pub instructions_sysvar: &'a T,
    pub config_policy: &'a T,
    pub remaining_accounts: &'a [T],
}

impl<'a, T> TryFrom<&'a [T]> for FinalizeBundleVerificationV2Accounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [coordinator, bundle_escrow, winner_node, requester_refund_recipient, instructions_sysvar, config_policy, remaining_accounts @ ..] =
            accounts
        else {
            return Err(AuctionError::NotEnoughAccounts);
        };

        Ok(Self {
            coordinator,
            bundle_escrow,
            winner_node,
            requester_refund_recipient,
            instructions_sysvar,
            config_policy,
            remaining_accounts,
        })
    }
}

impl<'a, T> InstructionAccounts<'a, T> for FinalizeBundleVerificationV2Accounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        std::iter::once(self.coordinator)
            .chain(std::iter::once(self.bundle_escrow))
            .chain(std::iter::once(self.winner_node))
            .chain(std::iter::once(self.requester_refund_recipient))
            .chain(std::iter::once(self.instructions_sysvar))
            .chain(std::iter::once(self.config_policy))
            .chain(self.remaining_accounts.iter())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Zeroable, Pod)]
#[cfg_attr(
    feature = "serde",
    derive(Deserialize, Serialize),
    serde(into = "u8", try_from = "u8")
)]
#[repr(transparent)]
pub struct VerificationVerdictV2(u8);

#[allow(non_upper_case_globals)]
impl VerificationVerdictV2 {
    pub const Unset: Self = Self(0);
    pub const Verified: Self = Self(1);
    pub const Rejected: Self = Self(2);

    pub const fn into_u8(self) -> u8 {
        self.0
    }
}

impl Default for VerificationVerdictV2 {
    fn default() -> Self {
        Self::Unset
    }
}

impl From<VerificationVerdictV2> for u8 {
    fn from(value: VerificationVerdictV2) -> Self {
        value.0
    }
}

impl TryFrom<u8> for VerificationVerdictV2 {
    type Error = u8;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Unset),
            1 => Ok(Self::Verified),
            2 => Ok(Self::Rejected),
            _ => Err(value),
        }
    }
}

#[derive(Clone, Copy, Zeroable, PartialEq, Eq, Debug, Pod)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct FinalizeBundleVerificationV2Args {
    pub verification_hash: [u8; 32],
    pub accepted_output_tokens: u64,
    pub winner_payout_lamports: u64,
    pub verdict: VerificationVerdictV2,
    pub quorum_verifier_bitmap: u8,
    pub _reserved: [u8; 6],
}

impl FinalizeBundleVerificationV2Args {
    pub fn with_flux_remainder(mut self, micro_lamports: u32) -> Self {
        self._reserved = [0; 6];
        self._reserved[0] = 1;
        self._reserved[1..5].copy_from_slice(&micro_lamports.to_le_bytes());
        self
    }

    /// The outer option rejects malformed encodings. The inner option distinguishes
    /// an ordinary payout from a Flux payout with a zero remainder.
    pub fn flux_remainder(&self) -> Option<Option<u32>> {
        match self._reserved {
            [0, 0, 0, 0, 0, 0] => Some(None),
            [1, a, b, c, d, 0] => {
                let micro = u32::from_le_bytes([a, b, c, d]);
                (micro < crate::MICRO_LAMPORTS_PER_LAMPORT).then_some(Some(micro))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Zeroable, PartialEq, Eq, Debug, Pod)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct FinalizeBundleVerificationV2Message {
    pub domain: [u8; 32],
    pub bundle_escrow: [u8; PUBKEY_BYTES],
    pub bundle_version: u32,
    pub _reserved0: [u8; 4],
    pub bundle_hash: [u8; 32],
    pub auction_hash: [u8; 32],
    pub result_hash: [u8; 32],
    pub verification_hash: [u8; 32],
    pub verdict: VerificationVerdictV2,
    pub _reserved1: [u8; 7],
    pub accepted_output_tokens: u64,
    pub winner_payout_lamports: u64,
    /// Read from the current escrow; do not recompute from live policy.
    /// Binds signatures to this lifecycle without changing the escrow layout.
    pub settlement_deadline_slot: u64,
}

impl FinalizeBundleVerificationV2Message {
    /// Binds the Flux payout mode and its fraction without changing the size
    /// of the message or the bytes signed for ordinary auctions.
    pub fn with_flux_remainder(mut self, micro_lamports: u32) -> Self {
        self._reserved1 = [0; 7];
        self._reserved1[0] = 1;
        self._reserved1[1..5].copy_from_slice(&micro_lamports.to_le_bytes());
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        bundle_escrow: [u8; PUBKEY_BYTES],
        bundle_version: u32,
        bundle_hash: [u8; 32],
        auction_hash: [u8; 32],
        result_hash: [u8; 32],
        verification_hash: [u8; 32],
        verdict: VerificationVerdictV2,
        accepted_output_tokens: u64,
        winner_payout_lamports: u64,
        settlement_deadline_slot: u64,
    ) -> Self {
        Self {
            domain: FINALIZE_BUNDLE_VERIFICATION_V2_DOMAIN,
            bundle_escrow,
            bundle_version,
            _reserved0: [0; 4],
            bundle_hash,
            auction_hash,
            result_hash,
            verification_hash,
            verdict,
            _reserved1: [0; 7],
            accepted_output_tokens,
            winner_payout_lamports,
            settlement_deadline_slot,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        bytemuck::bytes_of(self).to_vec()
    }
}
