use crate::error::AuctionError;
use crate::{BundleVerificationDisputeV2Kind, InstructionAccounts};
use bytemuck::{Pod, Zeroable};

#[derive(Clone, Debug)]
#[repr(C)]
pub struct DisputeBundleVerificationV2Accounts<'a, T> {
    pub dispute_payer: &'a T,
    pub bundle_escrow: &'a T,
    pub bundle_verification_dispute: &'a T,
    pub bond_refund_recipient: &'a T,
    pub config_policy: &'a T,
    pub system_program: &'a T,
    pub auction_verifiers: Option<&'a T>,
}

impl<'a, T> TryFrom<&'a [T]> for DisputeBundleVerificationV2Accounts<'a, T> {
    type Error = AuctionError;

    fn try_from(accounts: &'a [T]) -> Result<Self, Self::Error> {
        let [dispute_payer, bundle_escrow, bundle_verification_dispute, bond_refund_recipient, config_policy, system_program, remaining @ ..] =
            accounts
        else {
            return Err(AuctionError::NotEnoughAccounts);
        };

        Ok(Self {
            dispute_payer,
            bundle_escrow,
            bundle_verification_dispute,
            bond_refund_recipient,
            config_policy,
            system_program,
            auction_verifiers: remaining.first(),
        })
    }
}

impl<'a, T> InstructionAccounts<'a, T> for DisputeBundleVerificationV2Accounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T> {
        std::iter::once(self.dispute_payer)
            .chain(std::iter::once(self.bundle_escrow))
            .chain(std::iter::once(self.bundle_verification_dispute))
            .chain(std::iter::once(self.bond_refund_recipient))
            .chain(std::iter::once(self.config_policy))
            .chain(std::iter::once(self.system_program))
            .chain(self.auction_verifiers)
    }
}

#[derive(Clone, Copy, Zeroable, PartialEq, Eq, Debug, Pod)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct DisputeBundleVerificationV2Args {
    pub kind: BundleVerificationDisputeV2Kind,
    pub _reserved: [u8; 7],
}

/// An opener can pick an unused round when an earlier dispute still holds its bond.
#[derive(Clone, Copy, Zeroable, PartialEq, Eq, Debug, Pod)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(C)]
pub struct DisputeBundleVerificationV2RoundArgs {
    pub dispute: DisputeBundleVerificationV2Args,
    pub round: u32,
}

impl DisputeBundleVerificationV2Args {
    pub fn decode_with_round(data: &[u8]) -> Result<(Self, Option<u32>), bytemuck::PodCastError> {
        if data.len() == std::mem::size_of::<DisputeBundleVerificationV2RoundArgs>() {
            let args = DisputeBundleVerificationV2RoundArgs::try_from(data)?;
            Ok((args.dispute, Some(args.round)))
        } else {
            Ok((Self::try_from(data)?, None))
        }
    }
}
