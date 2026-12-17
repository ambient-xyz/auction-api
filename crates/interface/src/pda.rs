//! Canonical PDA verification with a single-syscall `create_program_address` fast-path
//! for initialized accounts storing their canonical bump, falling back to
//! `find_program_address` only when uninitialized.

use ambient_auction_api::error::AuctionError;
use ambient_auction_api::{
    BUNDLE_VERIFICATION_DISPUTE_V2_SEED, BundleVerificationDisputeV2, CONFIG_POLICY_V2_SEED,
    CONFIG_SEED, ConfigPolicyV2, ID, PUBKEY_BYTES,
};
use pinocchio::account_info::AccountInfo;
use pinocchio::program_error::ProgramError;

/// Derives a PDA from exact seeds (including bump) without iterating.
#[inline]
pub fn create_program_address(
    seeds: &[&[u8]],
    program_id: &[u8; PUBKEY_BYTES],
) -> Result<[u8; PUBKEY_BYTES], ProgramError> {
    #[cfg(target_os = "solana")]
    {
        pinocchio::pubkey::create_program_address(seeds, program_id)
            .map_err(|_| ProgramError::InvalidSeeds)
    }
    #[cfg(not(target_os = "solana"))]
    {
        solana_pubkey::Pubkey::create_program_address(
            seeds,
            &solana_pubkey::Pubkey::new_from_array(*program_id),
        )
        .map(|pubkey| pubkey.to_bytes())
        .map_err(|_| ProgramError::InvalidSeeds)
    }
}

/// Finds the canonical PDA and bump seed when no stored bump is available.
#[inline]
pub fn find_program_address(
    seeds: &[&[u8]],
    program_id: &[u8; PUBKEY_BYTES],
) -> ([u8; PUBKEY_BYTES], u8) {
    #[cfg(target_os = "solana")]
    {
        pinocchio::pubkey::find_program_address(seeds, program_id)
    }
    #[cfg(not(target_os = "solana"))]
    {
        let (pubkey, bump) = solana_pubkey::Pubkey::find_program_address(
            seeds,
            &solana_pubkey::Pubkey::new_from_array(*program_id),
        );
        (pubkey.to_bytes(), bump)
    }
}

#[inline]
pub fn dispute_round_seed(round_le_bytes: &[u8; 4]) -> &[u8] {
    if *round_le_bytes == [0; 4] {
        &[]
    } else {
        round_le_bytes
    }
}

/// Validates an initialized [`ConfigPolicyV2`] account at the instruction boundary:
/// - uses `create_program_address` with the stored canonical `bump` in 1 syscall when available,
///   falling back to `find_program_address` only when `bump == 0` or uninitialized,
/// - verifies `owner == ambient_auction_api::ID`, and
/// - verifies exact 1,568-byte [`ConfigPolicyV2::LEN`] data length.
pub fn validate_config_policy_v2(config_policy: &AccountInfo) -> Result<u8, ProgramError> {
    if config_policy.is_owned_by(&ID) {
        let data = config_policy.try_borrow_data()?;
        if data.len() == ConfigPolicyV2::LEN {
            let bump_u64 = u64::from_le_bytes([
                data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
            ]);
            if bump_u64 != 0 {
                let bump = u8::try_from(bump_u64).map_err(|_| ProgramError::InvalidSeeds)?;
                let bump_seed = [bump];
                let expected =
                    create_program_address(&[CONFIG_SEED, CONFIG_POLICY_V2_SEED, &bump_seed], &ID)?;
                if config_policy.key() != &expected {
                    return Err(ProgramError::InvalidSeeds);
                }
                return Ok(bump);
            }

            let (expected, bump) = find_program_address(&[CONFIG_SEED, CONFIG_POLICY_V2_SEED], &ID);
            if config_policy.key() != &expected {
                return Err(ProgramError::InvalidSeeds);
            }
            return Ok(bump);
        }
    }

    let (expected, _) = find_program_address(&[CONFIG_SEED, CONFIG_POLICY_V2_SEED], &ID);
    if config_policy.key() != &expected {
        return Err(ProgramError::InvalidSeeds);
    }
    if !config_policy.is_owned_by(&ID) {
        return Err(ProgramError::Custom(
            AuctionError::IllegalConfigPolicyV2Owner.code(),
        ));
    }
    Err(ProgramError::Custom(
        AuctionError::InvalidConfigPolicyV2Data.code(),
    ))
}

/// Validates a [`BundleVerificationDisputeV2`] PDA using its stored canonical `bump` when
/// initialized, falling back to `find_program_address` when uninitialized.
pub fn validate_bundle_verification_dispute_v2_pda(
    bundle_escrow: &[u8; PUBKEY_BYTES],
    dispute_account: &AccountInfo,
    round: u32,
) -> Result<u8, ProgramError> {
    if dispute_account.is_owned_by(&ID) {
        let data = dispute_account.try_borrow_data()?;
        if let Some(dispute) = BundleVerificationDisputeV2::from_bytes(&data)
            && dispute.bump != 0
        {
            let round_bytes = round.to_le_bytes();
            let bump_seed = [dispute.bump];
            let expected = create_program_address(
                &[
                    BUNDLE_VERIFICATION_DISPUTE_V2_SEED,
                    bundle_escrow,
                    dispute_round_seed(&round_bytes),
                    &bump_seed,
                ],
                &ID,
            )?;
            if dispute_account.key() != &expected {
                return Err(ProgramError::InvalidSeeds);
            }
            return Ok(dispute.bump);
        }
    }

    let round_bytes = round.to_le_bytes();
    let (expected, bump) = find_program_address(
        &[
            BUNDLE_VERIFICATION_DISPUTE_V2_SEED,
            bundle_escrow,
            dispute_round_seed(&round_bytes),
        ],
        &ID,
    );
    if dispute_account.key() != &expected {
        return Err(ProgramError::InvalidSeeds);
    }
    Ok(bump)
}

/// Validates an already-initialized [`BundleVerificationDisputeV2`] account, verifying
/// ownership by [`ambient_auction_api::ID`] as well as its stored `bundle_escrow`,
/// `dispute_round`, and canonical `bump`.
pub fn validate_initialized_dispute_account(
    dispute_account: &AccountInfo,
    expected_escrow: Option<&[u8; PUBKEY_BYTES]>,
) -> Result<u8, ProgramError> {
    if !dispute_account.is_owned_by(&ID) {
        return Err(ProgramError::InvalidAccountOwner);
    }
    let data = dispute_account.try_borrow_data()?;
    let dispute = BundleVerificationDisputeV2::from_bytes(&data).ok_or_else(|| {
        ProgramError::Custom(AuctionError::InvalidBundleVerificationDisputeV2State.code())
    })?;
    let stored_escrow = dispute.bundle_escrow.inner();
    if let Some(expected_escrow) = expected_escrow
        && &stored_escrow != expected_escrow
    {
        return Err(ProgramError::Custom(
            AuctionError::InvalidBundleVerificationDisputeV2State.code(),
        ));
    }
    let round = dispute
        .evidence()
        .map(|evidence| evidence.dispute_round())
        .unwrap_or(0);
    let round_bytes = round.to_le_bytes();
    if dispute.bump != 0 {
        let bump_seed = [dispute.bump];
        let expected = create_program_address(
            &[
                BUNDLE_VERIFICATION_DISPUTE_V2_SEED,
                &stored_escrow,
                dispute_round_seed(&round_bytes),
                &bump_seed,
            ],
            &ID,
        )?;
        if dispute_account.key() != &expected {
            return Err(ProgramError::InvalidSeeds);
        }
        return Ok(dispute.bump);
    }

    let (expected, bump) = find_program_address(
        &[
            BUNDLE_VERIFICATION_DISPUTE_V2_SEED,
            &stored_escrow,
            dispute_round_seed(&round_bytes),
        ],
        &ID,
    );
    if dispute_account.key() != &expected {
        return Err(ProgramError::InvalidSeeds);
    }
    Ok(bump)
}
