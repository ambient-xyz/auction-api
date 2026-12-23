use super::{AuctionInstructionAccounts, to_program_error, validate_settlement_bundle_escrow};
use crate::SYSTEM_PROGRAM_ID;
use ambient_auction_api::{
    ClaimFluxEarningsArgs, ClaimFluxEarningsToBalanceAccounts, InstructionAccounts,
};
use pinocchio::{account_info::AccountInfo, instruction::AccountMeta, program_error::ProgramError};

pub struct ClaimFluxEarningsInstructionAccounts<'a>(
    ClaimFluxEarningsToBalanceAccounts<'a, AccountInfo>,
);

impl<'a> TryFrom<&'a [AccountInfo]> for ClaimFluxEarningsInstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        let accounts =
            ClaimFluxEarningsToBalanceAccounts::try_from(accounts).map_err(to_program_error)?;
        validate_settlement_bundle_escrow(accounts.bundle_escrow, true)?;
        // Interface contract: `payer` must always be a writable signer, and an uninitialized
        // System-owned `miner_balance` with non-empty data fails with `InvalidAccountData`
        // before program-level PDA creation checks run.
        if !accounts.payer.is_signer() {
            return Err(ProgramError::MissingRequiredSignature);
        }
        if !accounts.payer.is_writable()
            || !accounts.miner_balance.is_writable()
            || accounts.miner_balance.executable()
        {
            return Err(ProgramError::InvalidArgument);
        }
        if accounts.system_program.key() != &SYSTEM_PROGRAM_ID {
            return Err(ProgramError::IncorrectProgramId);
        }
        if accounts.miner_balance.is_owned_by(&SYSTEM_PROGRAM_ID) {
            if !accounts.miner_balance.data_is_empty() {
                return Err(ProgramError::InvalidAccountData);
            }
        } else if !accounts.miner_balance.is_owned_by(&ambient_auction_api::ID) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        Ok(Self(accounts))
    }
}

impl<'a> AuctionInstructionAccounts<'a> for ClaimFluxEarningsInstructionAccounts<'a> {
    type Inner = ClaimFluxEarningsToBalanceAccounts<'a, AccountInfo>;

    fn inner(&self) -> &Self::Inner {
        &self.0
    }

    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner().iter().map(AccountMeta::from)
    }
}

pub struct ClaimFluxEarningsInstruction<'a> {
    pub accounts: ClaimFluxEarningsInstructionAccounts<'a>,
    pub data: ClaimFluxEarningsArgs,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for ClaimFluxEarningsInstruction<'a> {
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
