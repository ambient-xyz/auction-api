mod authorize_bundle_dispute_evidence_v4;
mod claim_bundle_refund;
mod claim_dispute_bond;
mod claim_flux_earnings;
mod claim_small_credits_v4;
mod claim_verifier_lstake_v2;
mod claim_winner_lstake_v2;
mod close_bundle_verifier_page_v4;
mod commit_auction_settlement_v2;
mod commit_auction_settlement_v3;
mod commit_small_auction_settlement_v4;
mod dispute_bundle_verification_v2;
mod expire_bundle_escrow_v2;
mod finalize_bundle_verification_v2;
mod init_bundle_verifier_page_v2;
mod init_config_policy_v2;
mod open_bundle_escrow_v2;
mod post_bundle_pricing;
mod post_bundle_result_v2;
mod seal_bundle_pricing;
mod select_bundle_verifiers_v2;
mod set_config_policy_v2;
mod slash_small_credits;
mod withdraw_flux_earnings;

pub use authorize_bundle_dispute_evidence_v4::*;
pub use claim_bundle_refund::*;
pub use claim_dispute_bond::*;
pub use claim_flux_earnings::*;
pub use claim_small_credits_v4::*;
pub use claim_verifier_lstake_v2::*;
pub use claim_winner_lstake_v2::*;
pub use close_bundle_verifier_page_v4::*;
pub use commit_auction_settlement_v2::*;
pub use commit_auction_settlement_v3::*;
pub use commit_small_auction_settlement_v4::*;
pub use dispute_bundle_verification_v2::*;
pub use expire_bundle_escrow_v2::*;
pub use finalize_bundle_verification_v2::*;
pub use init_bundle_verifier_page_v2::*;
pub use init_config_policy_v2::*;
pub use open_bundle_escrow_v2::*;
pub use post_bundle_pricing::*;
pub use post_bundle_result_v2::*;
pub use seal_bundle_pricing::*;
pub use select_bundle_verifiers_v2::*;
pub use set_config_policy_v2::*;
pub use slash_small_credits::*;
pub use withdraw_flux_earnings::*;

use ambient_auction_api::error::AuctionError;
use ambient_auction_api::{InstructionAccounts, InstructionData};
use pinocchio::ProgramResult;
use pinocchio::account_info::AccountInfo;
use pinocchio::instruction::AccountMeta;
use pinocchio::program_error::ProgramError;

pub trait ProcessInstruction<'a>: TryFrom<(&'a [AccountInfo], &'a [u8])> {
    type Accounts: AuctionInstructionAccounts<'a>;
    type Data: InstructionData<'a>;
    fn accounts(&self) -> &Self::Accounts;
    fn data(&self) -> Self::Data;
    fn process(&self) -> ProgramResult;
    fn validate(&self) -> ProgramResult;
}

pub trait AuctionInstructionAccounts<'a>: TryFrom<&'a [AccountInfo]> {
    type Inner: InstructionAccounts<'a, AccountInfo>;
    fn inner(&self) -> &Self::Inner;
    fn to_account_metas(&'a self) -> impl Iterator<Item = AccountMeta<'a>>;
}

fn to_program_error(e: AuctionError) -> ProgramError {
    ProgramError::Custom(e.code())
}

fn validate_verifier_selection_accounts(
    auction_verifiers: &AccountInfo,
    slot_hashes: &AccountInfo,
) -> Result<(), ProgramError> {
    for (account, expected_key) in [
        (
            auction_verifiers,
            &ambient_auction_api::AUCTION_VERIFIERS_HISTORY_ID,
        ),
        (slot_hashes, &crate::SLOT_HASHES_SYSVAR_ID),
    ] {
        validate_selection_sysvar(account, expected_key)?;
    }
    Ok(())
}

fn validate_selection_sysvar(
    account: &AccountInfo,
    expected_key: &[u8; 32],
) -> Result<(), ProgramError> {
    if account.key() != expected_key || account.is_writable() || account.is_signer() {
        return Err(ProgramError::InvalidArgument);
    }
    if !account.is_owned_by(&crate::SYSVAR_OWNER_ID) {
        return Err(ProgramError::InvalidAccountOwner);
    }
    Ok(())
}

fn validate_config_policy_owner(config_policy: &AccountInfo) -> Result<(), ProgramError> {
    crate::pda::validate_config_policy_v2(config_policy).map(|_| ())
}

fn validate_mutable_auction_state_account(account: &AccountInfo) -> Result<(), ProgramError> {
    if !account.is_owned_by(&ambient_auction_api::ID) {
        return Err(ProgramError::InvalidAccountOwner);
    }
    if !account.is_writable() || account.executable() {
        return Err(ProgramError::InvalidArgument);
    }
    Ok(())
}

fn validate_current_bundle_escrow_state(
    state: &ambient_auction_api::BundleEscrowV2Ref<'_>,
    require_pricing: bool,
) -> Result<(), ProgramError> {
    let lifecycle = state
        .lifecycle()
        .ok_or_else(|| to_program_error(AuctionError::InvalidAccountLayoutVersion))?;
    let small = state.reward_tier == u64::from(ambient_auction_api::RequestTier::Small);
    if (small && lifecycle.small_credit_mint == ambient_auction_api::Pubkey::default())
        || (!small
            && (lifecycle.small_credit_mint != ambient_auction_api::Pubkey::default()
                || lifecycle.small_credit_amount != 0))
    {
        return Err(to_program_error(AuctionError::InvalidBundleEscrowV2State));
    }
    if !(1..=ambient_auction_api::MAX_BUNDLE_VERIFIER_PAGES)
        .contains(&lifecycle.expected_page_count)
    {
        return Err(to_program_error(AuctionError::InvalidVerifierPageV2Input));
    }

    if require_pricing && state.pricing().is_none() {
        return Err(to_program_error(AuctionError::InvalidAccountLayoutVersion));
    }

    Ok(())
}

fn validate_bundle_escrow(
    account: &AccountInfo,
    require_pricing: bool,
) -> Result<(), ProgramError> {
    validate_mutable_auction_state_account(account)?;
    let data = account.try_borrow_data()?;
    let state = ambient_auction_api::BundleEscrowV2::from_bytes(&data)
        .ok_or_else(|| to_program_error(AuctionError::InvalidBundleEscrowV2State))?;
    validate_current_bundle_escrow_state(&state, require_pricing)
}

fn validate_current_bundle_escrow(account: &AccountInfo) -> Result<(), ProgramError> {
    validate_bundle_escrow(account, false)
}

fn validate_readonly_current_bundle_escrow(account: &AccountInfo) -> Result<(), ProgramError> {
    if !account.is_owned_by(&ambient_auction_api::ID) {
        return Err(ProgramError::InvalidAccountOwner);
    }
    let data = account.try_borrow_data()?;
    let state = ambient_auction_api::BundleEscrowV2::from_bytes(&data)
        .ok_or_else(|| to_program_error(AuctionError::InvalidBundleEscrowV2State))?;
    validate_current_bundle_escrow_state(&state, false)
}

fn validate_settlement_bundle_escrow(
    account: &AccountInfo,
    writable: bool,
) -> Result<(), ProgramError> {
    if writable {
        validate_mutable_auction_state_account(account)?;
    } else if !account.is_owned_by(&ambient_auction_api::ID) {
        return Err(ProgramError::InvalidAccountOwner);
    }
    let data = account.try_borrow_data()?;
    let state = ambient_auction_api::BundleEscrowV2::from_bytes(&data)
        .ok_or_else(|| to_program_error(AuctionError::InvalidBundleEscrowV2State))?;
    if state.layout().version == ambient_auction_api::AccountLayoutVersion::V3 {
        if state.reward_tier != u64::from(ambient_auction_api::RequestTier::Small)
            || state
                .small_v3()
                .is_none_or(|small| small.mint == ambient_auction_api::Pubkey::default())
            || state.escrow_lamports != 0
            || state.clearing_price_per_output_token != 0
        {
            return Err(to_program_error(AuctionError::InvalidBundleEscrowV2State));
        }
        return Ok(());
    }
    if !writable && (!account.is_writable() || account.executable()) {
        return Err(ProgramError::InvalidArgument);
    }
    validate_current_bundle_escrow_state(&state, false)
}

fn validate_pricing_bundle_escrow(account: &AccountInfo) -> Result<(), ProgramError> {
    validate_bundle_escrow(account, true)
}

fn validate_pricing_bundle_verifier_page_data(account: &AccountInfo) -> Result<(), ProgramError> {
    let data = account.try_borrow_data()?;
    let page = ambient_auction_api::BundleVerifierPageV2::from_bytes(&data)
        .ok_or_else(|| to_program_error(AuctionError::InvalidBundleVerifierPageV2State))?;

    if page.pricing().is_none() {
        return Err(to_program_error(AuctionError::InvalidAccountLayoutVersion));
    }

    Ok(())
}

fn validate_pricing_bundle_verifier_page(account: &AccountInfo) -> Result<(), ProgramError> {
    if !account.is_owned_by(&ambient_auction_api::ID) {
        return Err(ProgramError::InvalidAccountOwner);
    }

    validate_pricing_bundle_verifier_page_data(account)
}

fn validate_writable_pricing_bundle_verifier_page(
    account: &AccountInfo,
) -> Result<(), ProgramError> {
    validate_mutable_auction_state_account(account)?;

    validate_pricing_bundle_verifier_page_data(account)
}
