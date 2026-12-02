#![cfg(feature = "idl")]

use ambient_auction_api::{
    AccountLayoutVersion::{V1, V2, V3, V4},
    ConfigPolicyV2, MinerFluxBalance, RawBundleEscrowV2Data as Escrow,
    RawBundleVerificationDisputeV2Data as Dispute, RawBundleVerifierPageV2Data as Page,
    LAMPORTS_PER_AMB, MICRO_LAMPORTS_PER_LAMPORT, MINER_FLUX_BALANCE_SEED,
};
use serde_json::Value;

#[path = "support/idl.rs"]
mod idl_support;
use idl_support::{definition_size, field_offset};

fn idls() -> (Value, Value) {
    (
        serde_json::from_str(include_str!("../idl/ambient_auction_v2.json")).unwrap(),
        serde_json::from_str(include_str!("../codama/ambient_auction_v2.json")).unwrap(),
    )
}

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
        assert_eq!(view.bundle_version, 42);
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
        assert_eq!(view.page_index, 2);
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
            let evidence = view.evidence().unwrap();
            assert_offset(&shank, name, "evidence", bytes, evidence);
            let extension = bytemuck::bytes_of(evidence);
            assert_offset(
                &shank,
                "BundleDisputeEvidenceV4Data",
                "pageHashes",
                extension,
                &evidence.page_hashes,
            );
            assert_offset(
                &shank,
                "BundleDisputeEvidenceV4Data",
                "authorized",
                extension,
                &evidence.authorized,
            );
        }
        bytes[1] = V2 as u8;
        assert!(Dispute::from_bytes(bytes).is_none());
        assert!(matching_accounts(&codama, bytes).is_empty());
    }
}

#[test]
fn policy_has_one_headerless_encoding_for_all_configured_versions() {
    let (shank, codama) = idls();
    assert!(shank["metadata"]["accountLayouts"]["configPolicyV2"]
        .get("header")
        .is_none());
    for version in [V1, V2, V4] {
        let policy = ConfigPolicyV2 {
            bump: 203,
            v2_account_layout_version: version as u8,
            ..ConfigPolicyV2::default()
        };
        let bytes = bytemuck::bytes_of(&policy);
        let read = bytemuck::try_from_bytes::<ConfigPolicyV2>(bytes).unwrap();
        assert_eq!(read.configured_v2_account_layout_version(), Ok(version));
        assert_layout(&shank, &codama, "ConfigPolicyV2", bytes);
        assert_offset(&shank, "ConfigPolicyV2", "bump", bytes, &read.bump);
        assert_offset(
            &shank,
            "ConfigPolicyV2",
            "v2AccountLayoutVersion",
            bytes,
            &read.v2_account_layout_version,
        );
        assert!(bytemuck::try_from_bytes::<ConfigPolicyV2>(&bytes[1..]).is_err());
    }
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
    let pda = codama["program"]["pdas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pda| pda["name"] == "minerFluxBalance")
        .unwrap();
    let seeds = pda["seeds"].as_array().unwrap();
    assert_eq!(seeds.len(), 2);
    assert_eq!(
        seeds[0]["value"]["string"].as_str().unwrap().as_bytes(),
        MINER_FLUX_BALANCE_SEED
    );
    assert_eq!(seeds[1]["name"], "miner");
    assert_eq!(seeds[1]["type"]["kind"], "publicKeyTypeNode");
    balance.header.reserved[5] = 1;
    let bytes = bytemuck::bytes_of(&balance);
    assert!(MinerFluxBalance::from_bytes(bytes).is_none());
    assert!(matching_accounts(&codama, bytes).is_empty());
}
