use crate::instructions::{AuctionInstructionAccounts, to_program_error};
use ambient_auction_api::{
    InstructionAccounts, SelectBundleVerifiersV2Accounts, SelectBundleVerifiersV2Args,
};
use pinocchio::account_info::AccountInfo;
use pinocchio::instruction::AccountMeta;
use pinocchio::program_error::ProgramError;

#[repr(transparent)]
pub struct SelectBundleVerifiersV2InstructionAccounts<'a>(
    SelectBundleVerifiersV2Accounts<'a, AccountInfo>,
);

impl<'a> TryFrom<&'a [AccountInfo]> for SelectBundleVerifiersV2InstructionAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountInfo]) -> Result<Self, Self::Error> {
        let account_infos =
            SelectBundleVerifiersV2Accounts::try_from(accounts).map_err(to_program_error)?;

        if !account_infos.bundle_escrow.is_writable() {
            return Err(ProgramError::InvalidArgument);
        }
        if !account_infos
            .bundle_escrow
            .is_owned_by(&ambient_auction_api::ID)
        {
            return Err(ProgramError::InvalidAccountOwner);
        }

        super::validate_current_bundle_escrow(account_infos.bundle_escrow)?;
        let is_disputed = {
            let escrow_data = account_infos.bundle_escrow.try_borrow_data()?;
            let escrow =
                ambient_auction_api::BundleEscrowV2::from_bytes(&escrow_data).ok_or_else(|| {
                    to_program_error(
                        ambient_auction_api::error::AuctionError::InvalidBundleEscrowV2State,
                    )
                })?;
            escrow.status == ambient_auction_api::BundleEscrowV2Status::Disputed
        };

        if let Some(selection_account) = account_infos.selection_account {
            if !selection_account.is_writable() {
                return Err(ProgramError::InvalidArgument);
            }
            if is_disputed || account_infos.bond_refund_recipient.is_some() {
                super::validate_mutable_auction_state_account(selection_account)?;
                crate::pda::validate_initialized_dispute_account(
                    selection_account,
                    Some(account_infos.bundle_escrow.key()),
                )?;
            }
        }
        if let Some(bond_refund_recipient) = account_infos.bond_refund_recipient {
            if !bond_refund_recipient.is_writable() {
                return Err(ProgramError::InvalidArgument);
            }
        }

        super::validate_verifier_selection_accounts(
            account_infos.auction_verifiers,
            account_infos.slot_hashes,
        )?;

        Ok(Self(account_infos))
    }
}

impl<'a> AuctionInstructionAccounts<'a> for SelectBundleVerifiersV2InstructionAccounts<'a> {
    type Inner = SelectBundleVerifiersV2Accounts<'a, AccountInfo>;

    fn inner(&self) -> &Self::Inner {
        &self.0
    }

    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>> {
        self.inner().iter().map(AccountMeta::from)
    }
}

pub struct SelectBundleVerifiersV2Instruction<'a> {
    pub accounts: SelectBundleVerifiersV2InstructionAccounts<'a>,
    pub data: SelectBundleVerifiersV2Args,
}

impl<'a> TryFrom<(&'a [AccountInfo], &'a [u8])> for SelectBundleVerifiersV2Instruction<'a> {
    type Error = ProgramError;

    fn try_from(value: (&'a [AccountInfo], &'a [u8])) -> Result<Self, Self::Error> {
        let (accounts, data) = value;

        Ok(Self {
            accounts: SelectBundleVerifiersV2InstructionAccounts::try_from(accounts)?,
            data: SelectBundleVerifiersV2Args::try_from(data)
                .map_err(|_| ProgramError::InvalidInstructionData)?,
        })
    }
}
