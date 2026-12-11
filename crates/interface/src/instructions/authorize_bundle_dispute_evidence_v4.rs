use super::{AuctionInstructionAccounts, to_program_error};
use ambient_auction_api::{
    AuthorizeBundleDisputeEvidenceV4Accounts, AuthorizeBundleDisputeEvidenceV4Args,
    InstructionAccounts,
};
use pinocchio::{account_info::AccountInfo, instruction::AccountMeta, program_error::ProgramError};

pub struct AuthorizeBundleDisputeEvidenceV4InstructionAccounts<'a>(
    AuthorizeBundleDisputeEvidenceV4Accounts<'a, AccountInfo>,
);

impl<'a> TryFrom<&'a [AccountInfo]> for AuthorizeBundleDisputeEvidenceV4InstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        let accounts = AuthorizeBundleDisputeEvidenceV4Accounts::try_from(accounts)
            .map_err(to_program_error)?;
        if !accounts.submitter.is_signer() {
            return Err(ProgramError::MissingRequiredSignature);
        }
        if !accounts.bundle_escrow.is_owned_by(&ambient_auction_api::ID) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        super::validate_mutable_auction_state_account(accounts.bundle_verification_dispute)?;
        crate::pda::validate_initialized_dispute_account(
            accounts.bundle_verification_dispute,
            Some(accounts.bundle_escrow.key()),
        )?;
        if accounts.instructions_sysvar.key() != &crate::INSTRUCTIONS_SYSVAR_ID {
            return Err(ProgramError::UnsupportedSysvar);
        }
        Ok(Self(accounts))
    }
}

impl<'a> AuctionInstructionAccounts<'a>
    for AuthorizeBundleDisputeEvidenceV4InstructionAccounts<'a>
{
    type Inner = AuthorizeBundleDisputeEvidenceV4Accounts<'a, AccountInfo>;
    fn inner(&self) -> &Self::Inner {
        &self.0
    }
    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner().iter().map(AccountMeta::from)
    }
}

pub struct AuthorizeBundleDisputeEvidenceV4Instruction<'a> {
    pub accounts: AuthorizeBundleDisputeEvidenceV4InstructionAccounts<'a>,
    pub data: AuthorizeBundleDisputeEvidenceV4Args,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])>
    for AuthorizeBundleDisputeEvidenceV4Instruction<'a>
{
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
