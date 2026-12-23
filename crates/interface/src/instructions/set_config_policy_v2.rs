use crate::instructions::{
    AuctionInstructionAccounts, to_program_error, validate_config_policy_owner,
};
use ambient_auction_api::{
    ConfigPolicyV2PatchKind, InstructionAccounts, SetConfigPolicySmallV3Args,
    SetConfigPolicyV2Accounts, SetConfigPolicyV2Args,
};
use pinocchio::account_info::AccountInfo;
use pinocchio::instruction::AccountMeta;
use pinocchio::program_error::ProgramError;

pub struct SetConfigPolicyV2InstructionAccounts<'a> {
    inner: SetConfigPolicyV2Accounts<'a, AccountInfo>,
    mint: Option<&'a AccountInfo>,
}

impl<'a> SetConfigPolicyV2InstructionAccounts<'a> {
    pub fn mint(&self) -> Option<&'a AccountInfo> {
        self.mint
    }
}

impl<'a> TryFrom<&'a [AccountInfo]> for SetConfigPolicyV2InstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        if accounts.len() > 3 {
            return Err(ProgramError::InvalidArgument);
        }
        let account_infos =
            SetConfigPolicyV2Accounts::try_from(accounts).map_err(to_program_error)?;

        if !account_infos.authority.is_signer() {
            return Err(ProgramError::MissingRequiredSignature);
        }

        validate_config_policy_owner(account_infos.config_policy)?;

        if !account_infos.config_policy.is_writable() || account_infos.config_policy.executable() {
            return Err(ProgramError::InvalidArgument);
        }

        let mint = accounts.get(2);
        if let Some(mint) = mint
            && mint.executable()
        {
            return Err(ProgramError::InvalidArgument);
        }

        Ok(Self {
            inner: account_infos,
            mint,
        })
    }
}

impl<'a> AuctionInstructionAccounts<'a> for SetConfigPolicyV2InstructionAccounts<'a> {
    type Inner = SetConfigPolicyV2Accounts<'a, AccountInfo>;

    fn inner(&self) -> &Self::Inner {
        &self.inner
    }

    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner().iter().chain(self.mint).map(AccountMeta::from)
    }
}

pub struct SetConfigPolicyV2Instruction<'a> {
    pub accounts: SetConfigPolicyV2InstructionAccounts<'a>,
    pub data: SetConfigPolicyV2Args,
    pub small_credit_enabled: Option<u8>,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for SetConfigPolicyV2Instruction<'a> {
    type Error = ProgramError;

    fn try_from(value: (&'a [AccountInfo], &'a [u8])) -> Result<Self, Self::Error> {
        let (accounts, data) = value;

        let (data, small_credit_enabled) =
            if data.len() == std::mem::size_of::<SetConfigPolicySmallV3Args>() {
                let args = SetConfigPolicySmallV3Args::try_from(data)
                    .map_err(|_| ProgramError::InvalidInstructionData)?;
                if matches!(
                    args.patch_kind,
                    ConfigPolicyV2PatchKind::DISPUTE_SETTINGS
                        | ConfigPolicyV2PatchKind::PAID_DISPUTE_BOND_RATE
                ) {
                    return Err(ProgramError::InvalidInstructionData);
                }
                (
                    SetConfigPolicyV2Args {
                        patch_kind: args.patch_kind,
                        authority_kind: args.authority_kind,
                        authority_index: args.authority_index,
                        v2_verifiers_per_auction: args.v2_verifiers_per_auction,
                        v2_verifier_quorum: args.v2_verifier_quorum,
                        _reserved0: [0; 3],
                        tier: args.tier,
                        policy_flags: args.policy_flags,
                        max_auction_credits_per_update: args.max_auction_credits_per_update,
                        missed_verification_dispute_window_slots: 0,
                        dispute_verification_window_slots: 0,
                        paid_verification_dispute_window_slots: 0,
                        paid_verification_dispute_bond_lamports: 0,
                        authority: args.authority,
                        tier_config: args.tier_config,
                    },
                    Some(args.small_credit_enabled),
                )
            } else {
                let args = SetConfigPolicyV2Args::try_from(data)
                    .map_err(|_| ProgramError::InvalidInstructionData)?;
                if matches!(
                    args.patch_kind,
                    ConfigPolicyV2PatchKind::SMALL_CREDIT_SETTINGS
                        | ConfigPolicyV2PatchKind::SMALL_CREDIT_SLASH_AUTHORITY
                ) {
                    return Err(ProgramError::InvalidInstructionData);
                }
                (args, None)
            };
        Ok(Self {
            accounts: SetConfigPolicyV2InstructionAccounts::try_from(accounts)?,
            data,
            small_credit_enabled,
        })
    }
}
