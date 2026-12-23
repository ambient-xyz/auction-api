//! The most recent spans a miner recorded for one replay engine.
use super::{AccountDiscriminator, AccountHeaderV1, Pubkey};
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Anchors kept in the account, newest last in ring order. Older ones remain in transaction history.
pub const REPLAY_ANCHOR_V1_RECENT: usize = 8;

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct ReplayAnchorEntryV1 {
    pub span_id: u64,
    pub slot: u64,
    pub commit_sha256: [u8; 32],
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct ReplayAnchorV1 {
    /// The miner's node key, which signs its span commits and every anchor.
    pub miner_node: Pubkey,
    /// SHA-256 of the engine id, as in the signed span commit.
    pub engine: [u8; 32],
    /// The span of the first anchor.
    pub first_span_id: u64,
    pub anchor_count: u64,
    pub bump: u8,
    pub _reserved0: [u8; 7],
    /// The last [`REPLAY_ANCHOR_V1_RECENT`] anchors. Anchor `n` (0-based) is at `n % REPLAY_ANCHOR_V1_RECENT`.
    pub recent: [ReplayAnchorEntryV1; REPLAY_ANCHOR_V1_RECENT],
}

impl ReplayAnchorV1 {
    pub const HEADER: AccountHeaderV1 = AccountHeaderV1::new(AccountDiscriminator::ReplayAnchorV1);
    pub const LEN: usize = AccountHeaderV1::LEN + size_of::<Self>();

    /// Callers must also check the address, owner, miner and engine.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (header, payload) = bytes.split_at_checked(AccountHeaderV1::LEN)?;
        if header != bytemuck::bytes_of(&Self::HEADER) {
            return None;
        }
        bytemuck::try_pod_read_unaligned(payload).ok()
    }

    pub fn write_bytes(&self, bytes: &mut [u8]) -> bool {
        if bytes.len() != Self::LEN {
            return false;
        }
        let Some((header, payload)) = bytes.split_at_mut_checked(AccountHeaderV1::LEN) else {
            return false;
        };
        header.copy_from_slice(bytemuck::bytes_of(&Self::HEADER));
        payload.copy_from_slice(bytemuck::bytes_of(self));
        true
    }

    /// Append a checked span to the ring. Leave it unchanged if the count is full.
    #[must_use]
    pub fn push(&mut self, entry: ReplayAnchorEntryV1) -> bool {
        const RECENT_CAP_U64: u64 = 8;
        const _: () = assert!(REPLAY_ANCHOR_V1_RECENT == 8);

        let Some(next) = self.anchor_count.checked_add(1) else {
            return false;
        };
        let Some(slot_u64) = self.anchor_count.checked_rem(RECENT_CAP_U64) else {
            return false;
        };
        let Ok(slot_index) = usize::try_from(slot_u64) else {
            return false;
        };
        let Some(slot) = self.recent.get_mut(slot_index) else {
            return false;
        };
        *slot = entry;
        if self.anchor_count == 0 {
            self.first_span_id = entry.span_id;
        }
        self.anchor_count = next;
        true
    }
}
