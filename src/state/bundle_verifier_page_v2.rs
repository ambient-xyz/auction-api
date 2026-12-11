use super::FluxPagePricing;
use super::{
    AccountDiscriminator, AccountHeaderV1, AccountLayoutVersion, ParsedAccountLayout, Pubkey,
    CONFIG_POLICY_V2_BUNDLE_VERIFIER_PAGE_RESERVED_BYTES,
};
use crate::{VerificationVerdictV2, MAX_VERIFIERS_PER_AUCTION};
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use std::ops::{Deref, DerefMut};

/// Protocol-level page entry capacity for `BundleVerifierPageV2`.
pub const MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES: usize = 6;
pub const MAX_BUNDLE_VERIFIER_PAGES: u8 = 3;
pub const MAX_BUNDLE_JOBS: usize =
    MAX_BUNDLE_VERIFIER_PAGES as usize * MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES;
/// Compatibility alias for one release cycle. Prefer `MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES`.
pub const BUNDLE_VERIFIER_PAGE_V2_MAX_ENTRIES: usize = MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES;

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleVerifierPageV2Entry {
    pub job_id: Pubkey,
    pub posted_output_tokens: u64,
    pub accepted_output_tokens: u64,
    pub assigned_verifiers_token_ranges: [u64; MAX_VERIFIERS_PER_AUCTION * 2],
    pub verifier_reward_tokens: [u64; MAX_VERIFIERS_PER_AUCTION],
    pub verdict: VerificationVerdictV2,
    pub verifier_claimed_bitmap: u8,
    pub _reserved: [u8; 6],
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct RawBundleVerifierPageV2Data {
    pub bundle_escrow: Pubkey,
    pub page_index: u16,
    pub entry_count: u16,
    pub _reserved0: [u8; 4],
    pub entries: [BundleVerifierPageV2Entry; MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES],
}

pub type BundleVerifierPageV2 = RawBundleVerifierPageV2Data;

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleVerifierPageV3SmallData {
    pub input_tokens: [u64; MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES],
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleVerifierPageLifecycleV4Data {
    pub input_tokens: [u64; MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES],
    pub funder: Pubkey,
    pub settlement_deadline_slot: u64,
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleJobPricingV4 {
    pub job_id: Pubkey,
    pub max_output_tokens: u64,
    pub price_per_output_token: u64,
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleVerifierPagePricingV4Data {
    pub pricing_entry_count: u8,
    pub _reserved0: [u8; 7],
    pub pricing_entries: [BundleJobPricingV4; MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES],
}

#[derive(Debug)]
pub struct BundleVerifierPageV2Ref<'a> {
    header: &'a AccountHeaderV1,
    layout: ParsedAccountLayout,
    raw: &'a RawBundleVerifierPageV2Data,
    tail: &'a [u8],
}

#[derive(Debug)]
pub struct BundleVerifierPageV2Mut<'a> {
    header: &'a mut AccountHeaderV1,
    layout: ParsedAccountLayout,
    raw: &'a mut RawBundleVerifierPageV2Data,
    tail: &'a mut [u8],
}

impl<'a> BundleVerifierPageV2Ref<'a> {
    pub fn lifecycle(&self) -> Option<&BundleVerifierPageLifecycleV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        bytemuck::try_from_bytes(
            &self.tail[..std::mem::size_of::<BundleVerifierPageLifecycleV4Data>()],
        )
        .ok()
    }

    pub fn pricing(&self) -> Option<&BundleVerifierPagePricingV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let end =
            RawBundleVerifierPageV2Data::LEN_V4_ORIGINAL - RawBundleVerifierPageV2Data::LEN_V1;
        let start = end - std::mem::size_of::<BundleVerifierPagePricingV4Data>();
        bytemuck::try_from_bytes(&self.tail[start..end]).ok()
    }

    pub fn flux_pricing(&self) -> Option<&FluxPagePricing> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let start =
            RawBundleVerifierPageV2Data::LEN_V4_ORIGINAL - RawBundleVerifierPageV2Data::LEN_V1;
        bytemuck::try_from_bytes(&self.tail[start..]).ok()
    }

    pub fn header(&self) -> &AccountHeaderV1 {
        self.header
    }

    pub fn layout(&self) -> ParsedAccountLayout {
        self.layout
    }

    pub fn as_raw(&self) -> &RawBundleVerifierPageV2Data {
        self.raw
    }

    pub fn has_canonical_v2_tail(&self) -> bool {
        self.layout().version == AccountLayoutVersion::V2 && self.tail.iter().all(|byte| *byte == 0)
    }

    pub fn small_v3(&self) -> Option<&BundleVerifierPageV3SmallData> {
        if self.layout().version != AccountLayoutVersion::V3 {
            return None;
        }
        bytemuck::try_from_bytes(self.tail).ok()
    }

    fn canonical_hash_tail(&self) -> Option<&'a [u8]> {
        match self.header.layout()?.version {
            AccountLayoutVersion::V4 => self
                .tail
                .get(..std::mem::size_of::<[u64; MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES]>()),
            AccountLayoutVersion::V1 | AccountLayoutVersion::V2 | AccountLayoutVersion::V3 => {
                Some(self.tail)
            }
            AccountLayoutVersion::LegacyV0 => None,
        }
    }

    /// Canonical byte slices hashed for a proposed verifier-page update before writing it.
    pub fn proposed_hash_parts<'b>(
        &self,
        raw: &'b RawBundleVerifierPageV2Data,
        input_tokens: Option<&'b [u64; MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES]>,
    ) -> Option<[&'b [u8]; 3]>
    where
        'a: 'b,
    {
        let existing_tail = self.canonical_hash_tail()?;
        let tail = match input_tokens {
            Some(tokens) => {
                let version = self.header.layout()?.version;
                let token_bytes = bytemuck::bytes_of(tokens);
                if !matches!(version, AccountLayoutVersion::V3 | AccountLayoutVersion::V4)
                    || existing_tail.len() != token_bytes.len()
                {
                    return None;
                }
                token_bytes
            }
            None => existing_tail,
        };
        Some([
            bytemuck::bytes_of(self.header),
            bytemuck::bytes_of(raw),
            tail,
        ])
    }
}

impl Deref for BundleVerifierPageV2Ref<'_> {
    type Target = RawBundleVerifierPageV2Data;

    fn deref(&self) -> &Self::Target {
        self.raw
    }
}

impl<'a> BundleVerifierPageV2Mut<'a> {
    pub fn lifecycle(&self) -> Option<&BundleVerifierPageLifecycleV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        bytemuck::try_from_bytes(
            &self.tail[..std::mem::size_of::<BundleVerifierPageLifecycleV4Data>()],
        )
        .ok()
    }

    pub fn lifecycle_mut(&mut self) -> Option<&mut BundleVerifierPageLifecycleV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        bytemuck::try_from_bytes_mut(
            &mut self.tail[..std::mem::size_of::<BundleVerifierPageLifecycleV4Data>()],
        )
        .ok()
    }

    pub fn pricing(&self) -> Option<&BundleVerifierPagePricingV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let end =
            RawBundleVerifierPageV2Data::LEN_V4_ORIGINAL - RawBundleVerifierPageV2Data::LEN_V1;
        let start = end - std::mem::size_of::<BundleVerifierPagePricingV4Data>();
        bytemuck::try_from_bytes(&self.tail[start..end]).ok()
    }

    pub fn flux_pricing(&self) -> Option<&FluxPagePricing> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let start =
            RawBundleVerifierPageV2Data::LEN_V4_ORIGINAL - RawBundleVerifierPageV2Data::LEN_V1;
        bytemuck::try_from_bytes(&self.tail[start..]).ok()
    }

    pub fn pricing_mut(&mut self) -> Option<&mut BundleVerifierPagePricingV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let end =
            RawBundleVerifierPageV2Data::LEN_V4_ORIGINAL - RawBundleVerifierPageV2Data::LEN_V1;
        let start = end - std::mem::size_of::<BundleVerifierPagePricingV4Data>();
        bytemuck::try_from_bytes_mut(&mut self.tail[start..end]).ok()
    }

    pub fn flux_pricing_mut(&mut self) -> Option<&mut FluxPagePricing> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let start =
            RawBundleVerifierPageV2Data::LEN_V4_ORIGINAL - RawBundleVerifierPageV2Data::LEN_V1;
        bytemuck::try_from_bytes_mut(&mut self.tail[start..]).ok()
    }

    pub fn header(&self) -> &AccountHeaderV1 {
        self.header
    }

    pub fn layout(&self) -> ParsedAccountLayout {
        self.layout
    }

    pub fn as_raw(&self) -> &RawBundleVerifierPageV2Data {
        self.raw
    }

    pub fn as_raw_mut(&mut self) -> &mut RawBundleVerifierPageV2Data {
        self.raw
    }

    pub fn has_canonical_v2_tail(&self) -> bool {
        self.layout().version == AccountLayoutVersion::V2 && self.tail.iter().all(|byte| *byte == 0)
    }

    pub fn small_v3(&self) -> Option<&BundleVerifierPageV3SmallData> {
        if self.layout().version != AccountLayoutVersion::V3 {
            return None;
        }
        bytemuck::try_from_bytes(&*self.tail).ok()
    }

    pub fn small_v3_mut(&mut self) -> Option<&mut BundleVerifierPageV3SmallData> {
        if self.layout().version != AccountLayoutVersion::V3 {
            return None;
        }
        bytemuck::try_from_bytes_mut(self.tail).ok()
    }
}

impl Deref for BundleVerifierPageV2Mut<'_> {
    type Target = RawBundleVerifierPageV2Data;

    fn deref(&self) -> &Self::Target {
        self.raw
    }
}

impl DerefMut for BundleVerifierPageV2Mut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.raw
    }
}

impl RawBundleVerifierPageV2Data {
    pub const PAYLOAD_LEN: usize = std::mem::size_of::<RawBundleVerifierPageV2Data>();
    pub const LEN: usize = Self::LEN_V1;
    pub const LEN_V1: usize = AccountHeaderV1::LEN + Self::PAYLOAD_LEN;
    pub const LEN_V2: usize = AccountHeaderV1::LEN
        + Self::PAYLOAD_LEN
        + CONFIG_POLICY_V2_BUNDLE_VERIFIER_PAGE_RESERVED_BYTES;
    pub const LEN_V3: usize = Self::LEN_V1 + std::mem::size_of::<BundleVerifierPageV3SmallData>();

    pub const LEN_V4_ORIGINAL: usize = Self::LEN_V1
        + std::mem::size_of::<BundleVerifierPageLifecycleV4Data>()
        + std::mem::size_of::<BundleVerifierPagePricingV4Data>();
    pub const LEN_V4: usize = Self::LEN_V4_ORIGINAL + std::mem::size_of::<FluxPagePricing>();

    pub const fn account_len(version: AccountLayoutVersion) -> usize {
        match version {
            AccountLayoutVersion::V1 => Self::LEN_V1,
            AccountLayoutVersion::V2 => Self::LEN_V2,
            AccountLayoutVersion::V3 => Self::LEN_V3,
            AccountLayoutVersion::V4 => Self::LEN_V4,
            AccountLayoutVersion::LegacyV0 => 0,
        }
    }

    fn supports_len(version: AccountLayoutVersion, len: usize) -> bool {
        (version == AccountLayoutVersion::V4 && len == Self::LEN_V4_ORIGINAL)
            || (len != 0 && len == Self::account_len(version))
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<BundleVerifierPageV2Ref<'_>> {
        if bytes.len() < AccountHeaderV1::LEN + Self::PAYLOAD_LEN {
            return None;
        }

        let (header_bytes, raw_bytes) = bytes.split_at(AccountHeaderV1::LEN);
        let header = bytemuck::try_from_bytes::<AccountHeaderV1>(header_bytes).ok()?;
        let layout = header.layout()?;
        if layout.discriminator != AccountDiscriminator::BundleVerifierPageV2 {
            return None;
        }
        if !Self::supports_len(layout.version, bytes.len()) {
            return None;
        }

        let (raw_bytes, tail) = raw_bytes.split_at(Self::PAYLOAD_LEN);
        let raw = bytemuck::try_from_bytes::<RawBundleVerifierPageV2Data>(raw_bytes).ok()?;
        Some(BundleVerifierPageV2Ref {
            header,
            layout,
            raw,
            tail,
        })
    }

    pub fn from_bytes_mut(bytes: &mut [u8]) -> Option<BundleVerifierPageV2Mut<'_>> {
        let bytes_len = bytes.len();
        if bytes_len < AccountHeaderV1::LEN + Self::PAYLOAD_LEN {
            return None;
        }

        let (header_bytes, raw_bytes) = bytes.split_at_mut(AccountHeaderV1::LEN);
        let header = bytemuck::try_from_bytes_mut::<AccountHeaderV1>(header_bytes).ok()?;
        let layout = header.layout()?;
        if layout.discriminator != AccountDiscriminator::BundleVerifierPageV2 {
            return None;
        }
        if !Self::supports_len(layout.version, bytes_len) {
            return None;
        }

        let (raw_bytes, tail) = raw_bytes.split_at_mut(Self::PAYLOAD_LEN);
        let raw = bytemuck::try_from_bytes_mut::<RawBundleVerifierPageV2Data>(raw_bytes).ok()?;
        Some(BundleVerifierPageV2Mut {
            header,
            layout,
            raw,
            tail,
        })
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        Self::from_bytes(bytes).map(|account| *account.as_raw())
    }

    pub fn write_v1_bytes(&self, bytes: &mut [u8]) -> bool {
        self.write_bytes_with_layout(bytes, AccountLayoutVersion::V1)
    }

    pub fn write_v2_bytes(&self, bytes: &mut [u8]) -> bool {
        self.write_bytes_with_layout(bytes, AccountLayoutVersion::V2)
    }

    pub fn write_v3_bytes(&self, bytes: &mut [u8]) -> bool {
        self.write_bytes_with_layout(bytes, AccountLayoutVersion::V3)
    }

    pub fn write_bytes_with_layout(&self, bytes: &mut [u8], version: AccountLayoutVersion) -> bool {
        if !Self::supports_len(version, bytes.len()) {
            return false;
        }

        let (header_bytes, raw_bytes) = bytes.split_at_mut(AccountHeaderV1::LEN);
        header_bytes.copy_from_slice(bytemuck::bytes_of(&AccountHeaderV1::with_version(
            AccountDiscriminator::BundleVerifierPageV2,
            version,
        )));
        let (raw_bytes, reserved_bytes) = raw_bytes.split_at_mut(Self::PAYLOAD_LEN);
        raw_bytes.copy_from_slice(bytemuck::bytes_of(self));
        reserved_bytes.fill(0);
        true
    }

    pub fn write_entries(
        &mut self,
        bundle_escrow: Pubkey,
        page_index: u16,
        entry_count: u16,
        entries: [BundleVerifierPageV2Entry; MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES],
    ) -> bool {
        if usize::from(entry_count) > MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES {
            return false;
        }

        self.bundle_escrow = bundle_escrow;
        self.page_index = page_index;
        self.entry_count = entry_count;
        self.entries = entries;
        true
    }
}

/// Bytes committed by the verifier-page hash. V4 rent and pricing metadata are not evidence;
/// the signed finalization message already binds the escrow lifecycle.
pub fn bundle_verifier_page_hash_bytes(bytes: &[u8]) -> Option<&[u8]> {
    let page = BundleVerifierPageV2::from_bytes(bytes)?;
    let tail = page.canonical_hash_tail()?;
    bytes.get(..BundleVerifierPageV2::LEN_V1.checked_add(tail.len())?)
}
