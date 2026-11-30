use crate::{error::AuctionError, InstructionAccounts};
use bytemuck::{Pod, Zeroable};

#[derive(Clone, Debug)]
pub struct ClaimFluxEarningsAccounts<'a, T> {
    pub payer: &'a T,
    pub bundle_escrow: &'a T,
    pub miner_balance: &'a T,
    pub requester_refund_recipient: &'a T,
    pub system_program: &'a T,
}

impl<'a, T> TryFrom<&'a [T]> for ClaimFluxEarningsAccounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [payer, bundle_escrow, miner_balance, requester_refund_recipient, system_program, ..] =
            accounts
        else {
            return Err(AuctionError::NotEnoughAccounts);
        };
        Ok(Self {
            payer,
            bundle_escrow,
            miner_balance,
            requester_refund_recipient,
            system_program,
        })
    }
}

impl<'a, T> InstructionAccounts<'a, T> for ClaimFluxEarningsAccounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        [
            self.payer,
            self.bundle_escrow,
            self.miner_balance,
            self.requester_refund_recipient,
            self.system_program,
        ]
        .into_iter()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct ClaimFluxEarningsArgs {}

#[derive(Clone, Debug)]
pub struct WithdrawFluxEarningsAccounts<'a, T> {
    pub miner: &'a T,
    pub miner_balance: &'a T,
}

impl<'a, T> TryFrom<&'a [T]> for WithdrawFluxEarningsAccounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [miner, miner_balance, ..] = accounts else {
            return Err(AuctionError::NotEnoughAccounts);
        };
        Ok(Self {
            miner,
            miner_balance,
        })
    }
}

impl<'a, T> InstructionAccounts<'a, T> for WithdrawFluxEarningsAccounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        [self.miner, self.miner_balance].into_iter()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct WithdrawFluxEarningsArgs {}
