use super::{AccountDiscriminator, AccountHeaderV1, MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES};
use bytemuck::{Pod, Zeroable};

pub const LAMPORTS_PER_AMB: u64 = 1_000_000_000;
pub const MICRO_LAMPORTS_PER_LAMPORT: u32 = 1_000_000;

/// Marks fixed Flux awards in a pricing page. Each marked row stores its whole
/// lamports in the existing price field and its fractional lamports here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(C)]
pub struct FluxPagePricing {
    pub job_bitmap: u8,
    pub _reserved: [u8; 7],
    pub micro_lamports: [u32; MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES],
}

impl FluxPagePricing {
    pub fn is_flux(&self, index: usize) -> bool {
        if index >= self.micro_lamports.len() {
            return false;
        }
        let Ok(shift) = u32::try_from(index) else {
            return false;
        };
        let Some(bit) = 1u8.checked_shl(shift) else {
            return false;
        };
        self.job_bitmap & bit != 0
    }

    pub fn is_valid(&self, entry_count: usize) -> bool {
        if entry_count > self.micro_lamports.len() {
            return false;
        }
        let Ok(shift) = u32::try_from(entry_count) else {
            return false;
        };
        self.job_bitmap.checked_shr(shift) == Some(0)
            && self._reserved == [0; 7]
            && self.micro_lamports.iter().enumerate().all(|(i, &micro)| {
                micro < MICRO_LAMPORTS_PER_LAMPORT && (micro == 0 || self.is_flux(i))
            })
    }
}

/// The part of a bundle award that the winner can credit after finalization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(C)]
pub struct FluxEscrowAward {
    pub lamports: u64,
    pub micro_lamports: u32,
    pub has_flux_pricing: u8,
    pub claimed: u8,
    pub _reserved: [u8; 2],
}

impl FluxEscrowAward {
    /// Checks structural invariants for a stored Flux escrow award.
    pub const fn is_valid(&self) -> bool {
        self.has_flux_pricing <= 1
            && self.claimed <= 1
            && self.micro_lamports < MICRO_LAMPORTS_PER_LAMPORT
            && (self.has_flux_pricing != 0
                || (self.lamports == 0 && self.micro_lamports == 0 && self.claimed == 0))
    }
}

/// Native Flux earnings that belong to the miner identified by the account address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct MinerFluxBalance {
    pub header: AccountHeaderV1,
    pub amb: u64,
    pub lamports: u32,
    pub micro_lamports: u32,
}

impl Default for MinerFluxBalance {
    fn default() -> Self {
        Self::new()
    }
}

impl MinerFluxBalance {
    pub const LEN: usize = core::mem::size_of::<Self>();

    pub const fn new() -> Self {
        Self {
            header: AccountHeaderV1::new(AccountDiscriminator::MinerFluxBalance),
            amb: 0,
            lamports: 0,
            micro_lamports: 0,
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<&Self> {
        let balance: &Self = bytemuck::try_from_bytes(bytes).ok()?;
        (balance.header == Self::new().header && balance.normalized()).then_some(balance)
    }

    fn normalized(&self) -> bool {
        u64::from(self.lamports) < LAMPORTS_PER_AMB
            && self.micro_lamports < MICRO_LAMPORTS_PER_LAMPORT
    }

    pub fn credit(&self, lamports: u64, micro_lamports: u32) -> Option<Self> {
        const LAMPORTS_PER_AMB_U128: u128 = 1_000_000_000;
        const _: () = assert!(LAMPORTS_PER_AMB == 1_000_000_000);

        if !self.normalized() || micro_lamports >= MICRO_LAMPORTS_PER_LAMPORT {
            return None;
        }
        let micro = self.micro_lamports.checked_add(micro_lamports)?;
        let carry_lamports = micro.checked_div(MICRO_LAMPORTS_PER_LAMPORT)?;
        let remainder_micro = micro.checked_rem(MICRO_LAMPORTS_PER_LAMPORT)?;
        // Each operand fits u64. The sum and both carries fit u128.
        let whole = u128::from(self.lamports)
            .checked_add(u128::from(lamports))?
            .checked_add(u128::from(carry_lamports))?;
        let amb = u64::try_from(whole.checked_div(LAMPORTS_PER_AMB_U128)?).ok()?;
        let whole_rem = whole.checked_rem(LAMPORTS_PER_AMB_U128)?;
        Some(Self {
            amb: self.amb.checked_add(amb)?,
            lamports: u32::try_from(whole_rem).ok()?,
            micro_lamports: remainder_micro,
            ..*self
        })
    }

    /// Returns the amount that can be transferred in native lamports.
    pub fn whole_lamports(&self) -> Option<u64> {
        if !self.normalized() {
            return None;
        }
        self.amb
            .checked_mul(LAMPORTS_PER_AMB)?
            .checked_add(u64::from(self.lamports))
    }

    /// Funds required in addition to rent, including the lamport covering a fraction.
    pub fn backing_lamports(&self) -> Option<u64> {
        self.whole_lamports()?
            .checked_add(u64::from(self.micro_lamports != 0))
    }
}
