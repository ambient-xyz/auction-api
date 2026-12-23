#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::wildcard_enum_match_arm
)]

use ambient_auction_api::instruction::*;

#[test]
fn open_bundle_escrow_v2_account_keys_round_trip_and_order() {
    let keys = OpenBundleEscrowV2AccountKeys {
        payer: 1_u8,
        bundle_escrow: 2,
        config_policy: 3,
        system_program: 4,
    };

    assert_eq!(
        keys.as_accounts().iter_owned().collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(keys.as_accounts().to_account_keys(), keys);
}

#[test]
fn select_bundle_verifiers_v2_accounts_preserve_optional_refund_order() {
    let bundle_escrow = 1_u8;
    let auction_verifiers = 2_u8;
    let slot_hashes = 3_u8;
    let bundle_verification_dispute = 4_u8;
    let bond_refund_recipient = 5_u8;
    let initial = SelectBundleVerifiersV2Accounts {
        bundle_escrow: &bundle_escrow,
        auction_verifiers: &auction_verifiers,
        slot_hashes: &slot_hashes,
        selection_account: None,
        bond_refund_recipient: None,
    };
    let replacement = SelectBundleVerifiersV2Accounts {
        selection_account: Some(&bundle_verification_dispute),
        ..initial.clone()
    };
    let paid = SelectBundleVerifiersV2Accounts {
        bond_refund_recipient: Some(&bond_refund_recipient),
        ..replacement.clone()
    };

    assert_eq!(initial.iter_owned().collect::<Vec<_>>(), vec![1, 2, 3]);
    assert_eq!(
        replacement.iter_owned().collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(paid.iter_owned().collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
    assert_eq!(
        SelectBundleVerifiersV2Accounts::try_from(&[1_u8, 2, 3, 4, 5][..])
            .unwrap()
            .iter_owned()
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5]
    );
    assert_eq!(
        SelectBundleVerifiersV2Accounts::try_from(&[1_u8, 2, 3, 4][..])
            .unwrap()
            .iter_owned()
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(
        SelectBundleVerifiersV2Args {}.to_bytes(),
        vec![AuctionInstruction::SelectBundleVerifiersV2 as u8]
    );
}

#[test]
fn verifier_selection_rejects_missing_sysvars_and_surplus_optional_accounts() {
    use ambient_auction_api::error::AuctionError;

    let accounts = [1_u8, 2, 3, 4, 5, 6];
    for len in 0..3 {
        assert_eq!(
            SelectBundleVerifiersV2Accounts::try_from(&accounts[..len]).unwrap_err(),
            AuctionError::NotEnoughAccounts,
        );
    }
    assert!(SelectBundleVerifiersV2Accounts::try_from(&accounts[..3])
        .unwrap()
        .selection_account
        .is_none());
    assert_eq!(
        SelectBundleVerifiersV2Accounts::try_from(accounts.as_slice()).unwrap_err(),
        AuctionError::InvalidVerifierSelectionAccounts,
    );
}
