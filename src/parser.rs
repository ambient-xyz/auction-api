//! Auction instruction decoding and JSON formatting for off-chain callers.

use {
    crate::instruction::{
        AuctionInstruction, AuthorizeBundleDisputeEvidenceV4Args, ClaimBundleRefundArgs,
        ClaimDisputeBondAccounts, ClaimDisputeBondArgs, ClaimFluxEarningsArgs,
        ClaimFluxEarningsToBalanceAccounts, ClaimSmallCreditsV4Args, ClaimVerifierLstakeV2Args,
        ClaimWinnerLstakeV2Args, CloseBundleVerifierPageV4Args, CommitAuctionSettlementV2Args,
        CommitAuctionSettlementV3Args, CommitSmallAuctionSettlementV4Args,
        DisputeBundleVerificationV2Args, ExpireBundleEscrowV2Args,
        FinalizeBundleVerificationV2Args, InitBundleVerifierPageV2Args,
        InitConfigPolicySmallV3Args, InitConfigPolicyV2Args, OpenBundleEscrowV2Args,
        OpenBundleEscrowV4Args, OpenPricedBundleEscrowV4Args, OpenSmallBundleEscrowV4Args,
        PostBundlePricingArgs, PostBundleResultV2Args, PostBundleResultV3Args,
        PostFluxBundlePricingArgs, SealBundlePricingArgs, SelectBundleVerifiersV2Args,
        SetConfigPolicySmallV3Args, SetConfigPolicyV2Args, SlashSmallCreditsArgs,
        WithdrawFluxEarningsArgs,
    },
    crate::{
        BundleVerificationDisputeV2Kind, ConfigPolicyV2AuthorityKind, ConfigPolicyV2Flag,
        ConfigPolicyV2Flags, ConfigPolicyV2PatchKind, RequestTier, RequestTierConfigV2,
        VerificationVerdictV2,
    },
    base64::{prelude::BASE64_STANDARD, Engine as _},
    bytemuck::{try_pod_read_unaligned, Zeroable},
    serde::{Deserialize, Serialize},
    serde_json::{json, Value},
    std::mem::size_of,
};

/// An auction instruction formatted for JSON output.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ParsedInstruction {
    /// The instruction name used in RPC responses.
    #[serde(rename = "type")]
    pub instruction_type: String,
    /// The named instruction arguments and account addresses.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub info: Value,
}

/// An instruction cannot be decoded or has incompatible accounts.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ParseInstructionError {
    /// The instruction data does not match a supported format.
    #[error("auction instruction not parsable")]
    InstructionNotParsable,
    /// The accounts or instruction number do not match a supported instruction.
    #[error("auction instruction key mismatch")]
    InstructionKeyMismatch,
}

/// Formats auction instruction data and resolved account addresses as JSON fields.
///
/// `data` includes the instruction number. `accounts` contains addresses in
/// instruction order, including duplicates and optional accounts. This parser
/// ignores the six bytes reserved by historical finalization instructions.
///
/// # Errors
/// Returns an error for unsupported or malformed data, or incompatible accounts.
pub fn parse_instruction(
    data: &[u8],
    accounts: &[[u8; 32]],
) -> Result<ParsedInstruction, ParseInstructionError> {
    parse_instruction_inner(data, accounts, false)
}

/// Parses instructions from a program version that supports exact Flux payouts.
///
/// This reads the Flux fraction from finalization bytes that older versions
/// ignored. Use [`parse_instruction`] for historical or unknown versions.
///
/// # Errors
/// Returns the same errors as [`parse_instruction`] and rejects malformed Flux fractions.
pub fn parse_instruction_with_flux(
    data: &[u8],
    accounts: &[[u8; 32]],
) -> Result<ParsedInstruction, ParseInstructionError> {
    parse_instruction_inner(data, accounts, true)
}

fn set_field(info: &mut Value, key: &str, value: Value) {
    if let Value::Object(map) = info {
        map.insert(key.to_owned(), value);
    }
}

fn parse_instruction_inner(
    data: &[u8],
    accounts: &[[u8; 32]],
    decode_flux_remainder: bool,
) -> Result<ParsedInstruction, ParseInstructionError> {
    let (discriminator, payload) = data
        .split_first()
        .ok_or(ParseInstructionError::InstructionNotParsable)?;
    if accounts.is_empty() {
        return Err(ParseInstructionError::InstructionKeyMismatch);
    }
    let auction_instruction: AuctionInstruction = match AuctionInstruction::try_from(*discriminator)
    {
        Ok(inst) => inst,
        Err(_) => {
            return Err(ParseInstructionError::InstructionKeyMismatch);
        }
    };
    match auction_instruction {
        AuctionInstruction::OpenBundleEscrowV2 => {
            let [payer, bundle_escrow, config_policy, system_program, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let open = read_auction_instruction::<OpenBundleEscrowV2Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "open_bundle_escrow_v2".to_string(),
                info: json!({
                    "payer": pubkey(payer),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "config_policy": pubkey(config_policy),
                    "system_program": pubkey(system_program),
                    "bundle_version": open.bundle_version,
                    "reward_tier": request_tier(open.reward_tier),
                    "bundle_hash": BASE64_STANDARD.encode(open.bundle_hash),
                    "coordinator": pubkey(&open.coordinator),
                    "requester_refund_recipient": pubkey(&open.requester_refund_recipient),
                    "total_input_tokens": open.total_input_tokens,
                    "max_output_tokens": open.max_output_tokens,
                    "escrow_lamports": open.escrow_lamports,
                }),
            })
        }
        AuctionInstruction::CommitAuctionSettlementV2 => {
            let (coordinator, bundle_escrow, config_policy, winner_vote_account, selection) =
                match accounts {
                    [coordinator, bundle_escrow, config_policy, winner_vote_account] => (
                        coordinator,
                        bundle_escrow,
                        config_policy,
                        winner_vote_account,
                        None,
                    ),
                    [coordinator, bundle_escrow, config_policy, winner_vote_account, auction_verifiers, slot_hashes] => {
                        (
                            coordinator,
                            bundle_escrow,
                            config_policy,
                            winner_vote_account,
                            Some((auction_verifiers, slot_hashes)),
                        )
                    }
                    _ => return Err(ParseInstructionError::InstructionKeyMismatch),
                };
            let commit = read_auction_instruction::<CommitAuctionSettlementV2Args>(payload)?;
            let mut info = json!({
                "coordinator": pubkey(coordinator),
                "bundle_escrow": pubkey(bundle_escrow),
                "config_policy": pubkey(config_policy),
                "winner_vote_account": pubkey(winner_vote_account),
                "auction_hash": BASE64_STANDARD.encode(commit.auction_hash),
                "winner_node_pubkey": pubkey(&commit.winner_node_pubkey),
                "clearing_price_per_output_token": commit.clearing_price_per_output_token,
            });
            if let Some((auction_verifiers, slot_hashes)) = selection {
                set_field(
                    &mut info,
                    "auction_verifiers",
                    json!(pubkey(auction_verifiers)),
                );
                set_field(&mut info, "slot_hashes", json!(pubkey(slot_hashes)));
            }
            Ok(ParsedInstruction {
                instruction_type: "commit_auction_settlement_v2".to_string(),
                info,
            })
        }
        AuctionInstruction::PostBundleResultV2 => {
            let (post, input_tokens) = if payload.len() == size_of::<PostBundleResultV3Args>() {
                let post = read_auction_instruction::<PostBundleResultV3Args>(payload)?;
                (post.post, Some(post.input_tokens))
            } else {
                (
                    read_auction_instruction::<PostBundleResultV2Args>(payload)?,
                    None,
                )
            };
            let (authority, bundle_escrow, config_policy, page, dispute) = match accounts {
                [authority, bundle_escrow, config_policy] => {
                    (authority, bundle_escrow, config_policy, None, None)
                }
                [authority, bundle_escrow, config_policy, page] => {
                    (authority, bundle_escrow, config_policy, Some(page), None)
                }
                [authority, bundle_escrow, config_policy, page, dispute] => (
                    authority,
                    bundle_escrow,
                    config_policy,
                    Some(page),
                    Some(dispute),
                ),
                _ => return Err(ParseInstructionError::InstructionKeyMismatch),
            };
            let mut info = json!({
                "authority": pubkey(authority),
                "bundle_escrow": pubkey(bundle_escrow),
                "config_policy": pubkey(config_policy),
                "bundle_verifier_page": page.map(pubkey),
                "result_hash": BASE64_STANDARD.encode(post.result_hash),
                "posted_output_tokens": post.posted_output_tokens,
                "page_index": post.page_index,
                "page_entry_count": post.page_entry_count,
                "page_entries": post.page_entries
                    .iter()
                    .take(usize::from(post.page_entry_count).min(post.page_entries.len()))
                    .map(parse_page_entry)
                    .collect::<Vec<_>>(),
            });
            if let Some(input_tokens) = input_tokens {
                set_field(&mut info, "input_tokens", json!(input_tokens));
            }
            if let Some(dispute) = dispute {
                set_field(
                    &mut info,
                    "bundle_verification_dispute",
                    json!(pubkey(dispute)),
                );
            }
            Ok(ParsedInstruction {
                instruction_type: "post_bundle_result_v2".to_string(),
                info,
            })
        }
        AuctionInstruction::FinalizeBundleVerificationV2 => {
            let [coordinator, bundle_escrow, winner_node, requester_refund_recipient, instructions_sysvar, config_policy, pages @ ..] =
                accounts
            else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let finalize = read_auction_instruction::<FinalizeBundleVerificationV2Args>(payload)?;
            let mut info = json!({
                "coordinator": pubkey(coordinator),
                "bundle_escrow": pubkey(bundle_escrow),
                "winner_node": pubkey(winner_node),
                "requester_refund_recipient": pubkey(requester_refund_recipient),
                "instructions_sysvar": pubkey(instructions_sysvar),
                "config_policy": pubkey(config_policy),
                "bundle_verifier_pages": pages.iter().map(pubkey).collect::<Vec<_>>(),
                "verification_hash": BASE64_STANDARD.encode(finalize.verification_hash),
                "accepted_output_tokens": finalize.accepted_output_tokens,
                "winner_payout_lamports": finalize.winner_payout_lamports,
                "verdict": verification_verdict(finalize.verdict),
                "quorum_verifier_bitmap": finalize.quorum_verifier_bitmap,
            });
            if decode_flux_remainder {
                if let Some(micro) = finalize
                    .flux_remainder()
                    .ok_or(ParseInstructionError::InstructionNotParsable)?
                {
                    set_field(&mut info, "winner_payout_micro_lamports", json!(micro));
                }
            }
            Ok(ParsedInstruction {
                instruction_type: "finalize_bundle_verification_v2".to_string(),
                info,
            })
        }
        AuctionInstruction::WithdrawFluxEarnings => {
            let [miner, miner_balance, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            read_auction_instruction::<WithdrawFluxEarningsArgs>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "withdraw_flux_earnings".to_string(),
                info: json!({
                    "miner": pubkey(miner),
                    "miner_balance": pubkey(miner_balance),
                }),
            })
        }
        AuctionInstruction::ClaimFluxEarnings => {
            let claim = ClaimFluxEarningsToBalanceAccounts::try_from(accounts)
                .map_err(|_| ParseInstructionError::InstructionKeyMismatch)?;
            read_auction_instruction::<ClaimFluxEarningsArgs>(payload)?;
            let mut info = json!({
                "payer": pubkey(claim.payer),
                "bundle_escrow": pubkey(claim.bundle_escrow),
                "miner_balance": pubkey(claim.miner_balance),
                "system_program": pubkey(claim.system_program),
            });
            if let Some(refund) = claim.requester_refund_recipient {
                set_field(
                    &mut info,
                    "requester_refund_recipient",
                    json!(pubkey(refund)),
                );
            }
            Ok(ParsedInstruction {
                instruction_type: "claim_flux_earnings".to_string(),
                info,
            })
        }
        AuctionInstruction::ClaimBundleRefund => {
            let [bundle_escrow, requester_refund_recipient, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            read_auction_instruction::<ClaimBundleRefundArgs>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "claim_bundle_refund".to_string(),
                info: json!({
                    "bundle_escrow": pubkey(bundle_escrow),
                    "requester_refund_recipient": pubkey(requester_refund_recipient),
                }),
            })
        }
        AuctionInstruction::ClaimDisputeBond => {
            let claim = ClaimDisputeBondAccounts::try_from(accounts)
                .map_err(|_| ParseInstructionError::InstructionKeyMismatch)?;
            read_auction_instruction::<ClaimDisputeBondArgs>(payload)?;
            let mut info = json!({
                "bundle_verification_dispute": pubkey(claim.bundle_verification_dispute),
                "incinerator": pubkey(claim.incinerator),
            });
            if let Some(refund) = claim.bond_refund_recipient {
                set_field(&mut info, "bond_refund_recipient", json!(pubkey(refund)));
            }
            Ok(ParsedInstruction {
                instruction_type: "claim_dispute_bond".to_string(),
                info,
            })
        }
        AuctionInstruction::ClaimWinnerLstakeV2 => {
            let [bundle_escrow, winner_vote_account, vote_program, vote_authority, config_policy, ..] =
                accounts
            else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            read_auction_instruction::<ClaimWinnerLstakeV2Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "claim_winner_lstake_v2".to_string(),
                info: json!({
                    "bundle_escrow": pubkey(bundle_escrow),
                    "winner_vote_account": pubkey(winner_vote_account),
                    "vote_program": pubkey(vote_program),
                    "vote_authority": pubkey(vote_authority),
                    "config_policy": pubkey(config_policy),
                }),
            })
        }
        AuctionInstruction::ClaimVerifierLstakeV2 => {
            let [bundle_escrow, verifier_vote_account, vote_program, vote_authority, config_policy, pages @ ..] =
                accounts
            else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            read_auction_instruction::<ClaimVerifierLstakeV2Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "claim_verifier_lstake_v2".to_string(),
                info: json!({
                    "bundle_escrow": pubkey(bundle_escrow),
                    "verifier_vote_account": pubkey(verifier_vote_account),
                    "vote_program": pubkey(vote_program),
                    "vote_authority": pubkey(vote_authority),
                    "config_policy": pubkey(config_policy),
                    "bundle_verifier_pages": pages.iter().map(pubkey).collect::<Vec<_>>(),
                }),
            })
        }
        AuctionInstruction::ExpireBundleEscrowV2 => {
            let (bundle_escrow, requester_refund_recipient, config_policy, dispute_pair, winner) =
                match accounts {
                    [bundle_escrow, requester_refund_recipient, config_policy] => (
                        bundle_escrow,
                        requester_refund_recipient,
                        config_policy,
                        None,
                        None,
                    ),
                    [bundle_escrow, requester_refund_recipient, config_policy, dispute, bond_refund] => {
                        (
                            bundle_escrow,
                            requester_refund_recipient,
                            config_policy,
                            Some((dispute, bond_refund)),
                            None,
                        )
                    }
                    [bundle_escrow, requester_refund_recipient, config_policy, dispute, bond_refund, winner_node] => {
                        (
                            bundle_escrow,
                            requester_refund_recipient,
                            config_policy,
                            Some((dispute, bond_refund)),
                            Some(winner_node),
                        )
                    }
                    _ => return Err(ParseInstructionError::InstructionKeyMismatch),
                };
            read_auction_instruction::<ExpireBundleEscrowV2Args>(payload)?;
            let mut info = json!({
                "bundle_escrow": pubkey(bundle_escrow),
                "requester_refund_recipient": pubkey(requester_refund_recipient),
                "config_policy": pubkey(config_policy),
            });
            if let Some((dispute, bond_refund)) = dispute_pair {
                set_field(
                    &mut info,
                    "bundle_verification_dispute",
                    json!(pubkey(dispute)),
                );
                set_field(
                    &mut info,
                    "bond_refund_recipient",
                    json!(pubkey(bond_refund)),
                );
            }
            if let Some(winner_node) = winner {
                set_field(&mut info, "winner_node", json!(pubkey(winner_node)));
            }
            Ok(ParsedInstruction {
                instruction_type: "expire_bundle_escrow_v2".to_string(),
                info,
            })
        }
        AuctionInstruction::InitConfigPolicyV2 => {
            let [authority, config_policy, system_program, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let historical = payload.len() == size_of::<InitConfigPolicySmallV3Args>();
            let init = if historical {
                let old = read_auction_instruction::<InitConfigPolicySmallV3Args>(payload)?;
                InitConfigPolicyV2Args {
                    config_policy_lamports: old.config_policy_lamports,
                    initial_admin_authority: old.initial_admin_authority,
                    service_authority: old.service_authority,
                    policy_flags: old.policy_flags,
                    minimum_bundle_auction_pairs: old.minimum_bundle_auction_pairs,
                    max_auction_credits_per_update: old.max_auction_credits_per_update,
                    v2_verifiers_per_auction: old.v2_verifiers_per_auction,
                    v2_verifier_quorum: old.v2_verifier_quorum,
                    tier_configs: old.tier_configs,
                    ..InitConfigPolicyV2Args::zeroed()
                }
            } else {
                read_auction_instruction::<InitConfigPolicyV2Args>(payload)?
            };
            let mut info = json!({
                "authority": pubkey(authority),
                "config_policy": pubkey(config_policy),
                "system_program": pubkey(system_program),
                "config_policy_lamports": init.config_policy_lamports,
                "initial_admin_authority": auction_pubkey(init.initial_admin_authority),
                "service_authority": auction_pubkey(init.service_authority),
                "policy_flags": config_policy_flags(init.policy_flags),
                "minimum_bundle_auction_pairs": init.minimum_bundle_auction_pairs,
                "max_auction_credits_per_update": init.max_auction_credits_per_update,
                "v2_verifiers_per_auction": init.v2_verifiers_per_auction,
                "v2_verifier_quorum": init.v2_verifier_quorum,
                "tier_configs": init.tier_configs.iter().map(request_tier_config).collect::<Vec<_>>(),
            });
            if !historical {
                set_field(
                    &mut info,
                    "missed_verification_dispute_window_slots",
                    json!(init.missed_verification_dispute_window_slots),
                );
                set_field(
                    &mut info,
                    "dispute_verification_window_slots",
                    json!(init.dispute_verification_window_slots),
                );
                set_field(
                    &mut info,
                    "paid_verification_dispute_window_slots",
                    json!(init.paid_verification_dispute_window_slots),
                );
                set_field(
                    &mut info,
                    "paid_verification_dispute_bond_lamports",
                    json!(init.paid_verification_dispute_bond_lamports),
                );
            }
            Ok(ParsedInstruction {
                instruction_type: "init_config_policy_v2".to_string(),
                info,
            })
        }
        AuctionInstruction::SetConfigPolicyV2 => {
            let (authority, config_policy, mint) = match accounts {
                [authority, config_policy] => (authority, config_policy, None),
                [authority, config_policy, mint] => (authority, config_policy, Some(mint)),
                _ => return Err(ParseInstructionError::InstructionKeyMismatch),
            };
            let (set, small_credit_enabled) =
                if payload.len() == size_of::<SetConfigPolicySmallV3Args>() {
                    let old = read_auction_instruction::<SetConfigPolicySmallV3Args>(payload)?;
                    (
                        SetConfigPolicyV2Args {
                            patch_kind: old.patch_kind,
                            authority_kind: old.authority_kind,
                            authority_index: old.authority_index,
                            v2_verifiers_per_auction: old.v2_verifiers_per_auction,
                            v2_verifier_quorum: old.v2_verifier_quorum,
                            tier: old.tier,
                            policy_flags: old.policy_flags,
                            max_auction_credits_per_update: old.max_auction_credits_per_update,
                            authority: old.authority,
                            tier_config: old.tier_config,
                            ..SetConfigPolicyV2Args::zeroed()
                        },
                        Some(old.small_credit_enabled),
                    )
                } else {
                    (
                        read_auction_instruction::<SetConfigPolicyV2Args>(payload)?,
                        None,
                    )
                };
            let mut info = json!({
                "authority": pubkey(authority),
                "config_policy": pubkey(config_policy),
                "patch_kind": config_policy_patch_kind(set.patch_kind, small_credit_enabled.is_some()),
                "authority_kind": config_policy_authority_kind(set.authority_kind),
                "authority_index": set.authority_index,
                "v2_verifiers_per_auction": set.v2_verifiers_per_auction,
                "v2_verifier_quorum": set.v2_verifier_quorum,
                "tier": request_tier(set.tier),
                "policy_flags": config_policy_flags(set.policy_flags),
                "max_auction_credits_per_update": set.max_auction_credits_per_update,
                "authority_pubkey": auction_pubkey(set.authority),
                "tier_config": request_tier_config(&set.tier_config),
            });
            if let Some(mint) = mint {
                set_field(&mut info, "mint", json!(pubkey(mint)));
            }
            if let Some(enabled) = small_credit_enabled {
                if set.patch_kind == ConfigPolicyV2PatchKind::SMALL_CREDIT_SETTINGS {
                    set_field(&mut info, "small_credit_enabled", json!(enabled));
                }
            } else {
                set_field(
                    &mut info,
                    "missed_verification_dispute_window_slots",
                    json!(set.missed_verification_dispute_window_slots),
                );
                set_field(
                    &mut info,
                    "dispute_verification_window_slots",
                    json!(set.dispute_verification_window_slots),
                );
                set_field(
                    &mut info,
                    "paid_verification_dispute_window_slots",
                    json!(set.paid_verification_dispute_window_slots),
                );
                set_field(
                    &mut info,
                    "paid_verification_dispute_bond_lamports",
                    json!(set.paid_verification_dispute_bond_lamports),
                );
                if set.patch_kind == ConfigPolicyV2PatchKind::PAID_DISPUTE_BOND_RATE {
                    set_field(
                        &mut info,
                        "paid_dispute_bond_bps",
                        json!(set.paid_dispute_bond_bps()),
                    );
                }
            }
            Ok(ParsedInstruction {
                instruction_type: "set_config_policy_v2".to_string(),
                info,
            })
        }
        AuctionInstruction::InitBundleVerifierPageV2 => {
            let [payer, bundle_escrow, bundle_verifier_page, system_program, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let init = read_auction_instruction::<InitBundleVerifierPageV2Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "init_bundle_verifier_page_v2".to_string(),
                info: json!({
                    "payer": pubkey(payer),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "bundle_verifier_page": pubkey(bundle_verifier_page),
                    "system_program": pubkey(system_program),
                    "bundle_verifier_page_lamports": init.bundle_verifier_page_lamports,
                    "page_index": init.page_index,
                }),
            })
        }
        AuctionInstruction::DisputeBundleVerificationV2 => {
            let (
                dispute_payer,
                bundle_escrow,
                bundle_verification_dispute,
                bond_refund_recipient,
                config_policy,
                system_program,
                auction_verifiers,
            ) = match accounts {
                [dispute_payer, bundle_escrow, bundle_verification_dispute, bond_refund_recipient, config_policy, system_program] => {
                    (
                        dispute_payer,
                        bundle_escrow,
                        bundle_verification_dispute,
                        bond_refund_recipient,
                        config_policy,
                        system_program,
                        None,
                    )
                }
                [dispute_payer, bundle_escrow, bundle_verification_dispute, bond_refund_recipient, config_policy, system_program, auction_verifiers] => {
                    (
                        dispute_payer,
                        bundle_escrow,
                        bundle_verification_dispute,
                        bond_refund_recipient,
                        config_policy,
                        system_program,
                        Some(auction_verifiers),
                    )
                }
                _ => return Err(ParseInstructionError::InstructionKeyMismatch),
            };
            let (dispute, round) = DisputeBundleVerificationV2Args::decode_with_round(payload)
                .map_err(|_| ParseInstructionError::InstructionNotParsable)?;
            let kind = match dispute.kind {
                BundleVerificationDisputeV2Kind::Unset => "unset",
                BundleVerificationDisputeV2Kind::MissedVerification => "missed_verification",
                BundleVerificationDisputeV2Kind::PaidVerdictDispute => "paid_verdict_dispute",
                _ => "unknown",
            };
            let mut info = json!({
                "dispute_payer": pubkey(dispute_payer),
                "bundle_escrow": pubkey(bundle_escrow),
                "bundle_verification_dispute": pubkey(bundle_verification_dispute),
                "bond_refund_recipient": pubkey(bond_refund_recipient),
                "config_policy": pubkey(config_policy),
                "system_program": pubkey(system_program),
                "kind": {"name": kind, "value": u8::from(dispute.kind)},
            });
            if let Some(auction_verifiers) = auction_verifiers {
                set_field(
                    &mut info,
                    "auction_verifiers",
                    json!(pubkey(auction_verifiers)),
                );
            }
            if let Some(round) = round {
                set_field(&mut info, "dispute_round", json!(round));
            }
            Ok(ParsedInstruction {
                instruction_type: "dispute_bundle_verification_v2".to_string(),
                info,
            })
        }
        AuctionInstruction::SelectBundleVerifiersV2 => {
            let (bundle_escrow, auction_verifiers, slot_hashes, dispute, bond_refund) =
                match accounts {
                    [bundle_escrow, auction_verifiers, slot_hashes] => {
                        (bundle_escrow, auction_verifiers, slot_hashes, None, None)
                    }
                    [bundle_escrow, auction_verifiers, slot_hashes, dispute] => (
                        bundle_escrow,
                        auction_verifiers,
                        slot_hashes,
                        Some(dispute),
                        None,
                    ),
                    [bundle_escrow, auction_verifiers, slot_hashes, dispute, bond_refund] => (
                        bundle_escrow,
                        auction_verifiers,
                        slot_hashes,
                        Some(dispute),
                        Some(bond_refund),
                    ),
                    _ => return Err(ParseInstructionError::InstructionKeyMismatch),
                };
            read_auction_instruction::<SelectBundleVerifiersV2Args>(payload)?;
            let mut info = json!({
                "bundle_escrow": pubkey(bundle_escrow),
                "auction_verifiers": pubkey(auction_verifiers),
                "slot_hashes": pubkey(slot_hashes),
                "bundle_verification_dispute": dispute.map(pubkey),
            });
            if let Some(bond_refund) = bond_refund {
                set_field(
                    &mut info,
                    "bond_refund_recipient",
                    json!(pubkey(bond_refund)),
                );
            }
            Ok(ParsedInstruction {
                instruction_type: "select_bundle_verifiers_v2".to_string(),
                info,
            })
        }
        AuctionInstruction::SlashSmallCredits => {
            let [slash_authority, config_policy, mint, token_account, token_program, ..] = accounts
            else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let slash = read_auction_instruction::<SlashSmallCreditsArgs>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "slash_small_credits".to_string(),
                info: json!({
                    "slash_authority": pubkey(slash_authority),
                    "config_policy": pubkey(config_policy),
                    "mint": pubkey(mint),
                    "token_account": pubkey(token_account),
                    "token_program": pubkey(token_program),
                    "amount": slash.amount,
                    "sequence": slash.sequence,
                }),
            })
        }
        AuctionInstruction::OpenBundleEscrowV4 => {
            let [payer, bundle_escrow, config_policy, system_program, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let open = read_auction_instruction::<OpenBundleEscrowV4Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "open_bundle_escrow_v4".to_string(),
                info: json!({
                    "payer": pubkey(payer),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "config_policy": pubkey(config_policy),
                    "system_program": pubkey(system_program),
                    "bundle_version": open.bundle_version,
                    "reward_tier": request_tier(open.reward_tier),
                    "bundle_hash": BASE64_STANDARD.encode(open.bundle_hash),
                    "coordinator": pubkey(&open.coordinator),
                    "requester_refund_recipient": pubkey(&open.requester_refund_recipient),
                    "total_input_tokens": open.total_input_tokens,
                    "max_output_tokens": open.max_output_tokens,
                    "escrow_lamports": open.escrow_lamports,
                    "expected_page_count": open.expected_page_count,
                }),
            })
        }
        AuctionInstruction::CloseBundleVerifierPageV4 => {
            let [funder, bundle_escrow, bundle_verifier_page, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let close = read_auction_instruction::<CloseBundleVerifierPageV4Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "close_bundle_verifier_page_v4".to_string(),
                info: json!({
                    "funder": pubkey(funder),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "bundle_verifier_page": pubkey(bundle_verifier_page),
                    "page_index": close.page_index,
                    "disputed": close.disputed,
                }),
            })
        }
        AuctionInstruction::AuthorizeBundleDisputeEvidenceV4 => {
            let [submitter, bundle_escrow, bundle_verification_dispute, instructions_sysvar, ..] =
                accounts
            else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let authorize =
                read_auction_instruction::<AuthorizeBundleDisputeEvidenceV4Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "authorize_bundle_dispute_evidence_v4".to_string(),
                info: json!({
                    "submitter": pubkey(submitter),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "bundle_verification_dispute": pubkey(bundle_verification_dispute),
                    "instructions_sysvar": pubkey(instructions_sysvar),
                    "verification_hash": BASE64_STANDARD.encode(authorize.verification_hash),
                    "page_hashes": authorize.page_hashes.iter().map(|hash| BASE64_STANDARD.encode(hash)).collect::<Vec<_>>(),
                    "quorum_verifier_bitmap": authorize.quorum_verifier_bitmap,
                }),
            })
        }
        AuctionInstruction::ClaimSmallCreditsV4 => {
            let [bundle_escrow, config_policy, mint, token_account, token_program, ..] = accounts
            else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            read_auction_instruction::<ClaimSmallCreditsV4Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "claim_small_credits_v4".to_string(),
                info: json!({
                    "bundle_escrow": pubkey(bundle_escrow),
                    "config_policy": pubkey(config_policy),
                    "mint": pubkey(mint),
                    "token_account": pubkey(token_account),
                    "token_program": pubkey(token_program),
                }),
            })
        }
        AuctionInstruction::OpenPricedBundleEscrowV4 => {
            let (payer, bundle_escrow, config_policy, system_program, refund_recipient) =
                match accounts {
                    [payer, bundle_escrow, config_policy, system_program] => {
                        (payer, bundle_escrow, config_policy, system_program, None)
                    }
                    [payer, bundle_escrow, config_policy, system_program, refund_recipient] => (
                        payer,
                        bundle_escrow,
                        config_policy,
                        system_program,
                        Some(refund_recipient),
                    ),
                    _ => return Err(ParseInstructionError::InstructionKeyMismatch),
                };
            let open = read_auction_instruction::<OpenPricedBundleEscrowV4Args>(payload)?;
            let mut info = json!({
                "payer": pubkey(payer),
                "bundle_escrow": pubkey(bundle_escrow),
                "config_policy": pubkey(config_policy),
                "system_program": pubkey(system_program),
                "bundle_version": open.bundle_version,
                "reward_tier": request_tier(open.reward_tier),
                "bundle_hash": BASE64_STANDARD.encode(open.bundle_hash),
                "coordinator": pubkey(&open.coordinator),
                "requester_refund_recipient": pubkey(&open.requester_refund_recipient),
                "total_input_tokens": open.total_input_tokens,
                "max_output_tokens": open.max_output_tokens,
                "escrow_lamports": open.escrow_lamports,
                "expected_page_count": open.expected_page_count,
                "pricing_commitment": BASE64_STANDARD.encode(open.pricing_commitment),
            });
            if let Some(refund_recipient) = refund_recipient {
                set_field(
                    &mut info,
                    "refund_recipient",
                    json!(pubkey(refund_recipient)),
                );
            }
            Ok(ParsedInstruction {
                instruction_type: "open_priced_bundle_escrow_v4".to_string(),
                info,
            })
        }
        AuctionInstruction::PostBundlePricing => {
            let [coordinator, bundle_escrow, bundle_verifier_page, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };

            let (post, flux) = if payload.len() == size_of::<PostFluxBundlePricingArgs>() {
                let args = read_auction_instruction::<PostFluxBundlePricingArgs>(payload)?;
                if args.flux.job_bitmap == 0
                    || !args
                        .flux
                        .is_valid(usize::from(args.pricing.pricing_entry_count))
                {
                    return Err(ParseInstructionError::InstructionNotParsable);
                }
                (args.pricing, args.flux)
            } else {
                (
                    read_auction_instruction::<PostBundlePricingArgs>(payload)?,
                    crate::FluxPagePricing::default(),
                )
            };
            Ok(ParsedInstruction {
                instruction_type: "post_bundle_pricing".to_string(),
                info: json!({
                    "coordinator": pubkey(coordinator),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "bundle_verifier_page": pubkey(bundle_verifier_page),
                    "page_index": post.page_index,
                    "pricing_entry_count": post.pricing_entry_count,
                    "pricing_entries": post.pricing_entries.iter().take(usize::from(post.pricing_entry_count)).enumerate().map(|(i, entry)| {
                        let mut row = json!({
                            "job_id": auction_pubkey(entry.job_id),
                            "max_output_tokens": entry.max_output_tokens,
                        });
                        if flux.is_flux(i) {
                            set_field(&mut row, "flux_award_lamports", json!(entry.price_per_output_token));
                            set_field(
                                &mut row,
                                "flux_award_micro_lamports",
                                json!(flux.micro_lamports.get(i).copied().unwrap_or(0)),
                            );
                        } else {
                            set_field(&mut row, "price_per_output_token", json!(entry.price_per_output_token));
                        }
                        row
                    }).collect::<Vec<_>>(),
                }),
            })
        }
        AuctionInstruction::SealBundlePricing => {
            let [coordinator, bundle_escrow, pages @ ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            read_auction_instruction::<SealBundlePricingArgs>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "seal_bundle_pricing".to_string(),
                info: json!({
                    "coordinator": pubkey(coordinator),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "bundle_verifier_pages": pages.iter().map(pubkey).collect::<Vec<_>>(),
                }),
            })
        }
        AuctionInstruction::CommitAuctionSettlementV3 => {
            let [coordinator, bundle_escrow, config_policy, winner_vote_account, ..] = accounts
            else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let commit = read_auction_instruction::<CommitAuctionSettlementV3Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "commit_auction_settlement_v3".to_string(),
                info: json!({
                    "coordinator": pubkey(coordinator),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "config_policy": pubkey(config_policy),
                    "winner_vote_account": pubkey(winner_vote_account),
                    "auction_hash": BASE64_STANDARD.encode(commit.auction_hash),
                    "winner_node_pubkey": pubkey(&commit.winner_node_pubkey),
                }),
            })
        }
        AuctionInstruction::OpenSmallBundleEscrowV4 => {
            let [payer, bundle_escrow, config_policy, system_program, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let open = read_auction_instruction::<OpenSmallBundleEscrowV4Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "open_small_bundle_escrow_v4".to_string(),
                info: json!({
                    "payer": pubkey(payer),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "config_policy": pubkey(config_policy),
                    "system_program": pubkey(system_program),
                    "bundle_version": open.bundle_version,
                    "bundle_hash": BASE64_STANDARD.encode(open.bundle_hash),
                    "coordinator": pubkey(&open.coordinator),
                    "requester_refund_recipient": pubkey(&open.requester_refund_recipient),
                    "total_input_tokens": open.total_input_tokens,
                    "max_output_tokens": open.max_output_tokens,
                    "expected_page_count": open.expected_page_count,
                    "winner_node_pubkey": pubkey(&open.winner_node_pubkey),
                }),
            })
        }
        AuctionInstruction::CommitSmallAuctionSettlementV4 => {
            let [coordinator, bundle_escrow, config_policy, ..] = accounts else {
                return Err(ParseInstructionError::InstructionKeyMismatch);
            };
            let commit = read_auction_instruction::<CommitSmallAuctionSettlementV4Args>(payload)?;
            Ok(ParsedInstruction {
                instruction_type: "commit_small_auction_settlement_v4".to_string(),
                info: json!({
                    "coordinator": pubkey(coordinator),
                    "bundle_escrow": pubkey(bundle_escrow),
                    "config_policy": pubkey(config_policy),
                    "auction_hash": BASE64_STANDARD.encode(commit.auction_hash),
                }),
            })
        }
    }
}

fn read_auction_instruction<T: bytemuck::Pod>(data: &[u8]) -> Result<T, ParseInstructionError> {
    try_pod_read_unaligned::<T>(data).map_err(|_| ParseInstructionError::InstructionNotParsable)
}

fn pubkey(pubkey: &[u8; 32]) -> String {
    bs58::encode(pubkey).into_string()
}

fn auction_pubkey(pubkey: crate::Pubkey) -> String {
    bs58::encode(pubkey.as_ref()).into_string()
}

fn parse_page_entry(entry: &crate::BundleVerifierPageV2Entry) -> Value {
    json!({
        "job_id": auction_pubkey(entry.job_id),
        "posted_output_tokens": entry.posted_output_tokens,
        "accepted_output_tokens": entry.accepted_output_tokens,
        "assigned_verifiers_token_ranges": entry.assigned_verifiers_token_ranges,
        "verifier_reward_tokens": entry.verifier_reward_tokens,
        "verdict": verification_verdict(entry.verdict),
        "verifier_claimed_bitmap": entry.verifier_claimed_bitmap,
    })
}

fn verification_verdict(verdict: VerificationVerdictV2) -> Value {
    let value = u8::from(verdict);
    let name = match verdict {
        VerificationVerdictV2::Unset => "unset",
        VerificationVerdictV2::Verified => "verified",
        VerificationVerdictV2::Rejected => "rejected",
        _ => "unknown",
    };
    json!({
        "name": name,
        "value": value,
    })
}

fn request_tier(value: u64) -> Value {
    match RequestTier::try_from(value) {
        Ok(RequestTier::Eco) => json!({"name": "eco", "value": value}),
        Ok(RequestTier::Small) => json!({"name": "small", "value": value}),
        Ok(RequestTier::Standard) => json!({"name": "standard", "value": value}),
        Ok(RequestTier::Pro) => json!({"name": "pro", "value": value}),
        Ok(RequestTier::Large) => json!({"name": "large", "value": value}),
        Err(_) => json!({"name": "unknown", "value": value}),
    }
}

fn request_tier_config(config: &RequestTierConfigV2) -> Value {
    json!({
        "bid_reveal_duration": config.bid_reveal_duration,
        "active_auction_duration": config.active_auction_duration,
        "bundle_duration": config.bundle_duration,
        "requests_per_bundle": config.requests_per_bundle,
        "max_context_length_tokens": config.max_context_length_tokens,
        "job_submission_duration_slots": config.job_submission_duration_slots,
        "bid_commitment_amount_multiplier": config.bid_commitment_amount_multiplier,
        "auction_credits_multiplier": config.auction_credits_multiplier,
        "settlement_window_slots": config.settlement_window_slots,
        "result_window_slots": config.result_window_slots,
        "verification_window_slots": config.verification_window_slots,
        "claim_window_slots": config.claim_window_slots,
    })
}

fn config_policy_flags(flags: ConfigPolicyV2Flags) -> Value {
    let names = [
        (
            ConfigPolicyV2Flag::AllowServiceOpenEscrowArgsBypass,
            "allow_service_open_escrow_args_bypass",
        ),
        (
            ConfigPolicyV2Flag::AllowServiceCommitOverride,
            "allow_service_commit_override",
        ),
        (
            ConfigPolicyV2Flag::AllowServiceResultPostOverride,
            "allow_service_result_post_override",
        ),
        (
            ConfigPolicyV2Flag::AllowServiceFinalizeOverride,
            "allow_service_finalize_override",
        ),
        (
            ConfigPolicyV2Flag::AllowServicePageBackedFinalizeBypass,
            "allow_service_page_backed_finalize_bypass",
        ),
        (
            ConfigPolicyV2Flag::AllowServicePageBackedFinalizePayout,
            "allow_service_page_backed_finalize_payout",
        ),
    ]
    .into_iter()
    .filter_map(|(flag, name)| flags.contains(flag).then_some(name))
    .collect::<Vec<_>>();

    json!({
        "bits": flags.bits(),
        "names": names,
    })
}

fn config_policy_patch_kind(kind: ConfigPolicyV2PatchKind, historical: bool) -> Value {
    let name = if kind == ConfigPolicyV2PatchKind::FLAGS {
        "flags"
    } else if kind == ConfigPolicyV2PatchKind::AUTHORITY {
        "authority"
    } else if kind == ConfigPolicyV2PatchKind::VERIFIER_SETTINGS {
        "verifier_settings"
    } else if kind == ConfigPolicyV2PatchKind::TIER_CONFIG {
        "tier_config"
    } else if kind == ConfigPolicyV2PatchKind::MAX_AUCTION_CREDITS_PER_UPDATE {
        "max_auction_credits_per_update"
    } else if kind == ConfigPolicyV2PatchKind::DISPUTE_SETTINGS {
        "dispute_settings"
    } else if kind == ConfigPolicyV2PatchKind::SMALL_CREDIT_SLASH_AUTHORITY {
        "small_credit_slash_authority"
    } else if kind == ConfigPolicyV2PatchKind::SMALL_CREDIT_SETTINGS {
        "small_credit_settings"
    } else if !historical && kind == ConfigPolicyV2PatchKind::PAID_DISPUTE_BOND_RATE {
        "paid_dispute_bond_rate"
    } else {
        "unknown"
    };
    json!({
        "name": name,
        "value": kind.0,
    })
}

fn config_policy_authority_kind(kind: ConfigPolicyV2AuthorityKind) -> Value {
    let name = if kind == ConfigPolicyV2AuthorityKind::ADMIN {
        "admin"
    } else if kind == ConfigPolicyV2AuthorityKind::SERVICE {
        "service"
    } else {
        "unknown"
    };
    json!({
        "name": name,
        "value": kind.0,
    })
}
