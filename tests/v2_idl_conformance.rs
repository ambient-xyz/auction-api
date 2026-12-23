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

use ambient_auction_api::{self as api, AuctionInstruction, InstructionAccounts, InstructionBytes};
use borsh::BorshSerialize;
use serde_json::{json, Value};
use std::mem::{offset_of, size_of};

#[path = "support/idl.rs"]
mod idl_support;
use idl_support::{definition_size, field_offset, idls};

// The twelve earlier instructions predate the versioned interface. Tag 12 is historical.
const FIRST_VERSIONED_TAG: u8 = AuctionInstruction::OpenBundleEscrowV2 as u8;

fn instruction<'a>(instructions: &'a Value, name: &str) -> &'a Value {
    instructions
        .as_array()
        .unwrap()
        .iter()
        .find(|ix| ix["name"].as_str().unwrap().eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("missing instruction {name}"))
}

#[test]
fn shank_and_codama_cover_every_current_instruction() {
    let expected: Vec<_> = (FIRST_VERSIONED_TAG..=u8::MAX)
        .filter_map(|tag| AuctionInstruction::try_from(tag).ok())
        .map(|ix| (ix as u64, format!("{ix:?}").to_ascii_lowercase()))
        .collect();
    let (shank, codama) = idls();
    let mut shank_tags = Vec::new();
    for ix in shank["instructions"].as_array().unwrap() {
        assert_eq!(ix["discriminant"]["type"], "u8");
        let tag = ix["discriminant"]["value"].as_u64().unwrap();
        shank_tags.push((tag, ix["name"].as_str().unwrap().to_ascii_lowercase()));
    }
    let mut expected_codama = expected.clone();
    for (name, alternates) in shank["metadata"]["alternateArguments"].as_object().unwrap() {
        let tag = instruction(&shank["instructions"], name)["discriminant"]["value"]
            .as_u64()
            .unwrap();
        for alternate in alternates.as_array().unwrap() {
            let name = alternate.as_str().unwrap().strip_suffix("Args").unwrap();
            expected_codama.push((tag, name.to_ascii_lowercase()));
        }
    }
    expected_codama.sort();
    let mut codama_tags = Vec::new();
    for ix in codama["program"]["instructions"].as_array().unwrap() {
        let ix_name = ix["name"].as_str().unwrap();
        let tag = ix["arguments"][0]["defaultValue"]["number"]
            .as_u64()
            .unwrap();
        let has_shared_tag = expected_codama.iter().filter(|(t, _)| *t == tag).count() > 1;
        let discriminators = ix["discriminators"].as_array().unwrap();
        assert_eq!(
            discriminators[0],
            json!({
                "kind": "fieldDiscriminatorNode", "name": "discriminator", "offset": 0,
            })
        );
        if has_shared_tag {
            assert_eq!(
                discriminators.len(),
                2,
                "{ix_name} shares a tag and must declare a sizeDiscriminatorNode"
            );
            assert_eq!(discriminators[1]["kind"], "sizeDiscriminatorNode");
            let (_, _, size) = api::INSTRUCTION_PAYLOADS
                .iter()
                .find(|(ix, payload, _)| {
                    *ix as u64 == tag && payload.eq_ignore_ascii_case(&format!("{ix_name}Args"))
                })
                .unwrap();
            assert_eq!(discriminators[1]["size"], size + 1, "{ix_name}");
        } else {
            assert_eq!(discriminators.len(), 1, "{ix_name}");
        }
        let argument = &ix["arguments"][0];
        assert_eq!(argument["name"], "discriminator");
        assert_eq!(argument["type"]["format"], "u8");
        codama_tags.push((tag, ix_name.to_ascii_lowercase()));
    }
    shank_tags.sort();
    codama_tags.sort();
    assert_eq!(
        shank_tags, expected,
        "Shank instructions must cover the Rust API"
    );
    assert_eq!(
        codama_tags, expected_codama,
        "Codama instructions must cover the Rust API"
    );
}

#[test]
fn shank_and_codama_publish_the_replay_and_postcondition_error_codes() {
    let (shank, codama) = idls();
    for code in (82..=84).chain(9000..=9007) {
        let error = api::error::AuctionError::try_from_code(code).unwrap();
        let mut codama_name = error.name().to_owned();
        codama_name[..1].make_ascii_lowercase();
        for (format, errors, name, message_key) in [
            ("Shank", &shank["errors"], error.name(), "msg"),
            (
                "Codama",
                &codama["program"]["errors"],
                codama_name.as_str(),
                "message",
            ),
        ] {
            let entry = errors
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["code"] == code)
                .unwrap_or_else(|| panic!("{format} is missing error {code}"));
            assert_eq!(entry["name"], name, "{format} name for error {code}");
            assert_eq!(
                entry[message_key],
                error.message(),
                "{format} message for error {code}"
            );
        }
    }
}

#[test]
fn idl_covers_all_rust_payloads_including_shared_tags() {
    let (idl, codama) = idls();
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
    let mut expected: Vec<_> = api::INSTRUCTION_PAYLOADS
        .iter()
        .filter(|(ix, _, _)| (*ix as u8) >= FIRST_VERSIONED_TAG)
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
fn shank_layouts_match_rust_wire_offsets() {
    let (idl, _) = idls();
    macro_rules! layout {
        ($ty:ident, $($field:ident),+ $(,)?) => {
            assert_eq!(
                definition_size(&idl, stringify!($ty)),
                size_of::<api::$ty>(),
                stringify!($ty)
            );
            $(
                assert_eq!(
                    field_offset(&idl, stringify!($ty), stringify!($field)),
                    offset_of!(api::$ty, $field),
                    "{}.{}", stringify!($ty), stringify!($field)
                );
            )+
        };
    }

    layout!(
        OpenBundleEscrowV2Args,
        bundle_version,
        reward_tier,
        coordinator,
        requester_refund_recipient,
        total_input_tokens,
        escrow_lamports
    );
    layout!(
        CommitAuctionSettlementV2Args,
        auction_hash,
        winner_node_pubkey,
        clearing_price_per_output_token
    );
    layout!(
        PostBundleResultV2Args,
        result_hash,
        posted_output_tokens,
        page_index,
        page_entry_count,
        page_entries
    );
    layout!(PostBundleResultV3Args, post, input_tokens);
    layout!(
        InitConfigPolicyV2Args,
        initial_admin_authority,
        service_authority,
        policy_flags,
        missed_verification_dispute_window_slots,
        paid_verification_dispute_bond_lamports,
        tier_configs
    );
    layout!(
        InitConfigPolicySmallV3Args,
        initial_admin_authority,
        service_authority,
        policy_flags,
        v2_verifiers_per_auction,
        v2_verifier_quorum,
        tier_configs
    );
    layout!(
        SetConfigPolicyV2Args,
        patch_kind,
        authority_kind,
        authority_index,
        _reserved0,
        missed_verification_dispute_window_slots,
        authority,
        tier_config
    );
    layout!(
        SetConfigPolicySmallV3Args,
        patch_kind,
        authority_kind,
        authority_index,
        small_credit_enabled,
        tier,
        policy_flags,
        max_auction_credits_per_update,
        authority,
        tier_config
    );
    layout!(
        RequestTierConfigV2,
        bid_reveal_duration,
        active_auction_duration,
        job_submission_duration_slots,
        settlement_window_slots,
        result_window_slots,
        verification_window_slots,
        claim_window_slots
    );
    layout!(
        BundleVerifierPageV2Entry,
        job_id,
        posted_output_tokens,
        accepted_output_tokens,
        assigned_verifiers_token_ranges,
        verifier_reward_tokens,
        verdict,
        verifier_claimed_bitmap
    );
    layout!(AccountHeaderV1, discriminator, version, _reserved, flags);
    layout!(
        RawBundleEscrowV2Data,
        bundle_version,
        selected_verifiers,
        winner_reward_claimed,
        paid_dispute_bond_bps,
        ordinary_payout_pending,
        _reserved1,
        verifier_reward_remaining
    );
    layout!(BundleEscrowV2ReservedData, winner_auction_credits);
    layout!(RawBundleVerifierPageV2Data, entries);
    layout!(
        RawBundleVerificationDisputeV2Data,
        replacement_verifiers,
        replacement_deadline_slot
    );
    layout!(
        ConfigPolicyV2,
        small_credit_mint,
        small_credit_enabled,
        small_credit_slash_authority,
        small_credit_slash_sequence,
        tier_configs,
        reserved_tail
    );
    layout!(SlashSmallCreditsArgs, amount, sequence);
    layout!(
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
    layout!(
        CloseBundleVerifierPageV4Args,
        page_index,
        disputed,
        _reserved
    );
    layout!(
        AuthorizeBundleDisputeEvidenceV4Args,
        verification_hash,
        page_hashes,
        quorum_verifier_bitmap,
        _reserved
    );
    layout!(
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
    layout!(
        PostBundlePricingArgs,
        page_index,
        pricing_entry_count,
        _reserved,
        pricing_entries
    );
    layout!(
        BundleJobPricingV4,
        job_id,
        max_output_tokens,
        price_per_output_token
    );
    layout!(PostFluxBundlePricingArgs, pricing, flux);
    layout!(FluxPagePricing, job_bitmap, _reserved, micro_lamports);
    layout!(
        FluxEscrowAward,
        lamports,
        micro_lamports,
        has_flux_pricing,
        claimed,
        _reserved
    );
    layout!(
        BundleEscrowLifecycleV4Data,
        expected_page_count,
        allocated_page_bitmap,
        dispute_round_bytes,
        small_credit_mint,
        small_credit_amount
    );
    layout!(
        BundleEscrowPricingV4Data,
        pricing_posted_page_bitmap,
        pricing_sealed,
        _reserved0,
        pricing_commitment
    );
    layout!(
        BundleVerifierPageLifecycleV4Data,
        input_tokens,
        funder,
        settlement_deadline_slot
    );
    layout!(
        BundleVerifierPagePricingV4Data,
        pricing_entry_count,
        _reserved0,
        pricing_entries
    );
    layout!(
        BundleDisputeEvidenceV4Data,
        verification_hash,
        page_hashes,
        authorized,
        bond_disposition,
        dispute_round,
        _reserved
    );
    layout!(SealBundlePricingArgs, _reserved);
    layout!(
        CommitAuctionSettlementV3Args,
        auction_hash,
        winner_node_pubkey
    );
    layout!(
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
    layout!(CommitSmallAuctionSettlementV4Args, auction_hash);
}

#[test]
fn flux_finalization_encodes_the_signed_remainder() {
    let payout = api::FinalizeBundleVerificationV2Args {
        verification_hash: [0x66; 32],
        accepted_output_tokens: u64::MAX,
        winner_payout_lamports: 1 << 63,
        verdict: api::VerificationVerdictV2::Rejected,
        quorum_verifier_bitmap: 0b101,
        _reserved: [0; 6],
    };
    for remainder in [0u32, 123_456] {
        let [a, b, c, d] = remainder.to_le_bytes();
        let described = api::idl::FinalizeBundleVerificationV2Args {
            verification_hash: payout.verification_hash,
            accepted_output_tokens: payout.accepted_output_tokens,
            winner_payout_lamports: payout.winner_payout_lamports,
            verdict: 2,
            quorum_verifier_bitmap: 0b101,
            reserved: [1, a, b, c, d, 0],
        };
        let mut data = vec![AuctionInstruction::FinalizeBundleVerificationV2 as u8];
        described.serialize(&mut data).unwrap();
        assert_eq!(data, payout.with_flux_remainder(remainder).to_bytes());
    }
}

fn assert_fixed_accounts(
    shank: &Value,
    codama: &Value,
    name: &str,
    expected: &[(&str, (bool, bool))],
) {
    for (instructions, writable_flag) in [
        (&shank["instructions"], "isMut"),
        (&codama["program"]["instructions"], "isWritable"),
    ] {
        let accounts: Vec<_> = instruction(instructions, name)["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|account| account["isOptional"] != true)
            .collect();
        assert_eq!(accounts.len(), expected.len(), "{name}");
        for (account, &(field, (signer, writable))) in accounts.iter().zip(expected) {
            let name_matches = account["name"]
                .as_str()
                .unwrap()
                .eq_ignore_ascii_case(&field.replace('_', ""));
            assert!(name_matches, "{name}.{field} found {}", account["name"]);
            assert_eq!(account["isSigner"], signer, "{name}.{field}");
            assert_eq!(account[writable_flag], writable, "{name}.{field}");
            assert!(
                !account["isOptional"].as_bool().unwrap_or(false),
                "{name}.{field}"
            );
        }
    }
}

#[test]
fn fixed_accounts_match_rust_order_and_permissions() {
    let (idl, codama) = idls();
    const READ: (bool, bool) = (false, false);
    const WRITE: (bool, bool) = (false, true);
    const SIGN: (bool, bool) = (true, false);
    const SIGN_WRITE: (bool, bool) = (true, true);
    // Construct the Rust account list by field name, then compare its iteration order to each IDL.
    macro_rules! check {
        ($ix:ident, $accounts:ident { $($field:ident: $flags:ident),+ $(,)? } $(, $pages:ident)? $(,)?) => {{
            let accounts = api::$accounts {
                $($field: &(stringify!($field), $flags)),+,
                $($pages: &[],)?
            };
            let ordered: Vec<_> = accounts.iter().copied().collect();
            assert_fixed_accounts(&idl, &codama, stringify!($ix), &ordered);
        }};
    }
    check!(
        SlashSmallCredits,
        SlashSmallCreditsAccounts {
            slash_authority: SIGN,
            config_policy: WRITE,
            mint: WRITE,
            token_account: WRITE,
            token_program: READ,
        }
    );
    check!(
        OpenBundleEscrowV4,
        OpenBundleEscrowV2Accounts {
            payer: SIGN_WRITE,
            bundle_escrow: WRITE,
            config_policy: READ,
            system_program: READ,
        }
    );
    check!(
        CloseBundleVerifierPageV4,
        CloseBundleVerifierPageV4Accounts {
            funder: WRITE,
            bundle_escrow: WRITE,
            bundle_verifier_page: WRITE,
        }
    );
    check!(
        AuthorizeBundleDisputeEvidenceV4,
        AuthorizeBundleDisputeEvidenceV4Accounts {
            submitter: SIGN,
            bundle_escrow: READ,
            bundle_verification_dispute: WRITE,
            instructions_sysvar: READ,
        }
    );
    check!(
        ClaimSmallCreditsV4,
        ClaimSmallCreditsV4Accounts {
            bundle_escrow: WRITE,
            config_policy: READ,
            mint: WRITE,
            token_account: WRITE,
            token_program: READ,
        }
    );
    check!(
        OpenPricedBundleEscrowV4,
        OpenBundleEscrowV2Accounts {
            payer: SIGN_WRITE,
            bundle_escrow: WRITE,
            config_policy: READ,
            system_program: READ,
        }
    );
    check!(
        PostBundlePricing,
        PostBundlePricingAccounts {
            coordinator: SIGN,
            bundle_escrow: WRITE,
            bundle_verifier_page: WRITE,
        }
    );
    check!(
        SealBundlePricing,
        SealBundlePricingAccounts {
            coordinator: SIGN,
            bundle_escrow: WRITE,
        },
        bundle_verifier_pages
    );
    check!(
        CommitAuctionSettlementV3,
        CommitAuctionSettlementV3Accounts {
            coordinator: SIGN,
            bundle_escrow: WRITE,
            config_policy: READ,
            winner_vote_account: READ,
        }
    );
    check!(
        OpenSmallBundleEscrowV4,
        OpenSmallBundleEscrowV4Accounts {
            payer: SIGN_WRITE,
            bundle_escrow: WRITE,
            config_policy: READ,
            system_program: READ,
        }
    );
    check!(
        CommitSmallAuctionSettlementV4,
        CommitSmallAuctionSettlementV4Accounts {
            coordinator: SIGN,
            bundle_escrow: WRITE,
            config_policy: READ,
        }
    );
    check!(
        ClaimBundleRefund,
        ClaimBundleRefundAccounts {
            bundle_escrow: WRITE,
            requester_refund_recipient: WRITE,
        }
    );
    check!(
        WithdrawFluxEarnings,
        WithdrawFluxEarningsAccounts {
            miner: SIGN_WRITE,
            miner_balance: WRITE,
        }
    );

    for (name, optional, writable) in [
        ("claimVerifierLstakeV2", true, true),
        ("sealBundlePricing", false, false),
    ] {
        let ix = instruction(&codama["program"]["instructions"], name);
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
fn optional_accounts_form_an_ordered_trailing_group() {
    let (shank, codama) = idls();
    for (name, tail) in [
        ("OpenPricedBundleEscrowV4", &[("refundRecipient", true)][..]),
        (
            "CommitAuctionSettlementV2",
            &[("auctionVerifiers", false), ("slotHashes", false)][..],
        ),
        (
            "PostBundleResultV2",
            &[
                ("bundleVerifierPage", true),
                ("bundleVerificationDispute", false),
            ],
        ),
        (
            "DisputeBundleVerificationV2",
            &[("auctionVerifiers", false)],
        ),
        (
            "SelectBundleVerifiersV2",
            &[("selectionAccount", true), ("bondRefundRecipient", true)],
        ),
        ("SetConfigPolicyV2", &[("mint", false)][..]),
    ] {
        let codama_ix = instruction(&codama["program"]["instructions"], name);
        assert_eq!(codama_ix["optionalAccountStrategy"], "omitted");
        for (ix, writable) in [
            (instruction(&shank["instructions"], name), "isMut"),
            (codama_ix, "isWritable"),
        ] {
            let accounts = ix["accounts"].as_array().unwrap();
            let (fixed, optional) = accounts.split_at(accounts.len() - tail.len());
            assert!(fixed
                .iter()
                .all(|account| !account["isOptional"].as_bool().unwrap_or(false)));
            for (account, &(field, is_writable)) in optional.iter().zip(tail) {
                assert_eq!(account["name"], field);
                assert_eq!(account["isOptional"], true);
                assert_eq!(account["isSigner"], false);
                assert_eq!(account[writable], is_writable);
            }
        }
    }
}

#[test]
fn independent_claims_can_omit_the_wallet_in_front_of_a_required_account() {
    let (shank, codama) = idls();
    for (name, fields, wallet) in [
        (
            "ClaimFluxEarnings",
            &[
                "payer",
                "bundleEscrow",
                "minerBalance",
                "requesterRefundRecipient",
                "systemProgram",
            ][..],
            "requesterRefundRecipient",
        ),
        (
            "ClaimDisputeBond",
            &[
                "bundleVerificationDispute",
                "bondRefundRecipient",
                "incinerator",
            ][..],
            "bondRefundRecipient",
        ),
    ] {
        assert_eq!(
            instruction(&codama["program"]["instructions"], name)["optionalAccountStrategy"],
            "omitted"
        );
        for (table, writable) in [
            (&shank["instructions"], "isMut"),
            (&codama["program"]["instructions"], "isWritable"),
        ] {
            let accounts = instruction(table, name)["accounts"].as_array().unwrap();
            assert_eq!(accounts.len(), fields.len());
            for (account, &field) in accounts.iter().zip(fields) {
                assert_eq!(account["name"], field);
                assert_eq!(
                    account["isOptional"].as_bool().unwrap_or(false),
                    field == wallet
                );
                assert_eq!(account["isSigner"], field == "payer");
                assert_eq!(account[writable], field != "systemProgram");
            }
        }
    }
}

#[test]
fn idl_marks_readonly_accounts_and_optional_policy_mint() {
    let (shank, codama) = idls();
    let readonly_policy_instructions = [
        "openBundleEscrowV2",
        "openBundleEscrowV4",
        "openPricedBundleEscrowV4",
        "commitAuctionSettlementV2",
        "postBundleResultV2",
        "finalizeBundleVerificationV2",
        "claimWinnerLstakeV2",
        "claimVerifierLstakeV2",
        "expireBundleEscrowV2",
        "disputeBundleVerificationV2",
    ];
    for name in readonly_policy_instructions {
        let shank_ix = instruction(&shank["instructions"], name);
        let shank_policy = shank_ix["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|acc| acc["name"] == "configPolicy")
            .unwrap_or_else(|| panic!("Shank {name} missing configPolicy"));
        assert_eq!(
            shank_policy["isMut"], false,
            "Shank {name}.configPolicy must be read-only"
        );

        let codama_ix = instruction(&codama["program"]["instructions"], name);
        let codama_policy = codama_ix["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|acc| acc["name"] == "configPolicy")
            .unwrap_or_else(|| panic!("Codama {name} missing configPolicy"));
        assert_eq!(
            codama_policy["isWritable"], false,
            "Codama {name}.configPolicy must be read-only"
        );
    }

    for field in ["winnerNode", "requesterRefundRecipient"] {
        let shank_acc = instruction(&shank["instructions"], "finalizeBundleVerificationV2")
            ["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|acc| acc["name"] == field)
            .unwrap();
        assert_eq!(
            shank_acc["isMut"], false,
            "Shank finalizeBundleVerificationV2.{field} must be read-only"
        );

        let codama_acc = instruction(
            &codama["program"]["instructions"],
            "finalizeBundleVerificationV2",
        )["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|acc| acc["name"] == field)
            .unwrap();
        assert_eq!(
            codama_acc["isWritable"], false,
            "Codama finalizeBundleVerificationV2.{field} must be read-only"
        );
    }

    let shank_set_policy = instruction(&shank["instructions"], "setConfigPolicyV2");
    let shank_mint = shank_set_policy["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|acc| acc["name"] == "mint");
    assert!(
        shank_mint.is_some(),
        "Shank setConfigPolicyV2 must declare optional mint account"
    );
    let shank_mint = shank_mint.unwrap();
    assert_eq!(shank_mint["isOptional"], true);
    assert_eq!(shank_mint["isMut"], false);

    let codama_set_policy = instruction(&codama["program"]["instructions"], "setConfigPolicyV2");
    assert_eq!(codama_set_policy["optionalAccountStrategy"], "omitted");
    let codama_mint = codama_set_policy["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|acc| acc["name"] == "mint")
        .expect("Codama setConfigPolicyV2 must declare optional mint account");
    assert_eq!(codama_mint["isOptional"], true);
    assert_eq!(codama_mint["isWritable"], false);
}
