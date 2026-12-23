//! Shared account layout identifiers for versioned account-state rollouts.
//!
//! When additional account types adopt this model, keep the shape simple:
//! - raw payload struct: `RawXData`
//! - byte-backed accessors: `XRef` / `XMut`
//! - layout classifier: `parse_x_layout`
//! - legacy size constant: `LEGACY_LEN`

use bytemuck::{Pod, Zeroable};
use num_enum::{IntoPrimitive, TryFromPrimitive};

/// Bit 0 of [`AccountHeaderV1::flags`] marks that terminal refund retention started.
pub const REFUND_RETENTION_STARTED_FLAG: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, TryFromPrimitive, IntoPrimitive, Zeroable)]
#[repr(u8)]
pub enum AccountDiscriminator {
    Unknown = 0,
    BundleEscrowV2 = 8,
    BundleVerifierPageV2 = 9,
    BundleVerificationDisputeV2 = 10,
    ReplayAnchorV1 = 11,
    MinerFluxBalance = 13,
    ReplayClassRemovalV1 = 14,
}

impl AccountDiscriminator {
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::BundleEscrowV2 => 8,
            Self::BundleVerifierPageV2 => 9,
            Self::BundleVerificationDisputeV2 => 10,
            Self::ReplayAnchorV1 => 11,
            Self::MinerFluxBalance => 13,
            Self::ReplayClassRemovalV1 => 14,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, TryFromPrimitive, IntoPrimitive, Zeroable)]
#[repr(u8)]
pub enum AccountLayoutVersion {
    LegacyV0 = 0,
    V1 = 1,
    V2 = 2,
    V3 = 3,
    V4 = 4,
}

impl AccountLayoutVersion {
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::LegacyV0 => 0,
            Self::V1 => 1,
            Self::V2 => 2,
            Self::V3 => 3,
            Self::V4 => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedAccountLayout {
    pub discriminator: AccountDiscriminator,
    pub version: AccountLayoutVersion,
}

impl ParsedAccountLayout {
    pub const fn new(discriminator: AccountDiscriminator, version: AccountLayoutVersion) -> Self {
        Self {
            discriminator,
            version,
        }
    }

    pub const fn legacy_v0(discriminator: AccountDiscriminator) -> Self {
        Self::new(discriminator, AccountLayoutVersion::LegacyV0)
    }

    pub const fn is_legacy(self) -> bool {
        matches!(self.version, AccountLayoutVersion::LegacyV0)
    }
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq, Eq, Default)]
#[repr(C)]
pub struct AccountHeaderV1 {
    pub discriminator: u8,
    pub version: u8,
    pub _reserved: [u8; 5],
    pub flags: u8,
}

const _: () = assert!(std::mem::size_of::<AccountHeaderV1>() == 8);

impl AccountHeaderV1 {
    pub const LEN: usize = std::mem::size_of::<Self>();

    pub const fn new(discriminator: AccountDiscriminator) -> Self {
        Self {
            discriminator: discriminator.to_u8(),
            version: AccountLayoutVersion::V1.to_u8(),
            _reserved: [0; 5],
            flags: 0,
        }
    }

    pub const fn with_version(
        discriminator: AccountDiscriminator,
        version: AccountLayoutVersion,
    ) -> Self {
        Self {
            discriminator: discriminator.to_u8(),
            version: version.to_u8(),
            _reserved: [0; 5],
            flags: 0,
        }
    }

    pub const fn refund_retention_started(&self) -> bool {
        self.flags & REFUND_RETENTION_STARTED_FLAG != 0
    }

    pub fn mark_refund_retention_started(&mut self) {
        self.flags |= REFUND_RETENTION_STARTED_FLAG;
    }

    pub fn layout(&self) -> Option<ParsedAccountLayout> {
        let discriminator = AccountDiscriminator::try_from(self.discriminator).ok()?;
        let version = AccountLayoutVersion::try_from(self.version).ok()?;
        Some(ParsedAccountLayout::new(discriminator, version))
    }
}
