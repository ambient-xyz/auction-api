#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::wildcard_enum_match_arm
)]

use ambient_auction_api::ReplayClassRemovalV1;
use core::num::NonZeroU64;

const FIRST_REMOVAL: [u8; 16] = [14, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];

#[test]
fn initialized_counts_round_trip_at_any_byte_offset() {
    let first = ReplayClassRemovalV1::new(NonZeroU64::MIN);
    assert_eq!(first.to_bytes(), FIRST_REMOVAL);
    for count in [1, 2, 256, 1 << 32, 1 << 63, u64::MAX] {
        let account = ReplayClassRemovalV1::new(NonZeroU64::new(count).unwrap());
        let mut buffer = [0; 23];
        for offset in 0..8 {
            let bytes = &mut buffer[offset..offset + ReplayClassRemovalV1::LEN];
            bytes.copy_from_slice(&account.to_bytes());
            assert_eq!(ReplayClassRemovalV1::from_bytes(bytes), Some(account));
            assert_eq!(&bytes[8..], &count.to_le_bytes());
        }
    }
}

#[test]
fn rejects_invalid_lengths_headers_and_stored_zero() {
    for len in 0..FIRST_REMOVAL.len() {
        assert!(ReplayClassRemovalV1::from_bytes(&FIRST_REMOVAL[..len]).is_none());
    }
    let mut extended = FIRST_REMOVAL.to_vec();
    extended.push(0);
    assert!(ReplayClassRemovalV1::from_bytes(&extended).is_none());

    for offset in 0..8 {
        for byte in 0..=u8::MAX {
            let mut bytes = FIRST_REMOVAL;
            bytes[offset] = byte;
            assert_eq!(
                ReplayClassRemovalV1::from_bytes(&bytes).is_some(),
                bytes == FIRST_REMOVAL
            );
        }
    }
    let mut zero = FIRST_REMOVAL;
    zero[8..].fill(0);
    assert!(ReplayClassRemovalV1::from_bytes(&zero).is_none());
}
