use crate::error::AuctionError;
use crate::{
    ConfigPolicyV2Flags, InstructionAccounts, Pubkey, ReplayPolicyV1, RequestTierConfigV2,
};
use bytemuck::{Pod, Zeroable};

#[derive(Debug, Clone)]
#[repr(C)]
pub struct SetConfigPolicyV2Accounts<'a, T> {
    pub authority: &'a T,
    pub config_policy: &'a T,
}

impl<'a, T> TryFrom<&'a [T]> for SetConfigPolicyV2Accounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [authority, config_policy, ..] = accounts else {
            return Err(Self::Error::NotEnoughAccounts);
        };

        Ok(Self {
            authority,
            config_policy,
        })
    }
}

impl<'a, T> InstructionAccounts<'a, T> for SetConfigPolicyV2Accounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        std::iter::once(self.authority).chain(std::iter::once(self.config_policy))
    }
}

#[derive(Pod, Clone, Copy, Zeroable, PartialEq, Eq, Debug)]
#[repr(transparent)]
pub struct ConfigPolicyV2PatchKind(pub u8);

impl ConfigPolicyV2PatchKind {
    pub const FLAGS: Self = Self(0);
    pub const AUTHORITY: Self = Self(1);
    pub const VERIFIER_SETTINGS: Self = Self(2);
    pub const TIER_CONFIG: Self = Self(3);
    pub const MAX_AUCTION_CREDITS_PER_UPDATE: Self = Self(4);
    pub const DISPUTE_SETTINGS: Self = Self(5);
    pub const SMALL_CREDIT_SLASH_AUTHORITY: Self = Self(6);
    pub const SMALL_CREDIT_SETTINGS: Self = Self(7);
    pub const PAID_DISPUTE_BOND_RATE: Self = Self(8);
    /// Replaces `ConfigPolicyV2.replay`; carried only by [`SetConfigPolicyReplayV1Args`].
    pub const REPLAY_SETTINGS: Self = Self(8);
}

#[derive(Pod, Clone, Copy, Zeroable, PartialEq, Eq, Debug)]
#[repr(transparent)]
pub struct ConfigPolicyV2AuthorityKind(pub u8);

impl ConfigPolicyV2AuthorityKind {
    pub const ADMIN: Self = Self(0);
    pub const SERVICE: Self = Self(1);
}

/// Newer V2 payload; SmallV3 programs require [`SetConfigPolicySmallV3Args`].
#[derive(Pod, Clone, Copy, Zeroable, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct SetConfigPolicyV2Args {
    pub patch_kind: ConfigPolicyV2PatchKind,
    pub authority_kind: ConfigPolicyV2AuthorityKind,
    pub authority_index: u8,
    pub v2_verifiers_per_auction: u8,
    pub v2_verifier_quorum: u8,
    pub _reserved0: [u8; 3],
    pub tier: u64,
    pub policy_flags: ConfigPolicyV2Flags,
    pub max_auction_credits_per_update: u64,
    pub missed_verification_dispute_window_slots: u64,
    pub dispute_verification_window_slots: u64,
    pub paid_verification_dispute_window_slots: u64,
    pub paid_verification_dispute_bond_lamports: u64,
    pub authority: Pubkey,
    pub tier_config: RequestTierConfigV2,
}

impl SetConfigPolicyV2Args {
    pub fn paid_dispute_bond_bps(&self) -> u16 {
        u16::from_le_bytes([self._reserved0[1], self._reserved0[2]])
    }

    pub fn set_paid_dispute_bond_bps(&mut self, bps: u16) {
        self._reserved0[1..].copy_from_slice(&bps.to_le_bytes());
    }
}

/// 160-byte configuration payload used by SmallV3 program revision `4f7756b`.
#[derive(Pod, Clone, Copy, Zeroable, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct SetConfigPolicySmallV3Args {
    pub patch_kind: ConfigPolicyV2PatchKind,
    pub authority_kind: ConfigPolicyV2AuthorityKind,
    pub authority_index: u8,
    pub v2_verifiers_per_auction: u8,
    pub v2_verifier_quorum: u8,
    pub small_credit_enabled: u8,
    pub _reserved0: [u8; 2],
    pub tier: u64,
    pub policy_flags: ConfigPolicyV2Flags,
    pub max_auction_credits_per_update: u64,
    pub authority: Pubkey,
    pub tier_config: RequestTierConfigV2,
}

/// 104-byte payload for [`ConfigPolicyV2PatchKind::REPLAY_SETTINGS`].
#[derive(Pod, Clone, Copy, Zeroable, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct SetConfigPolicyReplayV1Args {
    pub patch_kind: ConfigPolicyV2PatchKind,
    pub _reserved0: [u8; 7],
    pub replay: ReplayPolicyV1,
}
