use super::{
    AccountDiscriminator, AccountHeaderV1, AccountLayoutVersion, ParsedAccountLayout, Pubkey,
};
use crate::{VerificationVerdictV2, MAX_BUNDLE_VERIFIER_PAGES, MAX_VERIFIERS_PER_AUCTION};
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use solana_zero_copy::unaligned::U32;
use std::ops::{Deref, DerefMut};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Zeroable, Pod)]
#[cfg_attr(
    feature = "serde",
    derive(Deserialize, Serialize),
    serde(into = "u8", try_from = "u8")
)]
#[repr(transparent)]
pub struct BundleVerificationDisputeV2Kind(u8);

#[allow(non_upper_case_globals)]
impl BundleVerificationDisputeV2Kind {
    pub const Unset: Self = Self(0);
    pub const MissedVerification: Self = Self(1);
    pub const PaidVerdictDispute: Self = Self(2);

    pub const fn into_u8(self) -> u8 {
        self.0
    }
}

impl Default for BundleVerificationDisputeV2Kind {
    fn default() -> Self {
        Self::Unset
    }
}

impl From<BundleVerificationDisputeV2Kind> for u8 {
    fn from(value: BundleVerificationDisputeV2Kind) -> Self {
        value.0
    }
}

impl TryFrom<u8> for BundleVerificationDisputeV2Kind {
    type Error = u8;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Unset),
            1 => Ok(Self::MissedVerification),
            2 => Ok(Self::PaidVerdictDispute),
            _ => Err(value),
        }
    }
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct RawBundleVerificationDisputeV2Data {
    pub bundle_escrow: Pubkey,
    pub kind: BundleVerificationDisputeV2Kind,
    pub original_verdict: VerificationVerdictV2,
    pub bump: u8,
    /// Verifier policy snapshot. Legacy accounts decode both snapshot fields as zero and are invalid.
    pub replacement_verifier_count: u8,
    pub replacement_verifier_quorum: u8,
    pub _reserved0: [u8; 3],
    pub replacement_verifiers: [Pubkey; MAX_VERIFIERS_PER_AUCTION],
    pub replacement_deadline_slot: u64,
    pub bond_lamports: u64,
    pub bond_refund_recipient: Pubkey,
}

pub type BundleVerificationDisputeV2 = RawBundleVerificationDisputeV2Data;

const MAX_PAGES: usize = 3;
const _: () = assert!(MAX_BUNDLE_VERIFIER_PAGES == 3);

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleDisputeEvidenceV4Data {
    pub verification_hash: [u8; 32],
    pub page_hashes: [[u8; 32]; MAX_PAGES],
    pub authorized: u8,
    pub bond_disposition: u8,
    pub dispute_round: U32,
    pub _reserved: [u8; 2],
}

pub const BOND_PENDING: u8 = 0;
pub const BOND_REFUNDABLE: u8 = 1;
pub const BOND_FORFEITED: u8 = 2;
pub const BOND_BURNED: u8 = 3;

impl BundleDisputeEvidenceV4Data {
    /// A resolved decision determines which payments the dispute still owes.
    pub fn bond_disposition(&self) -> u8 {
        self.bond_disposition
    }

    pub fn set_bond_disposition(&mut self, disposition: u8) {
        self.bond_disposition = disposition;
    }

    pub fn dispute_round(&self) -> u32 {
        u32::from(self.dispute_round)
    }

    pub fn set_dispute_round(&mut self, round: u32) {
        self.dispute_round = round.into();
    }
}

#[derive(Debug)]
pub struct BundleVerificationDisputeV2Ref<'a> {
    header: &'a AccountHeaderV1,
    layout: ParsedAccountLayout,
    raw: &'a RawBundleVerificationDisputeV2Data,
    evidence: Option<&'a BundleDisputeEvidenceV4Data>,
}

#[derive(Debug)]
pub struct BundleVerificationDisputeV2Mut<'a> {
    header: &'a mut AccountHeaderV1,
    layout: ParsedAccountLayout,
    raw: &'a mut RawBundleVerificationDisputeV2Data,
    evidence: Option<&'a mut BundleDisputeEvidenceV4Data>,
}

impl<'a> BundleVerificationDisputeV2Ref<'a> {
    pub fn evidence(&self) -> Option<&BundleDisputeEvidenceV4Data> {
        self.evidence
    }

    pub fn header(&self) -> &AccountHeaderV1 {
        self.header
    }

    pub fn layout(&self) -> ParsedAccountLayout {
        self.layout
    }

    pub fn as_raw(&self) -> &RawBundleVerificationDisputeV2Data {
        self.raw
    }
}

impl Deref for BundleVerificationDisputeV2Ref<'_> {
    type Target = RawBundleVerificationDisputeV2Data;

    fn deref(&self) -> &Self::Target {
        self.raw
    }
}

impl<'a> BundleVerificationDisputeV2Mut<'a> {
    pub fn evidence(&self) -> Option<&BundleDisputeEvidenceV4Data> {
        self.evidence.as_deref()
    }
    pub fn evidence_mut(&mut self) -> Option<&mut BundleDisputeEvidenceV4Data> {
        self.evidence.as_deref_mut()
    }

    pub fn header(&self) -> &AccountHeaderV1 {
        self.header
    }

    pub fn layout(&self) -> ParsedAccountLayout {
        self.layout
    }

    pub fn as_raw(&self) -> &RawBundleVerificationDisputeV2Data {
        self.raw
    }

    pub fn as_raw_mut(&mut self) -> &mut RawBundleVerificationDisputeV2Data {
        self.raw
    }
}

impl Deref for BundleVerificationDisputeV2Mut<'_> {
    type Target = RawBundleVerificationDisputeV2Data;

    fn deref(&self) -> &Self::Target {
        self.raw
    }
}

impl DerefMut for BundleVerificationDisputeV2Mut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.raw
    }
}

impl RawBundleVerificationDisputeV2Data {
    pub const PAYLOAD_LEN: usize = std::mem::size_of::<RawBundleVerificationDisputeV2Data>();
    pub const LEN: usize = AccountHeaderV1::LEN + Self::PAYLOAD_LEN;
    pub const LEN_V4: usize = Self::LEN + std::mem::size_of::<BundleDisputeEvidenceV4Data>();

    pub const fn account_len(version: AccountLayoutVersion) -> usize {
        match version {
            AccountLayoutVersion::V1 => Self::LEN,
            AccountLayoutVersion::V4 => Self::LEN_V4,
            AccountLayoutVersion::LegacyV0
            | AccountLayoutVersion::V2
            | AccountLayoutVersion::V3 => 0,
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<BundleVerificationDisputeV2Ref<'_>> {
        let (header_bytes, raw_bytes) = bytes.split_at_checked(AccountHeaderV1::LEN)?;
        let header = bytemuck::try_from_bytes::<AccountHeaderV1>(header_bytes).ok()?;
        let layout = header.layout()?;
        if layout.discriminator != AccountDiscriminator::BundleVerificationDisputeV2
            || bytes.len() != Self::account_len(layout.version)
        {
            return None;
        }

        let (raw_bytes, extension) = raw_bytes.split_at_checked(Self::PAYLOAD_LEN)?;
        let raw = bytemuck::try_from_bytes::<RawBundleVerificationDisputeV2Data>(raw_bytes).ok()?;
        let evidence = if layout.version == AccountLayoutVersion::V4 {
            Some(bytemuck::try_from_bytes::<BundleDisputeEvidenceV4Data>(extension).ok()?)
        } else {
            None
        };
        Some(BundleVerificationDisputeV2Ref {
            header,
            layout,
            raw,
            evidence,
        })
    }

    pub fn from_bytes_mut(bytes: &mut [u8]) -> Option<BundleVerificationDisputeV2Mut<'_>> {
        let bytes_len = bytes.len();
        let (header_bytes, raw_bytes) = bytes.split_at_mut_checked(AccountHeaderV1::LEN)?;
        let header = bytemuck::try_from_bytes_mut::<AccountHeaderV1>(header_bytes).ok()?;
        let layout = header.layout()?;
        if layout.discriminator != AccountDiscriminator::BundleVerificationDisputeV2
            || bytes_len != Self::account_len(layout.version)
        {
            return None;
        }

        let (raw_bytes, extension) = raw_bytes.split_at_mut_checked(Self::PAYLOAD_LEN)?;
        let raw =
            bytemuck::try_from_bytes_mut::<RawBundleVerificationDisputeV2Data>(raw_bytes).ok()?;
        let evidence = if layout.version == AccountLayoutVersion::V4 {
            Some(bytemuck::try_from_bytes_mut::<BundleDisputeEvidenceV4Data>(extension).ok()?)
        } else {
            None
        };
        Some(BundleVerificationDisputeV2Mut {
            header,
            layout,
            raw,
            evidence,
        })
    }

    pub fn write_bytes(&self, bytes: &mut [u8]) -> bool {
        self.write_bytes_with_layout(bytes, AccountLayoutVersion::V1)
    }

    pub fn write_bytes_with_layout(&self, bytes: &mut [u8], version: AccountLayoutVersion) -> bool {
        if Self::account_len(version) == 0 || bytes.len() != Self::account_len(version) {
            return false;
        }

        let Some((header_bytes, raw_bytes)) = bytes.split_at_mut_checked(AccountHeaderV1::LEN)
        else {
            return false;
        };
        let Some((raw_bytes, extension)) = raw_bytes.split_at_mut_checked(Self::PAYLOAD_LEN) else {
            return false;
        };
        header_bytes.copy_from_slice(bytemuck::bytes_of(&AccountHeaderV1::with_version(
            AccountDiscriminator::BundleVerificationDisputeV2,
            version,
        )));
        raw_bytes.copy_from_slice(bytemuck::bytes_of(self));
        extension.fill(0);
        true
    }
}

impl Default for RawBundleVerificationDisputeV2Data {
    fn default() -> Self {
        Self {
            bundle_escrow: Pubkey::default(),
            kind: BundleVerificationDisputeV2Kind::Unset,
            original_verdict: VerificationVerdictV2::Unset,
            bump: 0,
            replacement_verifier_count: 0,
            replacement_verifier_quorum: 0,
            _reserved0: [0; 3],
            replacement_verifiers: [Pubkey::default(); MAX_VERIFIERS_PER_AUCTION],
            replacement_deadline_slot: 0,
            bond_lamports: 0,
            bond_refund_recipient: Pubkey::default(),
        }
    }
}
