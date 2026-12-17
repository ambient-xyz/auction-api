use ambient_auction_api::state::RequestTier;
use ambient_auction_api::{BundleJobPricingV4, BundlePricingCommitmentV4Message, instruction::*};
use solana_sdk::hash::hashv;
use solana_sdk::{instruction::Instruction, pubkey::Pubkey};
use solana_system_interface::program as system_program;

use crate::generated::instructions::{
    OpenBundleEscrowV2, OpenBundleEscrowV2InstructionArgs, OpenBundleEscrowV4,
    OpenBundleEscrowV4InstructionArgs, OpenPricedBundleEscrowV4,
    OpenPricedBundleEscrowV4InstructionArgs, OpenSmallBundleEscrowV4,
    OpenSmallBundleEscrowV4InstructionArgs,
};

use super::{ToClientPubkey, find_bundle_escrow_v2, find_config_policy_v2};

fn system_program_key() -> Pubkey {
    Pubkey::new_from_array(system_program::ID.to_bytes())
}

fn with_program_id(mut instruction: Instruction, target_program_id: Pubkey) -> Instruction {
    instruction.program_id = target_program_id;
    instruction
}

/// Historical V2 escrow creation encoding retained for caller compatibility.
#[allow(clippy::too_many_arguments)]
pub fn open_bundle_escrow_v2_plan(
    target_program_id: Pubkey,
    payer: impl ToClientPubkey,
    bundle_version: u32,
    reward_tier: RequestTier,
    bundle_hash: [u8; 32],
    coordinator: impl ToClientPubkey,
    requester_refund_recipient: impl ToClientPubkey,
    total_input_tokens: u64,
    max_output_tokens: u64,
    escrow_lamports: u64,
) -> (Instruction, OpenBundleEscrowV2AccountKeys<Pubkey>) {
    let payer = payer.to_client_pubkey();
    let coordinator = coordinator.to_client_pubkey();
    let requester_refund_recipient = requester_refund_recipient.to_client_pubkey();
    let account_keys = OpenBundleEscrowV2AccountKeys {
        payer,
        bundle_escrow: find_bundle_escrow_v2(target_program_id, payer, bundle_hash, bundle_version),
        config_policy: find_config_policy_v2(target_program_id),
        system_program: system_program_key(),
    };

    let instruction = with_program_id(
        OpenBundleEscrowV2 {
            payer: account_keys.payer,
            bundle_escrow: account_keys.bundle_escrow,
            config_policy: account_keys.config_policy,
            system_program: account_keys.system_program,
        }
        .instruction(OpenBundleEscrowV2InstructionArgs {
            bundle_version,
            reserved0: [0; 4],
            reward_tier: u64::from(reward_tier),
            bundle_hash,
            coordinator,
            requester_refund_recipient,
            total_input_tokens,
            max_output_tokens,
            escrow_lamports,
        }),
        target_program_id,
    );

    (instruction, account_keys)
}

#[allow(clippy::too_many_arguments)]
pub fn open_bundle_escrow_v4_plan(
    target_program_id: Pubkey,
    payer: impl ToClientPubkey,
    bundle_version: u32,
    reward_tier: RequestTier,
    bundle_hash: [u8; 32],
    coordinator: impl ToClientPubkey,
    requester_refund_recipient: impl ToClientPubkey,
    total_input_tokens: u64,
    max_output_tokens: u64,
    escrow_lamports: u64,
    expected_page_count: u8,
) -> (Instruction, OpenBundleEscrowV2AccountKeys<Pubkey>) {
    assert!(
        (1..=ambient_auction_api::MAX_BUNDLE_VERIFIER_PAGES).contains(&expected_page_count),
        "bundle must declare one to three verifier pages"
    );
    let payer = payer.to_client_pubkey();
    let coordinator = coordinator.to_client_pubkey();
    let requester_refund_recipient = requester_refund_recipient.to_client_pubkey();
    let account_keys = OpenBundleEscrowV2AccountKeys {
        payer,
        bundle_escrow: find_bundle_escrow_v2(target_program_id, payer, bundle_hash, bundle_version),
        config_policy: find_config_policy_v2(target_program_id),
        system_program: system_program_key(),
    };

    let instruction = with_program_id(
        OpenBundleEscrowV4 {
            payer: account_keys.payer,
            bundle_escrow: account_keys.bundle_escrow,
            config_policy: account_keys.config_policy,
            system_program: account_keys.system_program,
        }
        .instruction(OpenBundleEscrowV4InstructionArgs {
            bundle_version,
            reserved0: [0; 4],
            reward_tier: u64::from(reward_tier),
            bundle_hash,
            coordinator,
            requester_refund_recipient,
            total_input_tokens,
            max_output_tokens,
            escrow_lamports,
            expected_page_count,
            reserved1: [0; 7],
        }),
        target_program_id,
    );

    (instruction, account_keys)
}

#[allow(clippy::too_many_arguments)]
pub fn open_small_bundle_escrow_v4_plan(
    target_program_id: Pubkey,
    payer: impl ToClientPubkey,
    bundle_version: u32,
    bundle_hash: [u8; 32],
    coordinator: impl ToClientPubkey,
    requester_refund_recipient: impl ToClientPubkey,
    total_input_tokens: u64,
    max_output_tokens: u64,
    expected_page_count: u8,
    winner_node_pubkey: impl ToClientPubkey,
) -> (Instruction, OpenSmallBundleEscrowV4AccountKeys<Pubkey>) {
    assert!(
        (1..=ambient_auction_api::MAX_BUNDLE_VERIFIER_PAGES).contains(&expected_page_count),
        "bundle must declare one to three verifier pages"
    );
    let payer = payer.to_client_pubkey();
    let coordinator = coordinator.to_client_pubkey();
    let requester_refund_recipient = requester_refund_recipient.to_client_pubkey();
    let winner_node_pubkey = winner_node_pubkey.to_client_pubkey();
    let account_keys = OpenBundleEscrowV2AccountKeys {
        payer,
        bundle_escrow: find_bundle_escrow_v2(target_program_id, payer, bundle_hash, bundle_version),
        config_policy: find_config_policy_v2(target_program_id),
        system_program: system_program_key(),
    };
    let instruction = with_program_id(
        OpenSmallBundleEscrowV4 {
            payer: account_keys.payer,
            bundle_escrow: account_keys.bundle_escrow,
            config_policy: account_keys.config_policy,
            system_program: account_keys.system_program,
        }
        .instruction(OpenSmallBundleEscrowV4InstructionArgs {
            bundle_version,
            reserved0: [0; 4],
            bundle_hash,
            coordinator,
            requester_refund_recipient,
            total_input_tokens,
            max_output_tokens,
            expected_page_count,
            reserved1: [0; 7],
            winner_node_pubkey,
        }),
        target_program_id,
    );
    (instruction, account_keys)
}

/// Historical SmallV3 creation encoding. The V4 program rejects new V3 auctions.
#[allow(clippy::too_many_arguments)]
pub fn open_small_bundle_escrow_v3_plan(
    target_program_id: Pubkey,
    payer: impl ToClientPubkey,
    bundle_version: u32,
    bundle_hash: [u8; 32],
    coordinator: impl ToClientPubkey,
    requester_refund_recipient: impl ToClientPubkey,
    total_input_tokens: u64,
    max_output_tokens: u64,
    escrow_lamports: u64,
) -> (Instruction, OpenBundleEscrowV2AccountKeys<Pubkey>) {
    open_bundle_escrow_v2_plan(
        target_program_id,
        payer,
        bundle_version,
        RequestTier::Small,
        bundle_hash,
        coordinator,
        requester_refund_recipient,
        total_input_tokens,
        max_output_tokens,
        escrow_lamports,
    )
}

/// Returns the instruction and its four common account keys. The instruction also
/// includes the refund recipient when it differs from the payer.
#[allow(clippy::too_many_arguments)]
pub fn open_priced_bundle_escrow_v4_plan(
    target_program_id: Pubkey,
    payer: impl ToClientPubkey,
    bundle_version: u32,
    reward_tier: RequestTier,
    bundle_hash: [u8; 32],
    coordinator: impl ToClientPubkey,
    requester_refund_recipient: impl ToClientPubkey,
    total_input_tokens: u64,
    max_output_tokens: u64,
    escrow_lamports: u64,
    expected_page_count: u8,
    pricing_commitment: [u8; 32],
) -> (Instruction, OpenBundleEscrowV2AccountKeys<Pubkey>) {
    assert!(
        (1..=ambient_auction_api::MAX_BUNDLE_VERIFIER_PAGES).contains(&expected_page_count),
        "bundle must declare one to three verifier pages"
    );
    let payer = payer.to_client_pubkey();
    let coordinator = coordinator.to_client_pubkey();
    let requester_refund_recipient = requester_refund_recipient.to_client_pubkey();
    let account_keys = OpenBundleEscrowV2AccountKeys {
        payer,
        bundle_escrow: find_bundle_escrow_v2(target_program_id, payer, bundle_hash, bundle_version),
        config_policy: find_config_policy_v2(target_program_id),
        system_program: system_program_key(),
    };

    let instruction = with_program_id(
        OpenPricedBundleEscrowV4 {
            payer: account_keys.payer,
            bundle_escrow: account_keys.bundle_escrow,
            config_policy: account_keys.config_policy,
            system_program: account_keys.system_program,
            refund_recipient: (requester_refund_recipient != payer)
                .then_some(requester_refund_recipient),
        }
        .instruction(OpenPricedBundleEscrowV4InstructionArgs {
            bundle_version,
            reserved0: [0; 4],
            reward_tier: u64::from(reward_tier),
            bundle_hash,
            coordinator,
            requester_refund_recipient,
            total_input_tokens,
            max_output_tokens,
            escrow_lamports,
            expected_page_count,
            reserved1: [0; 7],
            pricing_commitment,
        }),
        target_program_id,
    );

    (instruction, account_keys)
}

pub fn bundle_pricing_commitment_v4(
    bundle_hash: [u8; 32],
    entries: &[BundleJobPricingV4],
) -> Option<[u8; 32]> {
    let message = BundlePricingCommitmentV4Message::new(bundle_hash, entries)?;
    Some(hashv(&[message.as_bytes()]).to_bytes())
}
