use super::{AccountDiscriminator, AccountHeaderV1};
use bytemuck::{Pod, Zeroable};
use core::mem::{align_of, offset_of, size_of};
use core::num::NonZeroU64;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct RawReplayClassRemovalV1Data {
    header: AccountHeaderV1,
    removal_seq: [u8; 8],
}

const _: () = {
    assert!(size_of::<RawReplayClassRemovalV1Data>() == 16);
    assert!(align_of::<RawReplayClassRemovalV1Data>() == 1);
    assert!(offset_of!(RawReplayClassRemovalV1Data, removal_seq) == 8);
};

/// Administrative removals for one replay class and verifier node.
/// The first removal creates the account with a count of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayClassRemovalV1(NonZeroU64);

impl ReplayClassRemovalV1 {
    pub const LEN: usize = size_of::<RawReplayClassRemovalV1Data>();
    pub const HEADER: AccountHeaderV1 =
        AccountHeaderV1::new(AccountDiscriminator::ReplayClassRemovalV1);

    pub const fn new(removal_seq: NonZeroU64) -> Self {
        Self(removal_seq)
    }

    pub const fn removal_seq(self) -> NonZeroU64 {
        self.0
    }

    /// Validates the data of an initialized account. Callers must also check
    /// the address, program owner and executable flag before trusting the count.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let raw = bytemuck::try_from_bytes::<RawReplayClassRemovalV1Data>(bytes).ok()?;
        if raw.header != Self::HEADER {
            return None;
        }
        NonZeroU64::new(u64::from_le_bytes(raw.removal_seq)).map(Self)
    }

    pub fn to_bytes(self) -> [u8; Self::LEN] {
        bytemuck::cast(RawReplayClassRemovalV1Data {
            header: Self::HEADER,
            removal_seq: self.0.get().to_le_bytes(),
        })
    }
}
