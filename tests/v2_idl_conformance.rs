#![cfg(feature = "idl")]

use ambient_auction_api::{
    idl as schema,
    state::{
        AccountHeaderV1, BundleEscrowV2ReservedData, BundleVerificationDisputeV2Kind,
        BundleVerifierPageV2Entry, ConfigPolicyV2, ConfigPolicyV2Flag, ConfigPolicyV2Flags, Pubkey,
        RawBundleEscrowV2Data, RawBundleVerificationDisputeV2Data, RawBundleVerifierPageV2Data,
        RequestTierConfigV2,
    },
    AuctionInstruction, CommitAuctionSettlementV2Args, DisputeBundleVerificationV2Args,
    FinalizeBundleVerificationV2Args, InitBundleVerifierPageV2Args, InitConfigPolicyV2Args,
    InstructionBytes, OpenBundleEscrowV2Args, PostBundleResultV2Args, SetConfigPolicyV2Args,
    VerificationVerdictV2,
};
use borsh::BorshSerialize;
use bytemuck::Zeroable;
use memoffset::offset_of;
use serde_json::{json, Value};
use std::mem::size_of;

const SHANK_IDL: &str = include_str!("../idl/ambient_auction_v2.json");
const CODAMA_IDL: &str = include_str!("../codama/ambient_auction_v2.json");

fn shank() -> Value {
    serde_json::from_str(SHANK_IDL).unwrap()
}

#[path = "support/idl.rs"]
mod idl_support;
use idl_support::{definition, definition_size, field_offset, type_size};

fn assert_encoding<T: InstructionBytes, U: BorshSerialize>(actual: &T, described: &U) {
    let mut encoded = vec![T::INSTRUCTION as u8];
    described.serialize(&mut encoded).unwrap();
    assert_eq!(encoded, actual.to_bytes());
}

fn actual_tier(seed: u64) -> RequestTierConfigV2 {
    RequestTierConfigV2 {
        bid_reveal_duration: seed,
        active_auction_duration: seed + 1,
        bundle_duration: seed + 2,
        requests_per_bundle: seed + 3,
        max_context_length_tokens: seed + 4,
        job_submission_duration_slots: seed + 5,
        bid_commitment_amount_multiplier: seed + 6,
        auction_credits_multiplier: seed + 7,
        settlement_window_slots: seed + 8,
        result_window_slots: seed + 9,
        verification_window_slots: seed + 10,
        claim_window_slots: seed + 11,
    }
}

fn described_tier(seed: u64) -> schema::RequestTierConfigV2 {
    schema::RequestTierConfigV2 {
        bid_reveal_duration: seed,
        active_auction_duration: seed + 1,
        bundle_duration: seed + 2,
        requests_per_bundle: seed + 3,
        max_context_length_tokens: seed + 4,
        job_submission_duration_slots: seed + 5,
        bid_commitment_amount_multiplier: seed + 6,
        auction_credits_multiplier: seed + 7,
        settlement_window_slots: seed + 8,
        result_window_slots: seed + 9,
        verification_window_slots: seed + 10,
        claim_window_slots: seed + 11,
    }
}

fn actual_entry(seed: u8) -> BundleVerifierPageV2Entry {
    BundleVerifierPageV2Entry {
        job_id: [seed; 32].into(),
        posted_output_tokens: u64::MAX - u64::from(seed),
        accepted_output_tokens: u64::from(seed),
        assigned_verifiers_token_ranges: std::array::from_fn(|index| {
            u64::from(seed) * 10 + index as u64
        }),
        verifier_reward_tokens: std::array::from_fn(|index| u64::from(seed) * 100 + index as u64),
        verdict: if seed % 2 == 0 {
            VerificationVerdictV2::Verified
        } else {
            VerificationVerdictV2::Rejected
        },
        verifier_claimed_bitmap: seed,
        _reserved: [0; 6],
    }
}

fn described_entry(seed: u8) -> schema::BundleVerifierPageV2Entry {
    schema::BundleVerifierPageV2Entry {
        job_id: [seed; 32],
        posted_output_tokens: u64::MAX - u64::from(seed),
        accepted_output_tokens: u64::from(seed),
        assigned_verifiers_token_ranges: std::array::from_fn(|index| {
            u64::from(seed) * 10 + index as u64
        }),
        verifier_reward_tokens: std::array::from_fn(|index| u64::from(seed) * 100 + index as u64),
        verdict: if seed % 2 == 0 { 1 } else { 2 },
        verifier_claimed_bitmap: seed,
        reserved: [0; 6],
    }
}

#[test]
fn shank_and_codama_cover_every_current_instruction() {
    let mut expected = Vec::new();
    for tag in 0..=u8::MAX {
        let Ok(instruction) = AuctionInstruction::try_from(tag) else {
            continue;
        };
        if has_idl(instruction) {
            expected.push((
                u64::from(tag),
                format!("{instruction:?}").to_ascii_lowercase(),
            ));
        }
    }
    let shank = shank();
    let codama: Value = serde_json::from_str(CODAMA_IDL).unwrap();
    for (format, instructions) in [
        ("Shank", &shank["instructions"]),
        ("Codama", &codama["program"]["instructions"]),
    ] {
        let mut actual: Vec<_> =
            instructions
                .as_array()
                .unwrap()
                .iter()
                .map(|ix| {
                    let tag = if format == "Shank" {
                    assert_eq!(ix["discriminant"]["type"], "u8");
                    ix["discriminant"]["value"].as_u64()
                } else {
                    assert_eq!(ix["discriminators"], json!([{
                        "kind": "fieldDiscriminatorNode", "name": "discriminator", "offset": 0,
                    }]));
                    let discriminator = &ix["arguments"][0];
                    assert_eq!(discriminator["name"], "discriminator");
                    assert_eq!(discriminator["type"]["format"], "u8");
                    discriminator["defaultValue"]["number"].as_u64()
                }
                .expect("one-byte instruction discriminator");
                    (tag, ix["name"].as_str().unwrap().to_ascii_lowercase())
                })
                .collect();
        actual.sort();
        assert_eq!(
            actual, expected,
            "{format} instructions must cover the Rust API"
        );
    }
}

fn has_idl(instruction: AuctionInstruction) -> bool {
    use AuctionInstruction::*;
    // The program rejects these legacy instructions before dispatch. Tag 12 is kept for decoding.
    !matches!(
        instruction,
        RequestJob
            | PlaceBid
            | EndAuction
            | CloseBid
            | SubmitJobOutput
            | CancelBundle
            | InitBundle
            | SubmitValidation
            | RevealBid
            | CloseRequest
            | AppendData
            | InitConfig
    )
}

#[test]
fn idl_covers_all_rust_payloads_including_shared_tags() {
    let idl = shank();
    let codama: Value = serde_json::from_str(CODAMA_IDL).unwrap();
    let codama_types = codama["program"]["definedTypes"].as_array().unwrap();
    let mut actual = Vec::new();
    for ix in idl["instructions"].as_array().unwrap() {
        let name = ix["name"].as_str().unwrap();
        let tag = ix["discriminant"]["value"].as_u64().unwrap() as u8;
        let primary = format!("{name}Args");
        let args = ix["args"].as_array().unwrap();
        let size = match args.as_slice() {
            [] => 0,
            [arg] => {
                assert_eq!(arg["type"]["defined"], primary);
                definition_size(&idl, &primary)
            }
            _ => panic!("{name} must carry one Rust POD payload"),
        };
        actual.push((tag, primary, size));
        if let Some(alternates) = idl["metadata"]["alternateArguments"][name].as_array() {
            for alternate in alternates {
                let alternate = alternate.as_str().unwrap();
                assert!(
                    codama_types
                        .iter()
                        .any(|ty| ty["name"].as_str().unwrap().eq_ignore_ascii_case(alternate)),
                    "missing Codama payload {alternate}"
                );
                actual.push((tag, alternate.to_owned(), definition_size(&idl, alternate)));
            }
        }
    }
    let mut expected: Vec<_> = ambient_auction_api::INSTRUCTION_PAYLOADS
        .iter()
        .filter(|(ix, _, _)| has_idl(*ix))
        .map(|&(ix, name, size)| (ix as u8, name.to_owned(), size))
        .collect();
    actual.sort();
    expected.sort();
    assert_eq!(
        actual, expected,
        "IDL payloads must match the Rust serializers"
    );
}

#[test]
fn pricing_small_and_flux_fields_match_rust_wire_offsets() {
    let idl = shank();
    macro_rules! check_fields {
        ($ty:ident, $($field:ident),+ $(,)?) => {{
            let type_name = stringify!($ty);
            let fields = definition(&idl, type_name)["type"]["fields"].as_array().unwrap();
            let expected = [$((
                stringify!($field).replace('_', ""),
                offset_of!(ambient_auction_api::$ty, $field),
            )),+];
            assert_eq!(fields.len(), expected.len(), "{type_name}");
            let mut offset = 0;
            for (field, (name, rust_offset)) in fields.iter().zip(expected) {
                assert_eq!(field["name"].as_str().unwrap().to_ascii_lowercase(), name, "{type_name}");
                assert_eq!(offset, rust_offset, "{type_name}.{name}");
                offset += type_size(&idl, &field["type"]);
            }
            assert_eq!(offset, size_of::<ambient_auction_api::$ty>(), "{type_name}");
        }};
    }
    check_fields!(SlashSmallCreditsArgs, amount, sequence);
    check_fields!(
        OpenBundleEscrowV4Args,
        bundle_version,
        _reserved0,
        reward_tier,
        bundle_hash,
        coordinator,
        requester_refund_recipient,
        total_input_tokens,
        max_output_tokens,
        escrow_lamports,
        expected_page_count,
        _reserved1
    );
    check_fields!(
        CloseBundleVerifierPageV4Args,
        page_index,
        disputed,
        _reserved
    );
    check_fields!(
        AuthorizeBundleDisputeEvidenceV4Args,
        verification_hash,
        page_hashes,
        quorum_verifier_bitmap,
        _reserved
    );
    check_fields!(
        OpenPricedBundleEscrowV4Args,
        bundle_version,
        _reserved0,
        reward_tier,
        bundle_hash,
        coordinator,
        requester_refund_recipient,
        total_input_tokens,
        max_output_tokens,
        escrow_lamports,
        expected_page_count,
        _reserved1,
        pricing_commitment
    );
    check_fields!(
        PostBundlePricingArgs,
        page_index,
        pricing_entry_count,
        _reserved,
        pricing_entries
    );
    check_fields!(
        BundleJobPricingV4,
        job_id,
        max_output_tokens,
        price_per_output_token
    );
    check_fields!(PostFluxBundlePricingArgs, pricing, flux);
    check_fields!(FluxPagePricing, job_bitmap, _reserved, micro_lamports);
    check_fields!(
        FluxEscrowAward,
        lamports,
        micro_lamports,
        has_flux_pricing,
        claimed,
        _reserved
    );
    check_fields!(
        BundleEscrowLifecycleV4Data,
        expected_page_count,
        allocated_page_bitmap,
        _reserved,
        small_credit_mint,
        small_credit_amount
    );
    check_fields!(
        BundleEscrowPricingV4Data,
        pricing_posted_page_bitmap,
        pricing_sealed,
        _reserved0,
        pricing_commitment
    );
    check_fields!(
        BundleVerifierPageLifecycleV4Data,
        input_tokens,
        funder,
        settlement_deadline_slot
    );
    check_fields!(
        BundleVerifierPagePricingV4Data,
        pricing_entry_count,
        _reserved0,
        pricing_entries
    );
    check_fields!(
        BundleDisputeEvidenceV4Data,
        verification_hash,
        page_hashes,
        authorized,
        _reserved
    );
    check_fields!(SealBundlePricingArgs, _reserved);
    check_fields!(
        CommitAuctionSettlementV3Args,
        auction_hash,
        winner_node_pubkey
    );
    check_fields!(
        OpenSmallBundleEscrowV4Args,
        bundle_version,
        _reserved0,
        bundle_hash,
        coordinator,
        requester_refund_recipient,
        total_input_tokens,
        max_output_tokens,
        expected_page_count,
        _reserved1,
        winner_node_pubkey
    );
    check_fields!(CommitSmallAuctionSettlementV4Args, auction_hash);
}

#[test]
fn new_instruction_accounts_match_rust_order_and_permissions() {
    use ambient_auction_api::InstructionAccounts;
    let idl = shank();
    let codama: Value = serde_json::from_str(CODAMA_IDL).unwrap();
    // (signer, writable) as supplied by the Rust client for each named role.
    const READ: (bool, bool) = (false, false);
    const WRITE: (bool, bool) = (false, true);
    const SIGN: (bool, bool) = (true, false);
    const SIGN_WRITE: (bool, bool) = (true, true);
    macro_rules! check {
        ($ix:ident, $accounts:ident, {$($field:ident: $flags:expr),+} $(, $pages:ident)?) => {{
            let accounts = ambient_auction_api::$accounts {
                $($field: &(stringify!($field).replace('_', ""), $flags)),+,
                $($pages: &[],)?
            };
            let expected: Vec<_> = accounts.iter().cloned().collect();
            for (instructions, writable) in [
                (&idl["instructions"], "isMut"),
                (&codama["program"]["instructions"], "isWritable"),
            ] {
                let ix = instructions.as_array().unwrap().iter().find(|ix|
                    ix["name"].as_str().unwrap().eq_ignore_ascii_case(stringify!($ix))).unwrap();
                let actual: Vec<_> = ix["accounts"].as_array().unwrap().iter().map(|a| {
                    assert!(!a["isOptional"].as_bool().unwrap_or(false), "{}.{}", ix["name"], a["name"]);
                    (a["name"].as_str().unwrap().to_ascii_lowercase(),
                        (a["isSigner"].as_bool().unwrap(), a[writable].as_bool().unwrap()))
                }).collect();
                assert_eq!(actual, expected, "{}", ix["name"]);
            }
        }};
    }
    check!(SlashSmallCredits, SlashSmallCreditsAccounts, {
        slash_authority: SIGN, config_policy: WRITE, mint: WRITE, token_account: WRITE, token_program: READ});
    check!(OpenBundleEscrowV4, OpenBundleEscrowV2Accounts, {
        payer: SIGN_WRITE, bundle_escrow: WRITE, config_policy: WRITE, system_program: READ});
    check!(CloseBundleVerifierPageV4, CloseBundleVerifierPageV4Accounts, {
        funder: WRITE, bundle_escrow: WRITE, bundle_verifier_page: WRITE});
    check!(AuthorizeBundleDisputeEvidenceV4, AuthorizeBundleDisputeEvidenceV4Accounts, {
        submitter: SIGN, bundle_escrow: READ, bundle_verification_dispute: WRITE, instructions_sysvar: READ});
    check!(ClaimSmallCreditsV4, ClaimSmallCreditsV4Accounts, {
        bundle_escrow: WRITE, config_policy: READ, mint: WRITE, token_account: WRITE, token_program: READ});
    check!(OpenPricedBundleEscrowV4, OpenBundleEscrowV2Accounts, {
        payer: SIGN_WRITE, bundle_escrow: WRITE, config_policy: WRITE, system_program: READ});
    check!(PostBundlePricing, PostBundlePricingAccounts, {
        coordinator: SIGN, bundle_escrow: WRITE, bundle_verifier_page: WRITE});
    check!(SealBundlePricing, SealBundlePricingAccounts, {
        coordinator: SIGN, bundle_escrow: WRITE}, bundle_verifier_pages);
    check!(CommitAuctionSettlementV3, CommitAuctionSettlementV3Accounts, {
        coordinator: SIGN, bundle_escrow: WRITE, config_policy: READ, winner_vote_account: READ});
    check!(OpenSmallBundleEscrowV4, OpenSmallBundleEscrowV4Accounts, {
        payer: SIGN_WRITE, bundle_escrow: WRITE, config_policy: READ, system_program: READ});
    check!(CommitSmallAuctionSettlementV4, CommitSmallAuctionSettlementV4Accounts, {
        coordinator: SIGN, bundle_escrow: WRITE, config_policy: READ});
    check!(ClaimFluxEarnings, ClaimFluxEarningsAccounts, {
        payer: SIGN_WRITE, bundle_escrow: WRITE, miner_balance: WRITE,
        requester_refund_recipient: WRITE, system_program: READ});
    check!(WithdrawFluxEarnings, WithdrawFluxEarningsAccounts, {
        miner: SIGN_WRITE, miner_balance: WRITE});

    for (name, optional, writable) in [
        ("claimVerifierLstakeV2", true, true),
        ("sealBundlePricing", false, false),
    ] {
        let ix = codama["program"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|ix| ix["name"] == name)
            .unwrap();
        assert_eq!(
            ix["remainingAccounts"],
            json!([{
                "kind": "instructionRemainingAccountsNode", "isOptional": optional, "isSigner": false,
                "isWritable": writable, "value": {"kind": "argumentValueNode", "name": "bundleVerifierPages"},
            }])
        );
    }
}

#[test]
fn generated_instruction_interface_matches_v2_abi() {
    let idl = shank();
    let expected = [
        ("OpenBundleEscrowV2", 12, 4),
        ("CommitAuctionSettlementV2", 13, 6),
        ("PostBundleResultV2", 14, 5),
        ("FinalizeBundleVerificationV2", 15, 6),
        ("ClaimWinnerLstakeV2", 16, 5),
        ("ClaimVerifierLstakeV2", 17, 5),
        ("ExpireBundleEscrowV2", 18, 3),
        ("InitConfigPolicyV2", 19, 3),
        ("SetConfigPolicyV2", 20, 2),
        ("InitBundleVerifierPageV2", 21, 4),
        ("DisputeBundleVerificationV2", 22, 7),
        ("SelectBundleVerifiersV2", 23, 5),
    ];
    let instructions = idl["instructions"].as_array().unwrap();
    for ((name, discriminator, account_count), instruction) in
        expected.into_iter().zip(instructions)
    {
        assert_eq!(instruction["name"], name);
        assert_eq!(instruction["discriminant"]["value"], discriminator);
        assert_eq!(
            instruction["accounts"].as_array().unwrap().len(),
            account_count
        );
        assert_eq!(
            AuctionInstruction::try_from(discriminator).unwrap() as u8,
            discriminator
        );
    }

    for (tag, index, name, writable, optional) in [
        (13, 4, "auctionVerifiers", false, true),
        (13, 5, "slotHashes", false, true),
        (14, 3, "bundleVerifierPage", true, true),
        (14, 4, "bundleVerificationDispute", false, true),
        (21, 1, "bundleEscrow", true, false),
        (22, 6, "auctionVerifiers", false, true),
        (23, 1, "auctionVerifiers", false, false),
        (23, 2, "slotHashes", false, false),
        (23, 3, "selectionAccount", true, true),
        (23, 4, "bondRefundRecipient", true, true),
    ] {
        let account = &instructions[tag - 12]["accounts"][index];
        assert_eq!(account["name"], name);
        assert_eq!(account["isMut"], writable);
        assert_eq!(account["isSigner"], false);
        assert_eq!(account["isOptional"].as_bool().unwrap_or(false), optional);
    }
    assert_eq!(
        instructions[3]["accounts"][4],
        json!({
            "name": "instructionsSysvar", "isMut": false, "isSigner": false
        })
    );
}

#[test]
fn codama_omitted_optional_strategy_for_trailing_optional_accounts() {
    let codama: Value = serde_json::from_str(CODAMA_IDL).unwrap();
    let instructions = codama["program"]["instructions"].as_array().unwrap();
    let by_name: std::collections::HashMap<&str, &Value> = instructions
        .iter()
        .map(|ix| (ix["name"].as_str().unwrap(), ix))
        .collect();

    for (name, instruction) in by_name {
        let omitted = matches!(
            name,
            "commitAuctionSettlementV2"
                | "postBundleResultV2"
                | "disputeBundleVerificationV2"
                | "selectBundleVerifiersV2"
        );
        assert_eq!(
            instruction["optionalAccountStrategy"],
            if omitted { "omitted" } else { "programId" },
            "{name}"
        );
    }
}

#[test]
fn idl_argument_encodings_match_pod_edge_cases() {
    assert_encoding(
        &OpenBundleEscrowV2Args {
            bundle_version: u32::MAX,
            _reserved0: [0; 4],
            reward_tier: u64::MAX,
            bundle_hash: [0xa5; 32],
            coordinator: [0x11; 32],
            requester_refund_recipient: [0x22; 32],
            total_input_tokens: 1,
            max_output_tokens: u64::MAX - 1,
            escrow_lamports: 1 << 63,
        },
        &schema::OpenBundleEscrowV2Args {
            bundle_version: u32::MAX,
            reserved0: [0; 4],
            reward_tier: u64::MAX,
            bundle_hash: [0xa5; 32],
            coordinator: [0x11; 32],
            requester_refund_recipient: [0x22; 32],
            total_input_tokens: 1,
            max_output_tokens: u64::MAX - 1,
            escrow_lamports: 1 << 63,
        },
    );
    assert_encoding(
        &CommitAuctionSettlementV2Args {
            auction_hash: [0x33; 32],
            winner_node_pubkey: [0x44; 32],
            clearing_price_per_output_token: u64::MAX,
        },
        &schema::CommitAuctionSettlementV2Args {
            auction_hash: [0x33; 32],
            winner_node_pubkey: [0x44; 32],
            clearing_price_per_output_token: u64::MAX,
        },
    );
    let post = PostBundleResultV2Args {
        result_hash: [0x55; 32],
        posted_output_tokens: u64::MAX,
        page_index: u16::MAX,
        page_entry_count: 6,
        _reserved: [0; 4],
        page_entries: std::array::from_fn(|index| actual_entry(index as u8)),
    };
    let described_post = schema::PostBundleResultV2Args {
        result_hash: [0x55; 32],
        posted_output_tokens: u64::MAX,
        page_index: u16::MAX,
        page_entry_count: 6,
        reserved: [0; 4],
        page_entries: std::array::from_fn(|index| described_entry(index as u8)),
    };
    assert_encoding(&post, &described_post);
    let input_tokens = [0, 1, 2, 3, 4, u64::MAX];
    assert_encoding(
        &ambient_auction_api::PostBundleResultV3Args { post, input_tokens },
        &schema::PostBundleResultV3Args {
            post: described_post,
            input_tokens,
        },
    );
    assert_encoding(
        &FinalizeBundleVerificationV2Args {
            verification_hash: [0x66; 32],
            accepted_output_tokens: u64::MAX,
            winner_payout_lamports: 1 << 63,
            verdict: VerificationVerdictV2::Rejected,
            quorum_verifier_bitmap: 0b101,
            _reserved: [0; 6],
        }
        .with_flux_remainder(123_456),
        &schema::FinalizeBundleVerificationV2Args {
            verification_hash: [0x66; 32],
            accepted_output_tokens: u64::MAX,
            winner_payout_lamports: 1 << 63,
            verdict: 2,
            quorum_verifier_bitmap: 0b101,
            reserved: [1, 64, 226, 1, 0, 0],
        },
    );

    let flags = ConfigPolicyV2Flags::from_flag(ConfigPolicyV2Flag::AllowServiceFinalizeOverride);
    assert_encoding(
        &InitConfigPolicyV2Args {
            config_policy_lamports: u64::MAX,
            initial_admin_authority: Pubkey::from([0x77; 32]),
            service_authority: Pubkey::from([0x88; 32]),
            policy_flags: flags,
            minimum_bundle_auction_pairs: 2,
            max_auction_credits_per_update: u64::MAX - 1,
            v2_verifiers_per_auction: 3,
            v2_verifier_quorum: 2,
            _reserved0: [0; 6],
            missed_verification_dispute_window_slots: 1,
            dispute_verification_window_slots: 2,
            paid_verification_dispute_window_slots: 3,
            paid_verification_dispute_bond_lamports: 4,
            tier_configs: std::array::from_fn(|index| actual_tier(10 + index as u64 * 20)),
        },
        &schema::InitConfigPolicyV2Args {
            config_policy_lamports: u64::MAX,
            initial_admin_authority: [0x77; 32],
            service_authority: [0x88; 32],
            policy_flags: flags.bits(),
            minimum_bundle_auction_pairs: 2,
            max_auction_credits_per_update: u64::MAX - 1,
            v2_verifiers_per_auction: 3,
            v2_verifier_quorum: 2,
            reserved0: [0; 6],
            missed_verification_dispute_window_slots: 1,
            dispute_verification_window_slots: 2,
            paid_verification_dispute_window_slots: 3,
            paid_verification_dispute_bond_lamports: 4,
            tier_configs: std::array::from_fn(|index| described_tier(10 + index as u64 * 20)),
        },
    );

    let mut set = SetConfigPolicyV2Args {
        patch_kind: ambient_auction_api::ConfigPolicyV2PatchKind::TIER_CONFIG,
        authority_kind: ambient_auction_api::ConfigPolicyV2AuthorityKind::SERVICE,
        authority_index: u8::MAX,
        v2_verifiers_per_auction: 3,
        v2_verifier_quorum: 2,
        _reserved0: [0; 3],
        tier: u64::MAX,
        policy_flags: flags,
        max_auction_credits_per_update: u64::MAX - 2,
        missed_verification_dispute_window_slots: 11,
        dispute_verification_window_slots: 12,
        paid_verification_dispute_window_slots: 13,
        paid_verification_dispute_bond_lamports: 14,
        authority: Pubkey::from([0x99; 32]),
        tier_config: actual_tier(100),
    };
    set.set_paid_dispute_bond_bps(250);
    assert_encoding(
        &set,
        &schema::SetConfigPolicyV2Args {
            patch_kind: set.patch_kind.0,
            authority_kind: set.authority_kind.0,
            authority_index: set.authority_index,
            v2_verifiers_per_auction: set.v2_verifiers_per_auction,
            v2_verifier_quorum: set.v2_verifier_quorum,
            reserved0: [0, 250, 0],
            tier: set.tier,
            policy_flags: set.policy_flags.bits(),
            max_auction_credits_per_update: set.max_auction_credits_per_update,
            missed_verification_dispute_window_slots: set.missed_verification_dispute_window_slots,
            dispute_verification_window_slots: set.dispute_verification_window_slots,
            paid_verification_dispute_window_slots: set.paid_verification_dispute_window_slots,
            paid_verification_dispute_bond_lamports: set.paid_verification_dispute_bond_lamports,
            authority: set.authority.inner(),
            tier_config: described_tier(100),
        },
    );
    let small_init = ambient_auction_api::InitConfigPolicySmallV3Args {
        config_policy_lamports: 31,
        initial_admin_authority: Pubkey::from([32; 32]),
        service_authority: Pubkey::from([33; 32]),
        policy_flags: flags,
        minimum_bundle_auction_pairs: 2,
        max_auction_credits_per_update: 34,
        v2_verifiers_per_auction: 3,
        v2_verifier_quorum: 2,
        tier_configs: std::array::from_fn(|i| actual_tier(40 + i as u64)),
        ..Zeroable::zeroed()
    };
    assert_encoding(
        &small_init,
        &schema::InitConfigPolicySmallV3Args {
            config_policy_lamports: 31,
            initial_admin_authority: [32; 32],
            service_authority: [33; 32],
            policy_flags: flags.bits(),
            minimum_bundle_auction_pairs: 2,
            max_auction_credits_per_update: 34,
            v2_verifiers_per_auction: 3,
            v2_verifier_quorum: 2,
            reserved0: [0; 6],
            tier_configs: std::array::from_fn(|i| described_tier(40 + i as u64)),
        },
    );
    let small_set = ambient_auction_api::SetConfigPolicySmallV3Args {
        patch_kind: set.patch_kind,
        authority_kind: set.authority_kind,
        authority_index: 1,
        v2_verifiers_per_auction: 3,
        v2_verifier_quorum: 2,
        small_credit_enabled: 1,
        tier: 3,
        policy_flags: flags,
        max_auction_credits_per_update: 34,
        authority: set.authority,
        tier_config: actual_tier(50),
        ..Zeroable::zeroed()
    };
    assert_encoding(
        &small_set,
        &schema::SetConfigPolicySmallV3Args {
            patch_kind: set.patch_kind.0,
            authority_kind: set.authority_kind.0,
            authority_index: 1,
            v2_verifiers_per_auction: 3,
            v2_verifier_quorum: 2,
            small_credit_enabled: 1,
            reserved0: [0; 2],
            tier: 3,
            policy_flags: flags.bits(),
            max_auction_credits_per_update: 34,
            authority: set.authority.inner(),
            tier_config: described_tier(50),
        },
    );
    assert_encoding(
        &InitBundleVerifierPageV2Args {
            bundle_verifier_page_lamports: u64::MAX,
            page_index: u16::MAX,
            _reserved: [0; 6],
        },
        &schema::InitBundleVerifierPageV2Args {
            bundle_verifier_page_lamports: u64::MAX,
            page_index: u16::MAX,
            reserved: [0; 6],
        },
    );
    assert_encoding(
        &DisputeBundleVerificationV2Args {
            kind: BundleVerificationDisputeV2Kind::PaidVerdictDispute,
            _reserved: [0; 7],
        },
        &schema::DisputeBundleVerificationV2Args {
            kind: 2,
            reserved: [0; 7],
        },
    );
}

#[test]
fn generated_account_sizes_and_offsets_match_pod_layouts() {
    let idl = shank();
    let codama: Value = serde_json::from_str(CODAMA_IDL).unwrap();
    let account_sizes = codama["program"]["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|account| {
            (
                account["name"].as_str().unwrap(),
                account["size"].as_u64().unwrap(),
            )
        })
        .collect::<std::collections::HashMap<_, _>>();

    for (name, bytes) in [
        ("bundleEscrowV2", [8, 2]),
        ("bundleVerifierPageV2", [9, 2]),
        ("bundleVerificationDisputeV2", [10, 1]),
    ] {
        assert_eq!(idl["metadata"]["accountHeaders"][name], json!(bytes));
        let account = codama["program"]["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|account| account["name"] == name)
            .unwrap();
        let discriminators = account["discriminators"].as_array().unwrap();
        assert_eq!(discriminators.len(), bytes.len() + 1);
        assert_eq!(
            discriminators[bytes.len()],
            json!({"kind": "sizeDiscriminatorNode", "size": account["size"]})
        );
        for (offset, byte) in bytes.into_iter().enumerate() {
            assert_eq!(discriminators[offset]["offset"], offset);
            assert_eq!(discriminators[offset]["constant"]["value"]["number"], byte);
        }
    }

    assert_eq!(
        account_sizes["bundleEscrowV2"] as usize,
        RawBundleEscrowV2Data::LEN_V2
    );
    assert_eq!(
        account_sizes["bundleVerifierPageV2"] as usize,
        RawBundleVerifierPageV2Data::LEN_V2
    );
    assert_eq!(
        account_sizes["bundleVerificationDisputeV2"] as usize,
        RawBundleVerificationDisputeV2Data::LEN
    );
    assert_eq!(
        account_sizes["configPolicyV2"] as usize,
        ConfigPolicyV2::LEN
    );

    assert_eq!(
        definition_size(&idl, "AccountHeaderV1"),
        size_of::<AccountHeaderV1>()
    );
    assert_eq!(
        definition_size(&idl, "RawBundleEscrowV2Data"),
        size_of::<RawBundleEscrowV2Data>()
    );
    assert_eq!(
        definition_size(&idl, "BundleEscrowV2ReservedData"),
        size_of::<BundleEscrowV2ReservedData>()
    );
    assert_eq!(
        definition_size(&idl, "BundleVerifierPageV2Entry"),
        size_of::<BundleVerifierPageV2Entry>()
    );
    assert_eq!(
        definition_size(&idl, "RawBundleVerifierPageV2Data"),
        size_of::<RawBundleVerifierPageV2Data>()
    );
    assert_eq!(
        definition_size(&idl, "RawBundleVerificationDisputeV2Data"),
        size_of::<RawBundleVerificationDisputeV2Data>()
    );
    assert_eq!(
        definition_size(&idl, "RequestTierConfigV2"),
        size_of::<RequestTierConfigV2>()
    );
    assert_eq!(
        definition_size(&idl, "ConfigPolicyV2"),
        size_of::<ConfigPolicyV2>()
    );

    assert_eq!(
        field_offset(&idl, "RawBundleEscrowV2Data", "bundleVersion"),
        offset_of!(RawBundleEscrowV2Data, bundle_version)
    );
    assert_eq!(
        field_offset(&idl, "RawBundleEscrowV2Data", "selectedVerifiers"),
        offset_of!(RawBundleEscrowV2Data, selected_verifiers)
    );
    assert_eq!(
        field_offset(&idl, "RawBundleEscrowV2Data", "winnerRewardClaimed"),
        offset_of!(RawBundleEscrowV2Data, winner_reward_claimed)
    );
    assert_eq!(
        field_offset(&idl, "RawBundleEscrowV2Data", "verifierRewardRemaining"),
        offset_of!(RawBundleEscrowV2Data, verifier_reward_remaining)
    );
    assert_eq!(
        field_offset(&idl, "BundleEscrowV2ReservedData", "winnerAuctionCredits"),
        offset_of!(BundleEscrowV2ReservedData, winner_auction_credits)
    );
    assert_eq!(
        field_offset(&idl, "BundleVerifierPageV2Entry", "verdict"),
        offset_of!(BundleVerifierPageV2Entry, verdict)
    );
    assert_eq!(
        field_offset(&idl, "RawBundleVerifierPageV2Data", "entries"),
        offset_of!(RawBundleVerifierPageV2Data, entries)
    );
    assert_eq!(
        field_offset(
            &idl,
            "RawBundleVerificationDisputeV2Data",
            "replacementVerifiers"
        ),
        offset_of!(RawBundleVerificationDisputeV2Data, replacement_verifiers)
    );
    assert_eq!(
        field_offset(
            &idl,
            "RawBundleVerificationDisputeV2Data",
            "replacementDeadlineSlot"
        ),
        offset_of!(
            RawBundleVerificationDisputeV2Data,
            replacement_deadline_slot
        )
    );
    for (name, offset) in [
        (
            "smallCreditMint",
            offset_of!(ConfigPolicyV2, small_credit_mint),
        ),
        (
            "smallCreditEnabled",
            offset_of!(ConfigPolicyV2, small_credit_enabled),
        ),
        (
            "smallCreditSlashAuthority",
            offset_of!(ConfigPolicyV2, small_credit_slash_authority),
        ),
        (
            "smallCreditSlashSequence",
            offset_of!(ConfigPolicyV2, small_credit_slash_sequence),
        ),
    ] {
        assert_eq!(field_offset(&idl, "ConfigPolicyV2", name), offset);
    }
    assert_eq!(
        field_offset(&idl, "ConfigPolicyV2", "tierConfigs"),
        offset_of!(ConfigPolicyV2, tier_configs)
    );
    assert_eq!(
        field_offset(&idl, "ConfigPolicyV2", "v2AccountLayoutVersion"),
        offset_of!(ConfigPolicyV2, v2_account_layout_version)
    );
    assert_eq!(
        field_offset(&idl, "ConfigPolicyV2", "reservedTail"),
        offset_of!(ConfigPolicyV2, reserved_tail)
    );
}
