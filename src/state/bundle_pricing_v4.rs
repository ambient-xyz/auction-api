use super::{BundleJobPricingV4, MAX_BUNDLE_JOBS};
use bytemuck::{Pod, Zeroable};

pub const BUNDLE_PRICING_V4_DOMAIN: [u8; 32] = *b"ambient.bundle.pricing.v6\0\0\0\0\0\0\0";
const BUNDLE_FLUX_PRICING_V1_DOMAIN: [u8; 32] = *b"ambient.bundle.flux.pricing.v1\0\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct BundlePricingCommitmentV4Message {
    pub domain: [u8; 32],
    pub bundle_hash: [u8; 32],

    pub pricing_entry_count: u8,
    pub _reserved0: [u8; 7],

    pub pricing_entries: [BundleJobPricingV4; MAX_BUNDLE_JOBS],
}

impl BundlePricingCommitmentV4Message {
    pub fn new(bundle_hash: [u8; 32], pricing_entries: &[BundleJobPricingV4]) -> Option<Self> {
        if pricing_entries.is_empty() || pricing_entries.len() > MAX_BUNDLE_JOBS {
            return None;
        }

        let mut message = Self::zeroed();

        message.domain = BUNDLE_PRICING_V4_DOMAIN;
        message.bundle_hash = bundle_hash;
        message.pricing_entry_count = u8::try_from(pricing_entries.len()).ok()?;
        message
            .pricing_entries
            .get_mut(..pricing_entries.len())?
            .copy_from_slice(pricing_entries);

        Some(message)
    }

    pub fn as_bytes(&self) -> &[u8] {
        bytemuck::bytes_of(self)
    }
}

/// Commits the fixed whole and fractional award for every marked Flux job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct BundleFluxPricingCommitmentMessage {
    pub pricing: BundlePricingCommitmentV4Message,
    pub job_bitmap: u32,
    pub micro_lamports: [u32; MAX_BUNDLE_JOBS],
    pub _reserved: [u8; 4],
}

impl BundleFluxPricingCommitmentMessage {
    pub fn new(
        bundle_hash: [u8; 32],
        entries: &[BundleJobPricingV4],
        job_bitmap: u32,
        micro_lamports: &[u32],
    ) -> Option<Self> {
        let entries_len_u32 = u32::try_from(entries.len()).ok()?;
        if entries.is_empty()
            || entries.len() > MAX_BUNDLE_JOBS
            || micro_lamports.len() != entries.len()
            || job_bitmap == 0
            || job_bitmap.checked_shr(entries_len_u32) != Some(0)
            || micro_lamports.iter().enumerate().any(|(i, &micro)| {
                let bit = u32::try_from(i)
                    .ok()
                    .and_then(|shift| 1u32.checked_shl(shift));
                micro >= super::MICRO_LAMPORTS_PER_LAMPORT
                    || (micro != 0 && bit.is_none_or(|mask| job_bitmap & mask == 0))
            })
        {
            return None;
        }
        let mut message = Self::zeroed();
        message.pricing.domain = BUNDLE_FLUX_PRICING_V1_DOMAIN;
        message.pricing.bundle_hash = bundle_hash;
        message.pricing.pricing_entry_count = u8::try_from(entries.len()).ok()?;
        message
            .pricing
            .pricing_entries
            .get_mut(..entries.len())?
            .copy_from_slice(entries);
        message.job_bitmap = job_bitmap;
        message
            .micro_lamports
            .get_mut(..entries.len())?
            .copy_from_slice(micro_lamports);
        Some(message)
    }

    pub fn as_bytes(&self) -> &[u8] {
        bytemuck::bytes_of(self)
    }
}
