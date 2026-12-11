use crate::instructions::{AuctionInstructionAccounts, to_program_error};
use ambient_auction_api::{
    InstructionAccounts, OpenBundleEscrowV2Accounts, OpenBundleEscrowV2Args, error::AuctionError,
};
use pinocchio::account_info::AccountInfo;
use pinocchio::instruction::AccountMeta;
use pinocchio::program_error::ProgramError;

pub struct OpenBundleEscrowV2InstructionAccounts<'a> {
    accounts: OpenBundleEscrowV2Accounts<'a, AccountInfo>,
    refund_recipient: Option<&'a AccountInfo>,
}

impl<'a> TryFrom<&'a [AccountInfo]> for OpenBundleEscrowV2InstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        let account_infos =
            OpenBundleEscrowV2Accounts::try_from(accounts).map_err(to_program_error)?;

        if !account_infos.payer.is_signer() {
            return Err(ProgramError::MissingRequiredSignature);
        }

        if !account_infos.payer.is_writable() || !account_infos.bundle_escrow.is_writable() {
            return Err(ProgramError::InvalidArgument);
        }

        if account_infos.system_program.key() != &crate::SYSTEM_PROGRAM_ID {
            return Err(ProgramError::IncorrectProgramId);
        }

        super::validate_config_policy_owner(account_infos.config_policy)?;

        Ok(Self {
            accounts: account_infos,
            refund_recipient: None,
        })
    }
}

impl<'a> AuctionInstructionAccounts<'a> for OpenBundleEscrowV2InstructionAccounts<'a> {
    type Inner = OpenBundleEscrowV2Accounts<'a, AccountInfo>;

    fn inner(&self) -> &Self::Inner {
        &self.accounts
    }

    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner()
            .iter()
            .chain(self.refund_recipient)
            .map(AccountMeta::from)
    }
}

pub struct OpenBundleEscrowV2Instruction<'a> {
    pub accounts: OpenBundleEscrowV2InstructionAccounts<'a>,
    pub data: OpenBundleEscrowV2Args,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for OpenBundleEscrowV2Instruction<'a> {
    type Error = ProgramError;

    fn try_from(value: (&'a [AccountInfo], &'a [u8])) -> Result<Self, Self::Error> {
        let (accounts, data) = value;

        Ok(Self {
            accounts: OpenBundleEscrowV2InstructionAccounts::try_from(accounts)?,
            data: OpenBundleEscrowV2Args::try_from(data)
                .map_err(|_| ProgramError::InvalidInstructionData)?,
        })
    }
}

pub struct OpenBundleEscrowV4Instruction<'a> {
    pub accounts: OpenBundleEscrowV2InstructionAccounts<'a>,
    pub data: ambient_auction_api::OpenBundleEscrowV4Args,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for OpenBundleEscrowV4Instruction<'a> {
    type Error = ProgramError;

    fn try_from(value: (&'a [AccountInfo], &'a [u8])) -> Result<Self, Self::Error> {
        let (accounts, data) = value;

        Ok(Self {
            accounts: OpenBundleEscrowV2InstructionAccounts::try_from(accounts)?,
            data: ambient_auction_api::OpenBundleEscrowV4Args::try_from(data)
                .map_err(|_| ProgramError::InvalidInstructionData)?,
        })
    }
}

pub struct OpenPricedBundleEscrowV4Instruction<'a> {
    pub accounts: OpenBundleEscrowV2InstructionAccounts<'a>,
    pub data: ambient_auction_api::OpenPricedBundleEscrowV4Args,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for OpenPricedBundleEscrowV4Instruction<'a> {
    type Error = ProgramError;

    fn try_from(value: (&'a [AccountInfo], &'a [u8])) -> Result<Self, Self::Error> {
        let (infos, data) = value;
        let mut accounts = OpenBundleEscrowV2InstructionAccounts::try_from(infos)?;
        let data = ambient_auction_api::OpenPricedBundleEscrowV4Args::try_from(data)
            .map_err(|_| ProgramError::InvalidInstructionData)?;
        let payer = accounts.inner().payer;
        let refund = if payer.key() == &data.requester_refund_recipient {
            payer
        } else {
            let refund = infos.get(4).ok_or(ProgramError::NotEnoughAccountKeys)?;
            accounts.refund_recipient = Some(refund);
            refund
        };
        if refund.key() != &data.requester_refund_recipient || refund.executable() {
            return Err(to_program_error(AuctionError::InvalidRefundRecipient));
        }
        Ok(Self { accounts, data })
    }
}

pub struct OpenSmallBundleEscrowV4Instruction<'a> {
    pub accounts: OpenBundleEscrowV2InstructionAccounts<'a>,
    pub data: ambient_auction_api::OpenSmallBundleEscrowV4Args,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for OpenSmallBundleEscrowV4Instruction<'a> {
    type Error = ProgramError;

    fn try_from(value: (&'a [AccountInfo], &'a [u8])) -> Result<Self, Self::Error> {
        let (accounts, data) = value;

        Ok(Self {
            accounts: OpenBundleEscrowV2InstructionAccounts::try_from(accounts)?,
            data: ambient_auction_api::OpenSmallBundleEscrowV4Args::try_from(data)
                .map_err(|_| ProgramError::InvalidInstructionData)?,
        })
    }
}
