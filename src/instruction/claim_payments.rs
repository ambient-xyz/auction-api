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
    /// Omit the wallet to burn a forfeited bond independently of its rent refund.
    pub bond_refund_recipient: Option<&'a T>,
    pub incinerator: &'a T,
}

impl<'a, T> TryFrom<&'a [T]> for ClaimDisputeBondAccounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [bundle_verification_dispute, remaining @ ..] = accounts else {
            return Err(AuctionError::NotEnoughAccounts);
        };
        let (bond_refund_recipient, incinerator) = match remaining {
            [incinerator] => (None, incinerator),
            [refund, incinerator, ..] => (Some(refund), incinerator),
            [] => return Err(AuctionError::NotEnoughAccounts),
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
        std::iter::once(self.bundle_verification_dispute)
            .chain(self.bond_refund_recipient)
            .chain(std::iter::once(self.incinerator))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct ClaimDisputeBondArgs {}
