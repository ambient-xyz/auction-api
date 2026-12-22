use ambient_auction_v2_idl_smoke::accounts::ReplayClassRemovalV1;
use solana_address::Address;

#[test]
fn removal_address_and_count_match_the_published_layout() {
    let node = Address::new_from_array([0x44; 32]);
    let (address, bump) = ReplayClassRemovalV1::find_pda([0x33; 32], &node);
    assert_eq!(
        address.to_string(),
        "5g5cyUUgAXdtKzYGMPETWJQBshJAE5Xu4RbejkNyEtq9"
    );
    assert_eq!(bump, 255);

    let bytes = [14, 1, 0, 0, 0, 0, 0, 0, 8, 7, 6, 5, 4, 3, 2, 1];
    assert_eq!(ReplayClassRemovalV1::LEN, bytes.len());
    let account = ReplayClassRemovalV1::from_bytes(&bytes).unwrap();
    assert_eq!(account.removal_seq, 0x0102_0304_0506_0708);
}
