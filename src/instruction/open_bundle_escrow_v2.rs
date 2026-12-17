use crate::error::AuctionError;
use crate::{InstructionAccounts, RequestTier, PUBKEY_BYTES};
use bytemuck::{Pod, Zeroable};

#[derive(Clone, Debug)]
#[repr(C)]
pub struct OpenBundleEscrowV2Accounts<'a, T> {
    pub payer: &'a T,
    pub bundle_escrow: &'a T,
    pub config_policy: &'a T,
    pub system_program: &'a T,
}

impl<'a, T> TryFrom<&'a [T]> for OpenBundleEscrowV2Accounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [payer, bundle_escrow, config_policy, system_program, ..] = accounts else {
            return Err(AuctionError::NotEnoughAccounts);
        };

        Ok(Self {
            payer,
            bundle_escrow,
            config_policy,
            system_program,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenBundleEscrowV2AccountKeys<T> {
    pub payer: T,
    pub bundle_escrow: T,
    pub config_policy: T,
    pub system_program: T,
}

impl<T> OpenBundleEscrowV2AccountKeys<T> {
    pub fn as_accounts(&self) -> OpenBundleEscrowV2Accounts<'_, T> {
        OpenBundleEscrowV2Accounts {
            payer: &self.payer,
            bundle_escrow: &self.bundle_escrow,
            config_policy: &self.config_policy,
            system_program: &self.system_program,
        }
    }
}

impl<'a, T> InstructionAccounts<'a, T> for OpenBundleEscrowV2AccountKeys<T>
where
    T: 'a,
{
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        std::iter::once(&self.payer)
            .chain(std::iter::once(&self.bundle_escrow))
            .chain(std::iter::once(&self.config_policy))
            .chain(std::iter::once(&self.system_program))
    }
}

impl<'a, T> OpenBundleEscrowV2Accounts<'a, T>
where
    T: Clone,
{
    pub fn to_account_keys(&self) -> OpenBundleEscrowV2AccountKeys<T> {
        OpenBundleEscrowV2AccountKeys {
            payer: self.payer.clone(),
            bundle_escrow: self.bundle_escrow.clone(),
            config_policy: self.config_policy.clone(),
            system_program: self.system_program.clone(),
        }
    }
}

impl<'a, T> InstructionAccounts<'a, T> for OpenBundleEscrowV2Accounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        std::iter::once(self.payer)
            .chain(std::iter::once(self.bundle_escrow))
            .chain(std::iter::once(self.config_policy))
            .chain(std::iter::once(self.system_program))
    }
}

#[derive(Clone, Copy, Zeroable, PartialEq, Eq, Debug, Pod)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct OpenBundleEscrowV2Args {
    pub bundle_version: u32,
    pub _reserved0: [u8; 4],
    pub reward_tier: u64,
    pub bundle_hash: [u8; 32],
    pub coordinator: [u8; PUBKEY_BYTES],
    pub requester_refund_recipient: [u8; PUBKEY_BYTES],
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub escrow_lamports: u64,
}

impl OpenBundleEscrowV2Args {
    pub fn request_tier(&self) -> Result<RequestTier, AuctionError> {
        RequestTier::try_from(self.reward_tier)
            .map_err(|_| AuctionError::InvalidOpenBundleEscrowV2Args)
    }
}

#[derive(Clone, Copy, Zeroable, PartialEq, Eq, Debug, Pod)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct OpenBundleEscrowV4Args {
    pub bundle_version: u32,
    pub _reserved0: [u8; 4],
    pub reward_tier: u64,
    pub bundle_hash: [u8; 32],
    pub coordinator: [u8; PUBKEY_BYTES],
    pub requester_refund_recipient: [u8; PUBKEY_BYTES],
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub escrow_lamports: u64,
    pub expected_page_count: u8,
    pub _reserved1: [u8; 7],
}

impl OpenBundleEscrowV4Args {
    pub fn request_tier(&self) -> Result<RequestTier, AuctionError> {
        RequestTier::try_from(self.reward_tier)
            .map_err(|_| AuctionError::InvalidOpenBundleEscrowV2Args)
    }
}

#[derive(Clone, Copy, Zeroable, PartialEq, Eq, Debug, Pod)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct OpenPricedBundleEscrowV4Args {
    pub bundle_version: u32,
    pub _reserved0: [u8; 4],
    pub reward_tier: u64,
    pub bundle_hash: [u8; 32],
    pub coordinator: [u8; PUBKEY_BYTES],
    pub requester_refund_recipient: [u8; PUBKEY_BYTES],
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub escrow_lamports: u64,
    pub expected_page_count: u8,
    pub _reserved1: [u8; 7],
    pub pricing_commitment: [u8; 32],
}

impl OpenPricedBundleEscrowV4Args {
    pub fn request_tier(&self) -> Result<RequestTier, AuctionError> {
        RequestTier::try_from(self.reward_tier)
            .map_err(|_| AuctionError::InvalidOpenBundleEscrowV2Args)
    }
}

pub type OpenSmallBundleEscrowV4Accounts<'a, T> = OpenBundleEscrowV2Accounts<'a, T>;
pub type OpenSmallBundleEscrowV4AccountKeys<T> = OpenBundleEscrowV2AccountKeys<T>;

#[derive(Clone, Copy, Zeroable, PartialEq, Eq, Debug, Pod)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct OpenSmallBundleEscrowV4Args {
    pub bundle_version: u32,
    pub _reserved0: [u8; 4],
    pub bundle_hash: [u8; 32],
    pub coordinator: [u8; PUBKEY_BYTES],
    pub requester_refund_recipient: [u8; PUBKEY_BYTES],
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub expected_page_count: u8,
    pub _reserved1: [u8; 7],
    pub winner_node_pubkey: [u8; PUBKEY_BYTES],
}
