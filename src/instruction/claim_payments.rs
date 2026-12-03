use crate::{error::AuctionError, InstructionAccounts};
use bytemuck::{Pod, Zeroable};

#[derive(Clone, Debug)]
pub struct ClaimBundleRefundAccounts<'a, T> {
    pub bundle_escrow: &'a T,
    pub requester_refund_recipient: &'a T,
}

impl<'a, T> TryFrom<&'a [T]> for ClaimBundleRefundAccounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [bundle_escrow, requester_refund_recipient, ..] = accounts else {
            return Err(AuctionError::NotEnoughAccounts);
        };
        Ok(Self {
            bundle_escrow,
            requester_refund_recipient,
        })
    }
}

impl<'a, T> InstructionAccounts<'a, T> for ClaimBundleRefundAccounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        [self.bundle_escrow, self.requester_refund_recipient].into_iter()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct ClaimBundleRefundArgs {}

#[derive(Clone, Debug)]
pub struct ClaimDisputeBondAccounts<'a, T> {
    pub bundle_verification_dispute: &'a T,
    pub bond_refund_recipient: &'a T,
    pub incinerator: &'a T,
}

impl<'a, T> TryFrom<&'a [T]> for ClaimDisputeBondAccounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [bundle_verification_dispute, bond_refund_recipient, incinerator, ..] = accounts else {
            return Err(AuctionError::NotEnoughAccounts);
        };
        Ok(Self {
            bundle_verification_dispute,
            bond_refund_recipient,
            incinerator,
        })
    }
}

impl<'a, T> InstructionAccounts<'a, T> for ClaimDisputeBondAccounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        [
            self.bundle_verification_dispute,
            self.bond_refund_recipient,
            self.incinerator,
        ]
        .into_iter()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct ClaimDisputeBondArgs {}
