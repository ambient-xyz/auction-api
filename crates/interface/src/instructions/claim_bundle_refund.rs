use super::{AuctionInstructionAccounts, to_program_error, validate_settlement_bundle_escrow};
use ambient_auction_api::{ClaimBundleRefundAccounts, ClaimBundleRefundArgs, InstructionAccounts};
use pinocchio::{account_info::AccountInfo, instruction::AccountMeta, program_error::ProgramError};

pub struct ClaimBundleRefundInstructionAccounts<'a>(ClaimBundleRefundAccounts<'a, AccountInfo>);

impl<'a> TryFrom<&'a [AccountInfo]> for ClaimBundleRefundInstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        let accounts = ClaimBundleRefundAccounts::try_from(accounts).map_err(to_program_error)?;
        validate_settlement_bundle_escrow(accounts.bundle_escrow, true)?;
        if !accounts.requester_refund_recipient.is_writable() {
            return Err(ProgramError::InvalidArgument);
        }
        Ok(Self(accounts))
    }
}

impl<'a> AuctionInstructionAccounts<'a> for ClaimBundleRefundInstructionAccounts<'a> {
    type Inner = ClaimBundleRefundAccounts<'a, AccountInfo>;

    fn inner(&self) -> &Self::Inner {
        &self.0
    }

    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner().iter().map(AccountMeta::from)
    }
}

pub struct ClaimBundleRefundInstruction<'a> {
    pub accounts: ClaimBundleRefundInstructionAccounts<'a>,
    pub data: ClaimBundleRefundArgs,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for ClaimBundleRefundInstruction<'a> {
    type Error = ProgramError;

    fn try_from((accounts, data): (&'a [AccountInfo], &'a [u8])) -> Result<Self, Self::Error> {
        Ok(Self {
            accounts: accounts.try_into()?,
            data: data
                .try_into()
                .map_err(|_| ProgramError::InvalidInstructionData)?,
        })
    }
}
