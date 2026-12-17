use ambient_auction_api::{
    error::AuctionError, idl::constants::PROGRAM_ID, AccountDiscriminator, AccountLayoutVersion,
    ConfigPolicyV2, MinerFluxBalance, RawBundleEscrowV2Data as Escrow,
    RawBundleVerificationDisputeV2Data as Dispute, RawBundleVerifierPageV2Data as Page,
    ReplayAnchorV1, ReplayClassRemovalV1, LAMPORTS_PER_AMB, MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES,
    MAX_VERIFIERS_PER_AUCTION, MICRO_LAMPORTS_PER_LAMPORT,
};
use serde_json::{json, Map, Value};
use shank_idl::{extract_idl, ParseIdlOpts};
use std::{collections::BTreeMap, env, fs, path::PathBuf};

fn account_layouts() -> Map<String, Value> {
    use AccountLayoutVersion::{V1, V2, V3, V4};

    let mut layouts = Map::new();
    for (pda, discriminator, variants) in [
        (
            "bundleEscrowV2",
            AccountDiscriminator::BundleEscrowV2,
            &[
                ("bundleEscrowV1", V1, Escrow::LEN_V1),
                ("bundleEscrowV2", V2, Escrow::LEN_V2),
                ("bundleEscrowV3", V3, Escrow::LEN_V3),
                ("bundleEscrowV4Original", V4, Escrow::LEN_V4_ORIGINAL),
                ("bundleEscrowV4", V4, Escrow::LEN_V4),
            ][..],
        ),
        (
            "bundleVerifierPageV2",
            AccountDiscriminator::BundleVerifierPageV2,
            &[
                ("bundleVerifierPageV1", V1, Page::LEN_V1),
                ("bundleVerifierPageV2", V2, Page::LEN_V2),
                ("bundleVerifierPageV3", V3, Page::LEN_V3),
                ("bundleVerifierPageV4Original", V4, Page::LEN_V4_ORIGINAL),
                ("bundleVerifierPageV4", V4, Page::LEN_V4),
            ][..],
        ),
        (
            "bundleVerificationDisputeV2",
            AccountDiscriminator::BundleVerificationDisputeV2,
            &[
                ("bundleVerificationDisputeV2", V1, Dispute::LEN),
                ("bundleVerificationDisputeV4", V4, Dispute::LEN_V4),
            ][..],
        ),
    ] {
        for &(name, version, size) in variants {
            layouts.insert(
                name.into(),
                json!({
                    "pda": pda, "size": size, "header": [discriminator as u8, version as u8],
                }),
            );
        }
    }
    let header = MinerFluxBalance::new().header;
    layouts.insert("minerFluxBalance".into(), json!({
        "pda": "minerFluxBalance", "size": MinerFluxBalance::LEN, "header": bytemuck::bytes_of(&header),
    }));
    layouts.insert(
        "replayAnchorV1".into(),
        json!({
            "pda": "replayAnchorV1",
            "size": ReplayAnchorV1::LEN,
            "header": bytemuck::bytes_of(&ReplayAnchorV1::HEADER),
        }),
    );
    layouts.insert(
        "replayClassRemovalV1".into(),
        json!({
            "pda": "replayClassRemovalV1",
            "size": ReplayClassRemovalV1::LEN,
            "header": bytemuck::bytes_of(&ReplayClassRemovalV1::HEADER),
        }),
    );
    layouts.insert(
        "configPolicyV2".into(),
        json!({
            "pda": "configPolicyV2", "size": ConfigPolicyV2::LEN,
        }),
    );
    layouts
}

fn main() {
    let output = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .expect("usage: generate_v2_idl <output.json>");
    let idl = extract_idl(
        "src/lib.rs",
        ParseIdlOpts {
            program_address_override: Some(PROGRAM_ID.to_owned()),
            ..ParseIdlOpts::default()
        },
    )
    .expect("extract Shank IDL")
    .expect("crate contains an IDL");
    let mut value = serde_json::to_value(idl).expect("serialize Shank IDL");
    value["metadata"]["accountLayouts"] = account_layouts().into();
    macro_rules! seed {
        ($name:ident) => {{
            let seed = std::str::from_utf8(ambient_auction_api::$name).expect("UTF-8 PDA seed");
            json!({"name": stringify!($name), "type": "string", "value": json!(seed).to_string()})
        }};
    }
    value["constants"] = json!([
        {"name": "MAX_VERIFIERS_PER_AUCTION", "type": "u64", "value": MAX_VERIFIERS_PER_AUCTION.to_string()},
        {"name": "MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES", "type": "u64", "value": MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES.to_string()},
        seed!(CONFIG_SEED),
        seed!(CONFIG_POLICY_V2_SEED),
        seed!(BUNDLE_ESCROW_V2_SEED),
        seed!(BUNDLE_VERIFIER_PAGE_V2_SEED),
        seed!(BUNDLE_DISPUTE_VERIFIER_PAGE_V2_SEED),
        seed!(BUNDLE_VERIFICATION_DISPUTE_V2_SEED),
        seed!(MINER_FLUX_BALANCE_SEED),
        seed!(REPLAY_ANCHOR_V1_SEED),
        seed!(REPLAY_CLASS_REMOVAL_V1_SEED),
        {"name": "LAMPORTS_PER_AMB", "type": "u64", "value": LAMPORTS_PER_AMB.to_string()},
        {"name": "MICRO_LAMPORTS_PER_LAMPORT", "type": "u32", "value": MICRO_LAMPORTS_PER_LAMPORT.to_string()},
    ]);
    // Each group uses consecutive codes, with a gap between groups.
    let error_groups = [
        AuctionError::Unknown,
        AuctionError::PostconditionStatusTransition,
    ];
    value["errors"] = error_groups
        .into_iter()
        .flat_map(|first| (first.code()..).map_while(|code| AuctionError::try_from_code(code).ok()))
        .map(|error| {
            serde_json::json!({
                "code": error.code(),
                "name": error.name(),
                "msg": error.message(),
            })
        })
        .collect();

    let mut alternates = BTreeMap::<_, Vec<_>>::new();
    for &(instruction, payload, _) in ambient_auction_api::INSTRUCTION_PAYLOADS {
        let name = format!("{instruction:?}");
        if payload.strip_suffix("Args") != Some(name.as_str()) {
            alternates.entry(name).or_default().push(payload);
        }
    }
    value["metadata"]["alternateArguments"] = json!(alternates);

    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).expect("create IDL output directory");
    }
    let json = serde_json::to_string_pretty(&value).expect("format Shank IDL") + "\n";
    fs::write(output, json).expect("write Shank IDL");
}
