#![cfg(feature = "idl")]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::wildcard_enum_match_arm
)]

use ambient_auction_api::{
    AccountLayoutVersion::{V1, V2, V3, V4},
    ConfigPolicyV2, MinerFluxBalance, RawBundleEscrowV2Data as Escrow,
    RawBundleVerificationDisputeV2Data as Dispute, RawBundleVerifierPageV2Data as Page,
    ReplayAnchorV1, ReplayClassRemovalV1, LAMPORTS_PER_AMB, MICRO_LAMPORTS_PER_LAMPORT,
};
use serde_json::Value;

#[path = "support/idl.rs"]
mod idl_support;
use idl_support::{definition_size, field_offset, idls};

fn matching_accounts<'a>(codama: &'a Value, bytes: &[u8]) -> Vec<&'a str> {
    codama["program"]["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|account| {
            account["discriminators"]
                .as_array()
                .unwrap()
                .iter()
                .all(|rule| match rule["kind"].as_str().unwrap() {
                    "sizeDiscriminatorNode" => rule["size"] == bytes.len(),
                    "constantDiscriminatorNode" => {
                        let offset = rule["offset"].as_u64().unwrap() as usize;
                        bytes
                            .get(offset)
                            .is_some_and(|byte| rule["constant"]["value"]["number"] == *byte)
                    }
                    other => panic!("unexpected discriminator {other}"),
                })
        })
        .map(|account| account["name"].as_str().unwrap())
        .collect()
}

fn assert_layout(shank: &Value, codama: &Value, name: &str, bytes: &[u8]) {
    let native_name = name[..1].to_lowercase() + &name[1..];
    assert_eq!(matching_accounts(codama, bytes), [native_name.as_str()]);
    assert_eq!(definition_size(shank, name), bytes.len(), "{name}");
    let layout = &shank["metadata"]["accountLayouts"][&native_name];
    assert_eq!(layout["size"], bytes.len());
    if let Some(header) = layout["header"].as_array() {
        for (offset, byte) in header.iter().enumerate() {
            assert_eq!(*byte, bytes[offset]);
        }
    }
    assert!(matching_accounts(codama, &bytes[..bytes.len() - 1]).is_empty());
}

// The production reader borrows each extension directly from the account buffer.
fn assert_offset<T>(idl: &Value, name: &str, field: &str, bytes: &[u8], value: &T) {
    let offset = field_offset(idl, name, field);
    assert_eq!(
        bytes[offset..].as_ptr(),
        std::ptr::from_ref(value).cast::<u8>(),
        "{name}.{field}"
    );
}

#[test]
fn escrow_layouts_match_the_production_reader() {
    let (shank, codama) = idls();
    for (name, version, len) in [
        ("BundleEscrowV1", V1, Escrow::LEN_V1),
        ("BundleEscrowV2", V2, Escrow::LEN_V2),
        ("BundleEscrowV3", V3, Escrow::LEN_V3),
        ("BundleEscrowV4Original", V4, Escrow::LEN_V4_ORIGINAL),
        ("BundleEscrowV4", V4, Escrow::LEN_V4),
    ] {
        let mut storage = vec![0u64; len / 8];
        let bytes = bytemuck::cast_slice_mut(&mut storage);
        let escrow = Escrow {
            bundle_version: 42,
            ..Escrow::default()
        };
        assert!(escrow.write_bytes_with_layout(bytes, version));
        let view = Escrow::from_bytes(bytes).unwrap();
        assert_layout(&shank, &codama, name, bytes);
        assert_offset(&shank, name, "data", bytes, view.as_raw());
        if matches!(version, V2 | V4) {
            assert_offset(&shank, name, "reserved", bytes, view.reserved_v2().unwrap());
        }
        if version == V3 {
            assert_offset(&shank, name, "small", bytes, view.small_v3().unwrap());
        }
        if version == V4 {
            assert_offset(&shank, name, "lifecycle", bytes, view.lifecycle().unwrap());
            assert_offset(&shank, name, "pricing", bytes, view.pricing().unwrap());
        }
        if len == Escrow::LEN_V4 {
            assert_offset(&shank, name, "fluxAward", bytes, view.flux_award().unwrap());
        } else {
            assert!(view.flux_award().is_none());
        }
        bytes[1] = 0;
        assert!(Escrow::from_bytes(bytes).is_none());
        assert!(matching_accounts(&codama, bytes).is_empty());
    }
}

#[test]
fn verifier_page_layouts_match_the_production_reader() {
    let (shank, codama) = idls();
    for (name, version, len) in [
        ("BundleVerifierPageV1", V1, Page::LEN_V1),
        ("BundleVerifierPageV2", V2, Page::LEN_V2),
        ("BundleVerifierPageV3", V3, Page::LEN_V3),
        ("BundleVerifierPageV4Original", V4, Page::LEN_V4_ORIGINAL),
        ("BundleVerifierPageV4", V4, Page::LEN_V4),
    ] {
        let mut storage = vec![0u64; len / 8];
        let bytes = bytemuck::cast_slice_mut(&mut storage);
        let page = Page {
            page_index: 2,
            ..Page::default()
        };
        assert!(page.write_bytes_with_layout(bytes, version));
        let view = Page::from_bytes(bytes).unwrap();
        assert_layout(&shank, &codama, name, bytes);
        assert_offset(&shank, name, "data", bytes, view.as_raw());
        if version == V2 {
            assert!(view.has_canonical_v2_tail());
            assert_eq!(field_offset(&shank, name, "reserved"), Page::LEN_V1);
        }
        if version == V3 {
            assert_offset(&shank, name, "small", bytes, view.small_v3().unwrap());
        }
        if version == V4 {
            assert_offset(&shank, name, "lifecycle", bytes, view.lifecycle().unwrap());
            assert_offset(&shank, name, "pricing", bytes, view.pricing().unwrap());
        }
        if len == Page::LEN_V4 {
            assert_offset(
                &shank,
                name,
                "fluxPricing",
                bytes,
                view.flux_pricing().unwrap(),
            );
        } else {
            assert!(view.flux_pricing().is_none());
        }
        bytes[1] = 0;
        assert!(Page::from_bytes(bytes).is_none());
        assert!(matching_accounts(&codama, bytes).is_empty());
    }
}

#[test]
fn dispute_layouts_match_the_production_reader() {
    let (shank, codama) = idls();
    for (name, version, len) in [
        ("BundleVerificationDisputeV2", V1, Dispute::LEN),
        ("BundleVerificationDisputeV4", V4, Dispute::LEN_V4),
    ] {
        let mut storage = vec![0u64; len / 8];
        let bytes = bytemuck::cast_slice_mut(&mut storage);
        assert!(Dispute::default().write_bytes_with_layout(bytes, version));
        let view = Dispute::from_bytes(bytes).unwrap();
        assert_layout(&shank, &codama, name, bytes);
        assert_offset(&shank, name, "data", bytes, view.as_raw());
        if version == V4 {
            assert_offset(&shank, name, "evidence", bytes, view.evidence().unwrap());
        }
        bytes[1] = V2 as u8;
        assert!(Dispute::from_bytes(bytes).is_none());
        assert!(matching_accounts(&codama, bytes).is_empty());
    }
}

#[test]
fn policy_is_identified_by_size_without_a_header() {
    let (shank, codama) = idls();
    assert!(shank["metadata"]["accountLayouts"]["configPolicyV2"]
        .get("header")
        .is_none());
    let policy = ConfigPolicyV2 {
        bump: 203,
        v2_account_layout_version: V4 as u8,
        ..ConfigPolicyV2::default()
    };
    let bytes = bytemuck::bytes_of(&policy);
    assert_layout(&shank, &codama, "ConfigPolicyV2", bytes);
    assert_offset(&shank, "ConfigPolicyV2", "bump", bytes, &policy.bump);
    assert_offset(
        &shank,
        "ConfigPolicyV2",
        "v2AccountLayoutVersion",
        bytes,
        &policy.v2_account_layout_version,
    );
}

#[test]
fn miner_flux_balance_matches_the_production_reader() {
    let (shank, codama) = idls();
    let mut balance = MinerFluxBalance::new()
        .credit(2 * LAMPORTS_PER_AMB + 11, MICRO_LAMPORTS_PER_LAMPORT - 1)
        .unwrap();
    let bytes = bytemuck::bytes_of(&balance);
    let read = MinerFluxBalance::from_bytes(bytes).unwrap();
    assert_layout(&shank, &codama, "MinerFluxBalance", bytes);
    assert_offset(&shank, "MinerFluxBalance", "amb", bytes, &read.amb);
    assert_offset(
        &shank,
        "MinerFluxBalance",
        "lamports",
        bytes,
        &read.lamports,
    );
    assert_offset(
        &shank,
        "MinerFluxBalance",
        "microLamports",
        bytes,
        &read.micro_lamports,
    );
    balance.header.flags = 1;
    let bytes = bytemuck::bytes_of(&balance);
    assert!(MinerFluxBalance::from_bytes(bytes).is_none());
    assert!(matching_accounts(&codama, bytes).is_empty());
}

#[test]
fn replay_anchor_layout_matches_the_service() {
    let (shank, codama) = idls();
    let mut bytes = [0u8; 480];
    bytes[..2].copy_from_slice(&[11, 1]);
    assert_layout(&shank, &codama, "ReplayAnchorV1", &bytes);
    assert_eq!(field_offset(&shank, "ReplayAnchorV1", "minerNode"), 8);
    assert_eq!(field_offset(&shank, "ReplayAnchorV1", "engine"), 40);
    assert_eq!(field_offset(&shank, "ReplayAnchorV1", "anchorCount"), 80);
    assert_eq!(field_offset(&shank, "ReplayAnchorV1", "recent"), 96);
    assert_eq!(definition_size(&shank, "ReplayAnchorEntryV1"), 48);
    assert_eq!(bytes.len(), ReplayAnchorV1::LEN);
}

#[test]
fn replay_class_removal_layout_keeps_the_full_header_and_little_endian_count() {
    let (shank, codama) = idls();
    let bytes = [14, 1, 0, 0, 0, 0, 0, 0, 8, 7, 6, 5, 4, 3, 2, 1];
    assert_layout(&shank, &codama, "ReplayClassRemovalV1", &bytes);
    assert_eq!(
        field_offset(&shank, "ReplayClassRemovalV1", "removalSeq"),
        8
    );
    let account = ReplayClassRemovalV1::from_bytes(&bytes).unwrap();
    assert_eq!(account.removal_seq().get(), 0x0102_0304_0506_0708);
    assert_eq!(account.to_bytes(), bytes);
    for offset in 0..8 {
        let mut invalid = bytes;
        invalid[offset] ^= 1;
        assert!(matching_accounts(&codama, &invalid).is_empty());
    }
}
