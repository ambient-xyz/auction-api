use ambient_auction_api::{
    AccountDiscriminator, AccountHeaderV1, LAMPORTS_PER_AMB, MICRO_LAMPORTS_PER_LAMPORT,
    MinerFluxBalance, RawBundleEscrowV2Data as Escrow, error::AuctionError,
    instruction::AuctionInstruction,
};
use ambient_auction_client::{ID, sdk};
use serde_json::{Value, json};
use solana_sdk::{instruction::Instruction, pubkey::Pubkey};

fn instruction(ix: Instruction) -> Value {
    let accounts: Vec<_> = ix
        .accounts
        .iter()
        .map(|a| json!([a.pubkey.to_string(), a.is_signer, a.is_writable]))
        .collect();
    json!({ "program": ix.program_id.to_string(), "data": ix.data, "accounts": accounts })
}

fn program_cases(program: Pubkey) -> Value {
    let [escrow, vote, signer, miner, page0, page1] =
        [1, 2, 3, 4, 5, 6].map(|byte| Pubkey::new_from_array([byte; 32]));
    let pages = [page0, page1];
    let verifiers: Vec<_> = (0..=pages.len())
        .map(|count| {
            instruction(sdk::claim_verifier_lstake_v2(
                program,
                escrow,
                vote,
                signer,
                &pages[..count],
            ))
        })
        .collect();
    json!({
        "program": program.to_string(), "escrow": escrow.to_string(), "vote": vote.to_string(),
        "signer": signer.to_string(), "miner": miner.to_string(), "pages": pages.map(|k| k.to_string()),
        "policy": sdk::find_config_policy_v2(program).to_string(),
        "balance": sdk::miner_flux_balance_address(program, miner).to_string(),
        "winner": instruction(sdk::claim_winner_lstake_v2(program, escrow, vote, signer)),
        "verifiers": verifiers, "withdrawal": instruction(sdk::withdraw_flux_earnings(program, miner)),
    })
}

fn balance_case(name: &str, bytes: &[u8]) -> Value {
    let decoded = MinerFluxBalance::from_bytes(bytes).map(|b| {
        json!({
            "parts": [b.amb, u64::from(b.lamports), u64::from(b.micro_lamports)],
            "whole": b.whole_lamports(),
            "backing": b.backing_lamports(),
        })
    });
    json!({ "name": name, "bytes": bytes, "decoded": decoded })
}

fn main() {
    let zero = MinerFluxBalance::new();
    let valid = zero
        .credit(2 * LAMPORTS_PER_AMB + 17, 39)
        .expect("small fixture credit");
    let max_whole_amb = u64::MAX / LAMPORTS_PER_AMB;
    let max_whole_lamports =
        u32::try_from(u64::MAX % LAMPORTS_PER_AMB).expect("remainder fits u32");
    let mut wrong_tag = valid;
    wrong_tag.header.discriminator = wrong_tag.header.discriminator.wrapping_add(1);
    let mut wrong_version = valid;
    wrong_version.header.version = wrong_version.header.version.wrapping_add(1);
    let mut nonzero_reserved = valid;
    nonzero_reserved.header._reserved[0] = 1;
    let mut nonzero_flags = valid;
    nonzero_flags.header.flags = 1;

    let mut balances: Vec<_> = [
        ("empty", zero),
        ("credit", valid),
        (
            "fraction only",
            MinerFluxBalance {
                micro_lamports: 87,
                ..zero
            },
        ),
        (
            "max whole no fraction",
            MinerFluxBalance {
                amb: max_whole_amb,
                lamports: max_whole_lamports,
                micro_lamports: 0,
                ..zero
            },
        ),
        (
            "max whole backing overflow",
            MinerFluxBalance {
                amb: max_whole_amb,
                lamports: max_whole_lamports,
                micro_lamports: 1,
                ..zero
            },
        ),
        (
            "overflow",
            MinerFluxBalance {
                amb: u64::MAX,
                ..valid
            },
        ),
        ("wrong discriminator", wrong_tag),
        ("wrong version", wrong_version),
        ("nonzero reserved bytes", nonzero_reserved),
        ("nonzero header flags", nonzero_flags),
        (
            "lamport overflow",
            MinerFluxBalance {
                lamports: u32::try_from(LAMPORTS_PER_AMB).expect("fits u32"),
                ..valid
            },
        ),
        (
            "micro-lamport overflow",
            MinerFluxBalance {
                micro_lamports: MICRO_LAMPORTS_PER_LAMPORT,
                ..valid
            },
        ),
    ]
    .iter()
    .map(|(name, v)| balance_case(name, bytemuck::bytes_of(v)))
    .collect();

    let bytes = bytemuck::bytes_of(&valid);
    balances.push(balance_case("short account", &bytes[..bytes.len() - 1]));
    let mut long = bytes.to_vec();
    long.push(0);
    balances.push(balance_case("long account", &long));

    let constants = json!({
        "program_id": ID.to_string(),
        "vote_program_id": solana_vote_interface::program::ID.to_string(),
        "claim_winner_lstake_v2_tag": u8::from(AuctionInstruction::ClaimWinnerLstakeV2),
        "claim_verifier_lstake_v2_tag": u8::from(AuctionInstruction::ClaimVerifierLstakeV2),
        "withdraw_flux_earnings_tag": u8::from(AuctionInstruction::WithdrawFluxEarnings),
        "account_header_len": AccountHeaderV1::LEN,
        "bundle_escrow_discriminator": u8::from(AccountDiscriminator::BundleEscrowV2),
        "bundle_escrow_sizes_by_version": {
            "1": [Escrow::LEN_V1],
            "2": [Escrow::LEN_V2],
            "3": [Escrow::LEN_V3],
            "4": [Escrow::LEN_V4_ORIGINAL, Escrow::LEN_V4],
        },
        "miner_flux_balance_discriminator": u8::from(AccountDiscriminator::MinerFluxBalance),
        "miner_flux_balance_size": MinerFluxBalance::LEN,
        "miner_flux_balance_header": bytemuck::bytes_of(&zero.header),
        "lamports_per_amb": LAMPORTS_PER_AMB,
        "micro_lamports_per_lamport": MICRO_LAMPORTS_PER_LAMPORT,
        "reward_already_claimed_code": AuctionError::RewardAlreadyClaimed.code(),
        "insufficient_escrow_balance_code": AuctionError::InsufficientEscrowBalance.code(),
        "claim_deadline_passed_code": AuctionError::ClaimDeadlinePassed.code(),
    });

    println!(
        "{}",
        json!({
            "programs": [program_cases(ID), program_cases(Pubkey::new_from_array([99; 32]))],
            "constants": constants,
            "balances": balances,
        })
    );
}
