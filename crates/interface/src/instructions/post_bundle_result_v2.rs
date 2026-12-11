use crate::instructions::{AuctionInstructionAccounts, to_program_error};
use ambient_auction_api::{
    InstructionAccounts, PostBundleResultV2Accounts, PostBundleResultV2Args, PostBundleResultV3Args,
};
use pinocchio::account_info::AccountInfo;
use pinocchio::instruction::AccountMeta;
use pinocchio::program_error::ProgramError;

#[repr(transparent)]
pub struct PostBundleResultV2InstructionAccounts<'a>(PostBundleResultV2Accounts<'a, AccountInfo>);

impl<'a> TryFrom<&'a [AccountInfo]> for PostBundleResultV2InstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        let account_infos =
            PostBundleResultV2Accounts::try_from(accounts).map_err(to_program_error)?;

        if !account_infos.authority.is_signer() {
            return Err(ProgramError::MissingRequiredSignature);
        }

        if !account_infos
            .bundle_escrow
            .is_owned_by(&ambient_auction_api::ID)
        {
            return Err(ProgramError::InvalidAccountOwner);
        }

        super::validate_config_policy_owner(account_infos.config_policy)?;

        if let Some(bundle_verifier_page) = account_infos.bundle_verifier_page {
            if !bundle_verifier_page.is_writable() {
                return Err(ProgramError::InvalidArgument);
            }
            if !bundle_verifier_page.is_owned_by(&ambient_auction_api::ID) {
                return Err(ProgramError::InvalidAccountOwner);
            }
        }

        if let Some(dispute) = account_infos.bundle_verification_dispute {
            if !dispute.is_owned_by(&ambient_auction_api::ID) {
                return Err(ProgramError::InvalidAccountOwner);
            }
            crate::pda::validate_initialized_dispute_account(
                dispute,
                Some(account_infos.bundle_escrow.key()),
            )?;
        }

        super::validate_settlement_bundle_escrow(account_infos.bundle_escrow, true)?;

        Ok(Self(account_infos))
    }
}

impl<'a> AuctionInstructionAccounts<'a> for PostBundleResultV2InstructionAccounts<'a> {
    type Inner = PostBundleResultV2Accounts<'a, AccountInfo>;

    fn inner(&self) -> &Self::Inner {
        &self.0
    }

    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner().iter().map(AccountMeta::from)
    }
}

pub struct PostBundleResultV2Instruction<'a> {
    pub accounts: PostBundleResultV2InstructionAccounts<'a>,
    pub data: PostBundleResultV2Args,
    pub input_tokens: Option<[u64; ambient_auction_api::MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES]>,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for PostBundleResultV2Instruction<'a> {
    type Error = ProgramError;

    fn try_from(value: (&'a [AccountInfo], &'a [u8])) -> Result<Self, Self::Error> {
        let (accounts, data) = value;

        let accounts = PostBundleResultV2InstructionAccounts::try_from(accounts)?;
        let escrow_data = accounts.inner().bundle_escrow.try_borrow_data()?;
        let escrow = ambient_auction_api::BundleEscrowV2::from_bytes(&escrow_data)
            .ok_or(ProgramError::InvalidAccountData)?;
        let (data, input_tokens) =
            if escrow.reward_tier == ambient_auction_api::RequestTier::Small as u64 {
                let args = PostBundleResultV3Args::try_from(data)
                    .map_err(|_| ProgramError::InvalidInstructionData)?;
                (args.post, Some(args.input_tokens))
            } else {
                (
                    PostBundleResultV2Args::try_from(data)
                        .map_err(|_| ProgramError::InvalidInstructionData)?,
                    None,
                )
            };
        drop(escrow_data);
        Ok(Self {
            accounts,
            data,
            input_tokens,
        })
    }
}
