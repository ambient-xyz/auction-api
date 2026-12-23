#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::wildcard_enum_match_arm
)]

use ambient_auction_api::RequestTier;
use bytemuck::{
    bytes_of,
    checked::{try_from_bytes, try_pod_read_unaligned, CheckedCastError},
    CheckedBitPattern,
};
use std::{any::TypeId, fs, path::Path};

fn collect_rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).expect("read directory") {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn request_tier_rejects_invalid_discriminants_via_checked_bit_pattern() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut rs_files = Vec::new();
    collect_rs_files(&manifest_dir.join("src"), &mut rs_files);
    let crates_dir = manifest_dir.join("crates");
    if crates_dir.is_dir() {
        collect_rs_files(&crates_dir, &mut rs_files);
    }
    let mut unsound_pod_files = Vec::new();
    for path in rs_files {
        let contents = fs::read_to_string(&path).expect("read rust source");
        if contents.contains("unsafe impl Pod") {
            unsound_pod_files.push(
                path.strip_prefix(manifest_dir)
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
            );
        }
    }
    assert!(
        unsound_pod_files.is_empty(),
        "workspace still contains unsound `unsafe impl Pod` in: {unsound_pod_files:?}"
    );

    assert_eq!(
        TypeId::of::<<RequestTier as CheckedBitPattern>::Bits>(),
        TypeId::of::<u64>(),
        "RequestTier must validate raw u64 bits via CheckedBitPattern instead of AnyBitPattern/Pod"
    );

    for tier in RequestTier::ALL {
        let raw = u64::from(tier);
        assert_eq!(try_from_bytes::<RequestTier>(bytes_of(&raw)), Ok(&tier));
        assert_eq!(
            try_pod_read_unaligned::<RequestTier>(&raw.to_le_bytes()),
            Ok(tier)
        );
    }

    for invalid in [5_u64, 99_u64, u64::MAX] {
        assert_eq!(
            try_from_bytes::<RequestTier>(bytes_of(&invalid)),
            Err(CheckedCastError::InvalidBitPattern),
            "expected CheckedBitPattern rejection for discriminant {invalid}"
        );
        assert_eq!(
            try_pod_read_unaligned::<RequestTier>(&invalid.to_le_bytes()),
            Err(CheckedCastError::InvalidBitPattern),
            "expected unaligned CheckedBitPattern rejection for discriminant {invalid}"
        );
        assert_eq!(
            RequestTier::try_from_bytes(&invalid.to_le_bytes()),
            Err(ambient_auction_api::error::AuctionError::InvalidOpenBundleEscrowV2Args)
        );
    }

    let mut open_v4 = ambient_auction_api::OpenBundleEscrowV4Args {
        reward_tier: 99,
        ..bytemuck::Zeroable::zeroed()
    };
    assert_eq!(
        open_v4.request_tier(),
        Err(ambient_auction_api::error::AuctionError::InvalidOpenBundleEscrowV2Args)
    );
    open_v4.reward_tier = u64::from(RequestTier::Pro);
    assert_eq!(open_v4.request_tier(), Ok(RequestTier::Pro));

    let mut escrow = ambient_auction_api::BundleEscrowV2 {
        reward_tier: u64::MAX,
        ..Default::default()
    };
    assert_eq!(
        escrow.request_tier(),
        Err(ambient_auction_api::error::AuctionError::InvalidBundleEscrowV2State)
    );
    escrow.reward_tier = u64::from(RequestTier::Large);
    assert_eq!(escrow.request_tier(), Ok(RequestTier::Large));

    assert_eq!(ambient_auction_api::AccountHeaderV1::LEN, 8);
    assert_eq!(ambient_auction_api::BundleEscrowV2::LEN_V4_ORIGINAL, 656);
    assert_eq!(ambient_auction_api::BundleEscrowV2::LEN_V4, 672);
    assert_eq!(ambient_auction_api::BundleVerificationDisputeV2::LEN, 192);
    assert_eq!(
        ambient_auction_api::BundleVerificationDisputeV2::LEN_V4,
        328
    );
    assert_eq!(ambient_auction_api::ConfigPolicyV2::LEN, 1_568);
}
