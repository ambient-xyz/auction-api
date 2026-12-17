use ambient_auction_v2_idl_smoke::accounts::ReplayAnchorV1;
use solana_address::Address;

#[test]
fn replay_anchor_matches_the_miner_engine_and_latest_record() {
    let miner = Address::new_from_array([0x44; 32]);
    let (address, bump) = ReplayAnchorV1::find_pda(&miner, [0x33; 32]);
    assert_eq!(
        address.to_string(),
        "EZgUZ9UmHJo1MzABTrL3DSPvXiJ1HSbD7eNF6MP5kKYK"
    );
    assert_eq!(bump, 255);
    let mut bytes = [0u8; 480];
    bytes[..2].copy_from_slice(&[11, 1]);
    bytes[8..40].fill(0x44);
    bytes[40..72].fill(0x33);
    bytes[80] = 1;
    bytes[96] = 5;
    bytes[104] = 105;
    assert_eq!(ReplayAnchorV1::LEN, bytes.len());
    let anchor = ReplayAnchorV1::from_bytes(&bytes).unwrap();
    assert_eq!(anchor.miner_node, miner);
    assert_eq!(anchor.anchor_count, 1);
    assert_eq!(anchor.recent[0].span_id, 5);
    assert_eq!(anchor.recent[0].slot, 105);
}
