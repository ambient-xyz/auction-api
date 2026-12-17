use super::{AuctionInstructionAccounts, to_program_error};
use crate::INCINERATOR_ID;
use ambient_auction_api::{ClaimDisputeBondAccounts, ClaimDisputeBondArgs, InstructionAccounts};
use pinocchio::{account_info::AccountInfo, instruction::AccountMeta, program_error::ProgramError};

pub struct ClaimDisputeBondInstructionAccounts<'a>(ClaimDisputeBondAccounts<'a, AccountInfo>);

impl<'a> TryFrom<&'a [AccountInfo]> for ClaimDisputeBondInstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        let accounts = ClaimDisputeBondAccounts::try_from(accounts).map_err(to_program_error)?;
        super::validate_mutable_auction_state_account(accounts.bundle_verification_dispute)?;
        crate::pda::validate_initialized_dispute_account(
            accounts.bundle_verification_dispute,
            None,
        )?;
        let recipient = accounts
            .bond_refund_recipient
            .unwrap_or(accounts.incinerator);
        if accounts.incinerator.key() != &INCINERATOR_ID || !recipient.is_writable() {
            return Err(ProgramError::InvalidArgument);
        }
        // The program checks whether the recorded outcome also requires a writable incinerator.
        Ok(Self(accounts))
    }
}

impl<'a> AuctionInstructionAccounts<'a> for ClaimDisputeBondInstructionAccounts<'a> {
    type Inner = ClaimDisputeBondAccounts<'a, AccountInfo>;

    fn inner(&self) -> &Self::Inner {
        &self.0
    }

    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner().iter().map(AccountMeta::from)
    }
}

pub struct ClaimDisputeBondInstruction<'a> {
    pub accounts: ClaimDisputeBondInstructionAccounts<'a>,
    pub data: ClaimDisputeBondArgs,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for ClaimDisputeBondInstruction<'a> {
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
