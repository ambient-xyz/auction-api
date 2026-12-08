use ambient_auction_v2_idl_smoke::instructions::ClaimVerifierLstakeV2Builder;
use solana_address::Address;
use solana_instruction::AccountMeta;

#[test]
fn verifier_claim_appends_writable_pages_in_order() {
    let [escrow, vote, authority, policy, first, second] =
        [1, 2, 3, 4, 5, 6].map(|byte| Address::new_from_array([byte; 32]));
    let pages = [
        AccountMeta::new(first, false),
        AccountMeta::new(second, false),
    ];
    let claim = ClaimVerifierLstakeV2Builder::new()
        .bundle_escrow(escrow)
        .verifier_vote_account(vote)
        .vote_authority(authority)
        .config_policy(policy)
        .add_remaining_accounts(&pages)
        .instruction();

    assert_eq!(claim.data, [17]);
    assert_eq!(claim.accounts[3], AccountMeta::new(authority, true));
    assert_eq!(&claim.accounts[5..], pages.as_slice());
}
