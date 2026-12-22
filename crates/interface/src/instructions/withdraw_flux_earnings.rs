use super::{AuctionInstructionAccounts, to_program_error};
use ambient_auction_api::{
    InstructionAccounts, WithdrawFluxEarningsAccounts, WithdrawFluxEarningsArgs,
};
use pinocchio::{account_info::AccountInfo, instruction::AccountMeta, program_error::ProgramError};

pub struct WithdrawFluxEarningsInstructionAccounts<'a>(
    WithdrawFluxEarningsAccounts<'a, AccountInfo>,
);

impl<'a> TryFrom<&'a [AccountInfo]> for WithdrawFluxEarningsInstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        let accounts =
            WithdrawFluxEarningsAccounts::try_from(accounts).map_err(to_program_error)?;
        if !accounts.miner.is_signer() {
            return Err(ProgramError::MissingRequiredSignature);
        }
        if !accounts.miner.is_writable() {
            return Err(ProgramError::InvalidArgument);
        }
        super::validate_mutable_auction_state_account(accounts.miner_balance)?;
        Ok(Self(accounts))
    }
}

impl<'a> AuctionInstructionAccounts<'a> for WithdrawFluxEarningsInstructionAccounts<'a> {
    type Inner = WithdrawFluxEarningsAccounts<'a, AccountInfo>;

    fn inner(&self) -> &Self::Inner {
        &self.0
    }

    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner().iter().map(AccountMeta::from)
    }
}

pub struct WithdrawFluxEarningsInstruction<'a> {
    pub accounts: WithdrawFluxEarningsInstructionAccounts<'a>,
    pub data: WithdrawFluxEarningsArgs,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for WithdrawFluxEarningsInstruction<'a> {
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
