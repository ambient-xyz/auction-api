use crate::error::AuctionError;
use crate::{
    ConfigPolicyV2, ConfigPolicyV2Flags, InstructionAccounts, Pubkey, RequestTier,
    RequestTierConfigV2,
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
    /// Checks the fields this patch requested in the stored policy.
    /// Only the SmallV3 wire format carries `small_credit_enabled`.
    pub fn matches_policy(
        &self,
        policy: &ConfigPolicyV2,
        small_credit_enabled: Option<u8>,
    ) -> bool {
        match self.patch_kind {
            ConfigPolicyV2PatchKind::FLAGS => policy.policy_flags == self.policy_flags,
            ConfigPolicyV2PatchKind::AUTHORITY => {
                let index = usize::from(self.authority_index);
                let stored = match self.authority_kind {
                    ConfigPolicyV2AuthorityKind::ADMIN => policy.admin_authorities.get(index),
                    ConfigPolicyV2AuthorityKind::SERVICE => policy.service_authorities.get(index),
                    _ => None,
                };
                stored == Some(&self.authority)
            }
            ConfigPolicyV2PatchKind::VERIFIER_SETTINGS => {
                policy.v2_verifiers_per_auction == self.v2_verifiers_per_auction
                    && policy.v2_verifier_quorum == self.v2_verifier_quorum
            }
            ConfigPolicyV2PatchKind::TIER_CONFIG => RequestTier::try_from(self.tier)
                .is_ok_and(|tier| policy.tier_config(tier) == &self.tier_config),
            ConfigPolicyV2PatchKind::MAX_AUCTION_CREDITS_PER_UPDATE => {
                policy.max_auction_credits_per_update == self.max_auction_credits_per_update
            }
            ConfigPolicyV2PatchKind::DISPUTE_SETTINGS => {
                small_credit_enabled.is_none()
                    && policy.missed_verification_dispute_window_slots
                        == self.missed_verification_dispute_window_slots
                    && policy.dispute_verification_window_slots
                        == self.dispute_verification_window_slots
                    && policy.paid_verification_dispute_window_slots
                        == self.paid_verification_dispute_window_slots
                    && policy.paid_verification_dispute_bond_lamports
                        == self.paid_verification_dispute_bond_lamports
            }
            ConfigPolicyV2PatchKind::PAID_DISPUTE_BOND_RATE => {
                small_credit_enabled.is_none()
                    && policy.paid_dispute_bond_bps() == self.paid_dispute_bond_bps()
            }
            ConfigPolicyV2PatchKind::SMALL_CREDIT_SETTINGS => {
                policy.small_credit_settings_word_is_canonical()
                    && small_credit_enabled == Some(u8::from(policy.small_credit_enabled()))
                    && policy.small_credit_mint() == self.authority
            }
            ConfigPolicyV2PatchKind::SMALL_CREDIT_SLASH_AUTHORITY => {
                small_credit_enabled.is_some()
                    && policy.small_credit_slash_authority() == self.authority
            }
            _ => false,
        }
    }

    pub fn paid_dispute_bond_bps(&self) -> u16 {
        let [_, b0, b1] = self._reserved0;
        u16::from_le_bytes([b0, b1])
    }

    pub fn set_paid_dispute_bond_bps(&mut self, bps: u16) {
        let [b0, b1] = bps.to_le_bytes();
        let [_, dst0, dst1] = &mut self._reserved0;
        *dst0 = b0;
        *dst1 = b1;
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
