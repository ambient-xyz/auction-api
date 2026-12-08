//! Shank definitions for the auction program interface.
//!
//! These types describe the existing POD ABI; the program does not use them at
//! runtime. Keep them behind the `idl` feature and verify every mirror against
//! the production types in `tests/v2_idl_conformance.rs`.

#![allow(dead_code)]

use shank::{ShankAccount, ShankInstruction, ShankType};

type Pubkey = [u8; 32];

#[derive(ShankInstruction)]
#[repr(u8)]
pub enum AuctionV2Instruction {
    #[account(0, name = "payer", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "config_policy", mut)]
    #[account(3, name = "system_program")]
    OpenBundleEscrowV2(OpenBundleEscrowV2Args) = 12,

    #[account(0, name = "coordinator", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "config_policy", mut)]
    #[account(3, name = "winner_vote_account", mut)]
    #[account(4, name = "auction_verifiers", optional)]
    #[account(5, name = "slot_hashes", optional)]
    CommitAuctionSettlementV2(CommitAuctionSettlementV2Args) = 13,

    #[account(0, name = "authority", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "config_policy", mut)]
    #[account(3, name = "bundle_verifier_page", mut, optional)]
    #[account(4, name = "bundle_verification_dispute", optional)]
    PostBundleResultV2(PostBundleResultV2Args) = 14,

    /// Page and dispute accounts follow this fixed prefix. See `idl/V2_INTERFACE.md`.
    #[account(0, name = "coordinator", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "winner_node", mut)]
    #[account(3, name = "requester_refund_recipient", mut)]
    #[account(4, name = "instructions_sysvar")]
    #[account(5, name = "config_policy", mut)]
    FinalizeBundleVerificationV2(FinalizeBundleVerificationV2Args) = 15,

    #[account(0, name = "bundle_escrow", mut)]
    #[account(1, name = "winner_vote_account", mut)]
    #[account(2, name = "vote_program")]
    #[account(3, name = "vote_authority", mut, sig)]
    #[account(4, name = "config_policy", mut)]
    ClaimWinnerLstakeV2 = 16,

    /// Verifier page accounts follow this fixed prefix. See `idl/V2_INTERFACE.md`.
    #[account(0, name = "bundle_escrow", mut)]
    #[account(1, name = "verifier_vote_account", mut)]
    #[account(2, name = "vote_program")]
    #[account(3, name = "vote_authority", mut, sig)]
    #[account(4, name = "config_policy", mut)]
    ClaimVerifierLstakeV2 = 17,

    /// Dispute settlement accounts may follow this prefix. See `idl/V2_INTERFACE.md`.
    #[account(0, name = "bundle_escrow", mut)]
    #[account(1, name = "requester_refund_recipient", mut)]
    #[account(2, name = "config_policy", mut)]
    ExpireBundleEscrowV2 = 18,

    #[account(0, name = "authority", mut, sig)]
    #[account(1, name = "config_policy", mut)]
    #[account(2, name = "system_program")]
    InitConfigPolicyV2(InitConfigPolicyV2Args) = 19,

    #[account(0, name = "authority", mut, sig)]
    #[account(1, name = "config_policy", mut)]
    SetConfigPolicyV2(SetConfigPolicyV2Args) = 20,

    #[account(0, name = "payer", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "bundle_verifier_page", mut)]
    #[account(3, name = "system_program")]
    InitBundleVerifierPageV2(InitBundleVerifierPageV2Args) = 21,

    #[account(0, name = "dispute_payer", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "bundle_verification_dispute", mut)]
    #[account(3, name = "bond_refund_recipient", mut)]
    #[account(4, name = "config_policy", mut)]
    #[account(5, name = "system_program")]
    #[account(6, name = "auction_verifiers", optional)]
    DisputeBundleVerificationV2(DisputeBundleVerificationV2Args) = 22,

    #[account(0, name = "bundle_escrow", mut)]
    #[account(1, name = "auction_verifiers")]
    #[account(2, name = "slot_hashes")]
    #[account(3, name = "selection_account", mut, optional)]
    #[account(4, name = "bond_refund_recipient", mut, optional)]
    SelectBundleVerifiersV2 = 23,

    #[account(0, name = "slash_authority", sig)]
    #[account(1, name = "config_policy", mut)]
    #[account(2, name = "mint", mut)]
    #[account(3, name = "token_account", mut)]
    #[account(4, name = "token_program")]
    SlashSmallCredits(SlashSmallCreditsArgs) = 25,

    #[account(0, name = "payer", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "config_policy", mut)]
    #[account(3, name = "system_program")]
    OpenBundleEscrowV4(OpenBundleEscrowV4Args) = 26,

    #[account(0, name = "funder", mut)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "bundle_verifier_page", mut)]
    CloseBundleVerifierPageV4(CloseBundleVerifierPageV4Args) = 27,

    #[account(0, name = "submitter", sig)]
    #[account(1, name = "bundle_escrow")]
    #[account(2, name = "bundle_verification_dispute", mut)]
    #[account(3, name = "instructions_sysvar")]
    AuthorizeBundleDisputeEvidenceV4(AuthorizeBundleDisputeEvidenceV4Args) = 28,

    #[account(0, name = "bundle_escrow", mut)]
    #[account(1, name = "config_policy")]
    #[account(2, name = "mint", mut)]
    #[account(3, name = "token_account", mut)]
    #[account(4, name = "token_program")]
    ClaimSmallCreditsV4 = 29,

    #[account(0, name = "payer", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "config_policy", mut)]
    #[account(3, name = "system_program")]
    #[account(4, name = "refund_recipient", mut, optional)]
    OpenPricedBundleEscrowV4(OpenPricedBundleEscrowV4Args) = 30,

    #[account(0, name = "coordinator", sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "bundle_verifier_page", mut)]
    PostBundlePricing(PostBundlePricingArgs) = 31,

    #[account(0, name = "coordinator", sig)]
    #[account(1, name = "bundle_escrow", mut)]
    SealBundlePricing(SealBundlePricingArgs) = 32,

    #[account(0, name = "coordinator", sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "config_policy")]
    #[account(3, name = "winner_vote_account")]
    CommitAuctionSettlementV3(CommitAuctionSettlementV3Args) = 33,

    #[account(0, name = "payer", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "config_policy")]
    #[account(3, name = "system_program")]
    OpenSmallBundleEscrowV4(OpenSmallBundleEscrowV4Args) = 34,

    #[account(0, name = "coordinator", sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "config_policy")]
    CommitSmallAuctionSettlementV4(CommitSmallAuctionSettlementV4Args) = 35,

    #[account(0, name = "miner_node", sig)]
    #[account(1, name = "payer", mut, sig)]
    #[account(2, name = "replay_anchor", mut)]
    #[account(3, name = "system_program")]
    AnchorReplaySpansV1(AnchorReplaySpansV1Args) = 36,

    #[account(0, name = "payer", mut, sig)]
    #[account(1, name = "bundle_escrow", mut)]
    #[account(2, name = "miner_balance", mut)]
    #[account(3, name = "requester_refund_recipient", mut, optional)]
    #[account(4, name = "system_program")]
    ClaimFluxEarnings = 41,

    #[account(0, name = "miner", mut, sig)]
    #[account(1, name = "miner_balance", mut)]
    WithdrawFluxEarnings = 42,

    #[account(0, name = "bundle_escrow", mut)]
    #[account(1, name = "requester_refund_recipient", mut)]
    ClaimBundleRefund = 43,

    #[account(0, name = "bundle_verification_dispute", mut)]
    #[account(1, name = "bond_refund_recipient", mut, optional)]
    #[account(2, name = "incinerator", mut)]
    ClaimDisputeBond = 44,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct OpenBundleEscrowV2Args {
    pub bundle_version: u32,
    #[padding]
    pub reserved0: [u8; 4],
    pub reward_tier: u64,
    pub bundle_hash: [u8; 32],
    pub coordinator: Pubkey,
    pub requester_refund_recipient: Pubkey,
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub escrow_lamports: u64,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct CommitAuctionSettlementV2Args {
    pub auction_hash: [u8; 32],
    pub winner_node_pubkey: Pubkey,
    pub clearing_price_per_output_token: u64,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct PostBundleResultV2Args {
    pub result_hash: [u8; 32],
    pub posted_output_tokens: u64,
    pub page_index: u16,
    pub page_entry_count: u16,
    #[padding]
    pub reserved: [u8; 4],
    pub page_entries: [BundleVerifierPageV2Entry; 6],
}

/// Alternate tag 14 payload for Small jobs.
#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct PostBundleResultV3Args {
    pub post: PostBundleResultV2Args,
    pub input_tokens: [u64; 6],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct FinalizeBundleVerificationV2Args {
    pub verification_hash: [u8; 32],
    pub accepted_output_tokens: u64,
    pub winner_payout_lamports: u64,
    /// `0 = Unset`, `1 = Verified`, `2 = Rejected`.
    pub verdict: u8,
    pub quorum_verifier_bitmap: u8,
    /// Zero for an ordinary payout. The Flux encoding uses a mode byte and a u32 remainder.
    pub reserved: [u8; 6],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct InitConfigPolicyV2Args {
    pub config_policy_lamports: u64,
    pub initial_admin_authority: Pubkey,
    pub service_authority: Pubkey,
    pub policy_flags: u64,
    pub minimum_bundle_auction_pairs: u64,
    pub max_auction_credits_per_update: u64,
    pub v2_verifiers_per_auction: u8,
    pub v2_verifier_quorum: u8,
    #[padding]
    pub reserved0: [u8; 6],
    pub missed_verification_dispute_window_slots: u64,
    pub dispute_verification_window_slots: u64,
    pub paid_verification_dispute_window_slots: u64,
    pub paid_verification_dispute_bond_lamports: u64,
    pub tier_configs: [RequestTierConfigV2; 5],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct SetConfigPolicyV2Args {
    pub patch_kind: u8,
    pub authority_kind: u8,
    pub authority_index: u8,
    pub v2_verifiers_per_auction: u8,
    pub v2_verifier_quorum: u8,
    /// The last two bytes can encode the paid dispute bond rate in basis points.
    pub reserved0: [u8; 3],
    pub tier: u64,
    pub policy_flags: u64,
    pub max_auction_credits_per_update: u64,
    pub missed_verification_dispute_window_slots: u64,
    pub dispute_verification_window_slots: u64,
    pub paid_verification_dispute_window_slots: u64,
    pub paid_verification_dispute_bond_lamports: u64,
    pub authority: Pubkey,
    pub tier_config: RequestTierConfigV2,
}

/// Alternate tag 19 payload for Small policy initialization.
#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct InitConfigPolicySmallV3Args {
    pub config_policy_lamports: u64,
    pub initial_admin_authority: Pubkey,
    pub service_authority: Pubkey,
    pub policy_flags: u64,
    pub minimum_bundle_auction_pairs: u64,
    pub max_auction_credits_per_update: u64,
    pub v2_verifiers_per_auction: u8,
    pub v2_verifier_quorum: u8,
    #[padding]
    pub reserved0: [u8; 6],
    pub tier_configs: [RequestTierConfigV2; 5],
}

/// Alternate tag 20 payload for Small policy changes.
#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct SetConfigPolicySmallV3Args {
    pub patch_kind: u8,
    pub authority_kind: u8,
    pub authority_index: u8,
    pub v2_verifiers_per_auction: u8,
    pub v2_verifier_quorum: u8,
    pub small_credit_enabled: u8,
    #[padding]
    pub reserved0: [u8; 2],
    pub tier: u64,
    pub policy_flags: u64,
    pub max_auction_credits_per_update: u64,
    pub authority: Pubkey,
    pub tier_config: RequestTierConfigV2,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct InitBundleVerifierPageV2Args {
    pub bundle_verifier_page_lamports: u64,
    pub page_index: u16,
    #[padding]
    pub reserved: [u8; 6],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct DisputeBundleVerificationV2Args {
    /// `0 = Unset`, `1 = MissedVerification`, `2 = PaidVerdictDispute`.
    pub kind: u8,
    #[padding]
    pub reserved: [u8; 7],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct DisputeBundleVerificationV2RoundArgs {
    pub dispute: DisputeBundleVerificationV2Args,
    pub round: u32,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct AnchorReplaySpansV1Args {
    pub engine: [u8; 32],
    pub span_id: u64,
    pub commit_sha256: [u8; 32],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct SetConfigPolicyReplayV1Args {
    pub patch_kind: u8,
    pub reserved0: [u8; 7],
    pub replay: ReplayPolicyV1,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct ReplayPolicyV1 {
    pub class_id: [u8; 32],
    pub version: u8,
    pub tier_mask: u8,
    pub arbiters: u8,
    pub reserved0: [u8; 5],
    pub hold_slots: u64,
    pub reserved1: [u8; 16],
    pub forfeit_mask: u16,
    pub suspension_hours: [u16; 15],
}

#[derive(ShankType)]
#[repr(C)]
pub struct ReplayAnchorEntryV1 {
    pub span_id: u64,
    pub slot: u64,
    pub commit_sha256: [u8; 32],
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct ReplayAnchorV1 {
    pub header: AccountHeaderV1,
    pub miner_node: Pubkey,
    pub engine: [u8; 32],
    pub first_span_id: u64,
    pub anchor_count: u64,
    pub bump: u8,
    pub reserved0: [u8; 7],
    pub recent: [ReplayAnchorEntryV1; 8],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct SlashSmallCreditsArgs {
    pub amount: u64,
    pub sequence: u64,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct OpenBundleEscrowV4Args {
    pub bundle_version: u32,
    #[padding]
    pub reserved0: [u8; 4],
    pub reward_tier: u64,
    pub bundle_hash: [u8; 32],
    pub coordinator: Pubkey,
    pub requester_refund_recipient: Pubkey,
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub escrow_lamports: u64,
    pub expected_page_count: u8,
    #[padding]
    pub reserved1: [u8; 7],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct CloseBundleVerifierPageV4Args {
    pub page_index: u16,
    pub disputed: u8,
    #[padding]
    pub reserved: [u8; 5],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct AuthorizeBundleDisputeEvidenceV4Args {
    pub verification_hash: [u8; 32],
    pub page_hashes: [PageHashV4; 3],
    pub quorum_verifier_bitmap: u8,
    #[padding]
    pub reserved: [u8; 7],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct OpenPricedBundleEscrowV4Args {
    pub bundle_version: u32,
    #[padding]
    pub reserved0: [u8; 4],
    pub reward_tier: u64,
    pub bundle_hash: [u8; 32],
    pub coordinator: Pubkey,
    pub requester_refund_recipient: Pubkey,
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub escrow_lamports: u64,
    pub expected_page_count: u8,
    #[padding]
    pub reserved1: [u8; 7],
    pub pricing_commitment: [u8; 32],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct BundleJobPricingV4 {
    pub job_id: Pubkey,
    pub max_output_tokens: u64,
    pub price_per_output_token: u64,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct FluxPagePricing {
    pub job_bitmap: u8,
    #[padding]
    pub reserved: [u8; 7],
    pub micro_lamports: [u32; 6],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct PostBundlePricingArgs {
    pub page_index: u16,
    pub pricing_entry_count: u8,
    #[padding]
    pub reserved: [u8; 5],
    pub pricing_entries: [BundleJobPricingV4; 6],
}

/// Alternate tag 31 payload for pages with fixed Flux awards.
#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct PostFluxBundlePricingArgs {
    pub pricing: PostBundlePricingArgs,
    pub flux: FluxPagePricing,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct SealBundlePricingArgs {
    #[padding]
    pub reserved: [u8; 8],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct CommitAuctionSettlementV3Args {
    pub auction_hash: [u8; 32],
    pub winner_node_pubkey: Pubkey,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct OpenSmallBundleEscrowV4Args {
    pub bundle_version: u32,
    #[padding]
    pub reserved0: [u8; 4],
    pub bundle_hash: [u8; 32],
    pub coordinator: Pubkey,
    pub requester_refund_recipient: Pubkey,
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub expected_page_count: u8,
    #[padding]
    pub reserved1: [u8; 7],
    pub winner_node_pubkey: Pubkey,
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct CommitSmallAuctionSettlementV4Args {
    pub auction_hash: [u8; 32],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct RequestTierConfigV2 {
    pub bid_reveal_duration: u64,
    pub active_auction_duration: u64,
    pub bundle_duration: u64,
    pub requests_per_bundle: u64,
    pub max_context_length_tokens: u64,
    pub job_submission_duration_slots: u64,
    pub bid_commitment_amount_multiplier: u64,
    pub auction_credits_multiplier: u64,
    pub settlement_window_slots: u64,
    pub result_window_slots: u64,
    pub verification_window_slots: u64,
    pub claim_window_slots: u64,
}

#[derive(ShankType)]
#[repr(C)]
pub struct AccountHeaderV1 {
    pub discriminator: u8,
    pub version: u8,
    #[padding]
    pub reserved: [u8; 6],
}

#[derive(borsh::BorshSerialize, ShankType)]
#[repr(C)]
pub struct BundleVerifierPageV2Entry {
    pub job_id: Pubkey,
    pub posted_output_tokens: u64,
    pub accepted_output_tokens: u64,
    pub assigned_verifiers_token_ranges: [u64; 6],
    pub verifier_reward_tokens: [u64; 3],
    /// `0 = Unset`, `1 = Verified`, `2 = Rejected`.
    pub verdict: u8,
    pub verifier_claimed_bitmap: u8,
    #[padding]
    pub reserved: [u8; 6],
}

#[derive(ShankType)]
#[repr(C)]
pub struct RawBundleEscrowV2Data {
    /// See `BUNDLE_ESCROW_V2_STATUS_*` constants.
    pub status: u64,
    pub reward_tier: u64,
    pub coordinator: Pubkey,
    pub requester_refund_recipient: Pubkey,
    pub bundle_version: u32,
    #[padding]
    pub reserved0: [u8; 4],
    pub bundle_hash: [u8; 32],
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub escrow_lamports: u64,
    pub winner_node_pubkey: Pubkey,
    pub winner_vote_account: Pubkey,
    pub clearing_price_per_output_token: u64,
    pub selected_verifiers: [Pubkey; 3],
    pub auction_hash: [u8; 32],
    pub result_hash: [u8; 32],
    pub verification_hash: [u8; 32],
    pub posted_output_tokens: u64,
    pub accepted_output_tokens: u64,
    pub winner_payout_lamports: u64,
    pub settlement_deadline_slot: u64,
    pub result_deadline_slot: u64,
    pub verification_deadline_slot: u64,
    pub claim_deadline_slot: u64,
    pub winner_reward_claimed: u8,
    pub verifier_reward_claimed_bitmap: u8,
    pub quorum_verifier_bitmap: u8,
    pub verifier_page_count: u8,
    /// Bytes 0..2 are the little-endian dispute bond rate in basis points. Byte 2 marks an unpaid ordinary award.
    pub reserved1: [u8; 4],
    pub verifier_reward_remaining: [u64; 3],
}

#[derive(ShankType)]
#[repr(C)]
pub struct BundleEscrowV2ReservedData {
    pub provisional_challenge_deadline_slot: u64,
    pub verifier_selection_slot: u64,
    pub verifier_selection_epoch: u64,
    pub paid_verification_dispute_bond_lamports: u64,
    pub winner_auction_credits: u64,
    pub max_auction_credits_per_update: u64,
    pub missed_verification_dispute_window_slots: u32,
    pub replacement_verification_window_slots: u32,
    pub paid_verification_dispute_window_slots: u32,
    pub verifier_selection_phase: u8,
    pub verifier_selection_pending: u8,
    pub verifier_count: u8,
    pub verifier_quorum: u8,
}

/// PDA seeds: `bundle_escrow_v2`, payer, bundle hash, little-endian bundle version.
#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleEscrowV2 {
    pub header: AccountHeaderV1,
    pub data: RawBundleEscrowV2Data,
    pub reserved: BundleEscrowV2ReservedData,
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleEscrowV1 {
    pub header: AccountHeaderV1,
    pub data: RawBundleEscrowV2Data,
}

#[derive(ShankType)]
#[repr(C)]
pub struct BundleEscrowV3SmallData {
    pub mint: Pubkey,
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleEscrowV3 {
    pub header: AccountHeaderV1,
    pub data: RawBundleEscrowV2Data,
    pub small: BundleEscrowV3SmallData,
}

#[derive(ShankType)]
#[repr(C)]
pub struct BundleEscrowLifecycleV4Data {
    pub expected_page_count: u8,
    pub allocated_page_bitmap: u8,
    pub exact_replay: u8,
    /// The last four bytes hold the current little-endian dispute round.
    pub reserved: [u8; 5],
    pub small_credit_mint: Pubkey,
    pub small_credit_amount: u64,
}

#[derive(ShankType)]
#[repr(C)]
pub struct BundleEscrowPricingV4Data {
    pub pricing_posted_page_bitmap: u8,
    pub pricing_sealed: u8,
    #[padding]
    pub reserved0: [u8; 6],
    pub pricing_commitment: [u8; 32],
}

#[derive(ShankType)]
#[repr(C)]
pub struct FluxEscrowAward {
    pub lamports: u64,
    pub micro_lamports: u32,
    pub has_flux_pricing: u8,
    pub claimed: u8,
    #[padding]
    pub reserved: [u8; 2],
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleEscrowV4Original {
    pub header: AccountHeaderV1,
    pub data: RawBundleEscrowV2Data,
    pub reserved: BundleEscrowV2ReservedData,
    pub lifecycle: BundleEscrowLifecycleV4Data,
    pub pricing: BundleEscrowPricingV4Data,
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleEscrowV4 {
    pub header: AccountHeaderV1,
    pub data: RawBundleEscrowV2Data,
    pub reserved: BundleEscrowV2ReservedData,
    pub lifecycle: BundleEscrowLifecycleV4Data,
    pub pricing: BundleEscrowPricingV4Data,
    pub flux_award: FluxEscrowAward,
}

#[derive(ShankType)]
#[repr(C)]
pub struct RawBundleVerifierPageV2Data {
    pub bundle_escrow: Pubkey,
    pub page_index: u16,
    pub entry_count: u16,
    #[padding]
    pub reserved0: [u8; 4],
    pub entries: [BundleVerifierPageV2Entry; 6],
}

/// Canonical PDA seeds: `bundle_verifier_page_v2`, escrow, little-endian page index.
/// Dispute staging pages replace the literal with `bundle_dispute_verifier_page_v2`.
#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleVerifierPageV2 {
    pub header: AccountHeaderV1,
    pub data: RawBundleVerifierPageV2Data,
    #[padding]
    pub reserved: [u8; 64],
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleVerifierPageV1 {
    pub header: AccountHeaderV1,
    pub data: RawBundleVerifierPageV2Data,
}

#[derive(ShankType)]
#[repr(C)]
pub struct BundleVerifierPageV3SmallData {
    pub input_tokens: [u64; 6],
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleVerifierPageV3 {
    pub header: AccountHeaderV1,
    pub data: RawBundleVerifierPageV2Data,
    pub small: BundleVerifierPageV3SmallData,
}

#[derive(ShankType)]
#[repr(C)]
pub struct BundleVerifierPageLifecycleV4Data {
    pub input_tokens: [u64; 6],
    pub funder: Pubkey,
    pub settlement_deadline_slot: u64,
}

#[derive(ShankType)]
#[repr(C)]
pub struct BundleVerifierPagePricingV4Data {
    pub pricing_entry_count: u8,
    #[padding]
    pub reserved0: [u8; 7],
    pub pricing_entries: [BundleJobPricingV4; 6],
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleVerifierPageV4Original {
    pub header: AccountHeaderV1,
    pub data: RawBundleVerifierPageV2Data,
    pub lifecycle: BundleVerifierPageLifecycleV4Data,
    pub pricing: BundleVerifierPagePricingV4Data,
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleVerifierPageV4 {
    pub header: AccountHeaderV1,
    pub data: RawBundleVerifierPageV2Data,
    pub lifecycle: BundleVerifierPageLifecycleV4Data,
    pub pricing: BundleVerifierPagePricingV4Data,
    pub flux_pricing: FluxPagePricing,
}

#[derive(ShankType)]
#[repr(C)]
pub struct RawBundleVerificationDisputeV2Data {
    pub bundle_escrow: Pubkey,
    /// See `BUNDLE_VERIFICATION_DISPUTE_V2_KIND_*` constants.
    pub kind: u8,
    /// See `VERIFICATION_VERDICT_V2_*` constants.
    pub original_verdict: u8,
    pub bump: u8,
    pub replacement_verifier_count: u8,
    pub replacement_verifier_quorum: u8,
    #[padding]
    pub reserved0: [u8; 3],
    pub replacement_verifiers: [Pubkey; 3],
    pub replacement_deadline_slot: u64,
    pub bond_lamports: u64,
    pub bond_refund_recipient: Pubkey,
}

/// PDA seeds: `bundle_verification_dispute_v2`, bundle escrow.
#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleVerificationDisputeV2 {
    pub header: AccountHeaderV1,
    pub data: RawBundleVerificationDisputeV2Data,
}

// Shank accepts named array elements. The generator expands this alias for both evidence layouts.
type PageHashV4 = [u8; 32];

#[derive(ShankType)]
#[repr(C)]
pub struct BundleDisputeEvidenceV4Data {
    pub verification_hash: [u8; 32],
    pub page_hashes: [PageHashV4; 3],
    pub authorized: u8,
    /// Byte 0 is the bond disposition (0 pending, 1 refundable, 2 forfeited, 3 burned). Bytes 1..5 are the little-endian round.
    pub reserved: [u8; 7],
}

#[derive(ShankAccount)]
#[repr(C)]
pub struct BundleVerificationDisputeV4 {
    pub header: AccountHeaderV1,
    pub data: RawBundleVerificationDisputeV2Data,
    pub evidence: BundleDisputeEvidenceV4Data,
}

/// PDA seeds: `miner_flux_balance`, miner public key.
#[derive(ShankAccount)]
#[repr(C)]
pub struct MinerFluxBalance {
    pub header: AccountHeaderV1,
    pub amb: u64,
    pub lamports: u32,
    pub micro_lamports: u32,
}

/// PDA seeds: `global_config`, `policy_v2`.
#[derive(ShankAccount)]
#[repr(C)]
pub struct ConfigPolicyV2 {
    pub bump: u64,
    pub minimum_bundle_auction_pairs: u64,
    pub policy_flags: u64,
    pub max_auction_credits_per_update: u64,
    pub admin_authorities: [Pubkey; 8],
    pub service_authorities: [Pubkey; 16],
    pub v2_verifiers_per_auction: u8,
    pub v2_verifier_quorum: u8,
    /// Bytes 0..2 are the little-endian dispute bond rate in basis points. Byte 2 marks an unpaid ordinary award.
    pub reserved1: [u8; 6],
    pub tier_configs: [RequestTierConfigV2; 5],
    pub missed_verification_dispute_window_slots: u64,
    pub dispute_verification_window_slots: u64,
    pub paid_verification_dispute_window_slots: u64,
    pub paid_verification_dispute_bond_lamports: u64,
    pub small_credit_mint: Pubkey,
    pub small_credit_enabled: u8,
    #[padding]
    pub reserved_small_credit_enabled: [u8; 31],
    pub small_credit_slash_authority: Pubkey,
    pub small_credit_slash_sequence: u64,
    #[padding]
    pub reserved_small_credit_slash_sequence: [u8; 24],
    pub replay: ReplayPolicyV1,
    pub v2_account_layout_version: u8,
    #[padding]
    pub reserved2: [u8; 7],
    #[padding]
    pub reserved_tail: [u8; 16],
}

#[derive(ShankType)]
#[repr(C)]
pub struct ReservedWordV2 {
    pub bytes: [u8; 32],
}

/// Constants copied into the generated IDLs by `tools/idl/generate.mjs`.
pub mod constants {
    pub const PROGRAM_ID: &str = "Auction111111111111111111111111111111111111";
    pub const CONFIG_POLICY_V2_SEED: &str = "policy_v2";
    pub const BUNDLE_ESCROW_V2_SEED: &str = "bundle_escrow_v2";
    pub const BUNDLE_VERIFIER_PAGE_V2_SEED: &str = "bundle_verifier_page_v2";
    pub const BUNDLE_DISPUTE_VERIFIER_PAGE_V2_SEED: &str = "bundle_dispute_verifier_page_v2";
    pub const BUNDLE_VERIFICATION_DISPUTE_V2_SEED: &str = "bundle_verification_dispute_v2";
    pub const MAX_VERIFIERS_PER_AUCTION: u64 = 3;
    pub const MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES: u64 = 6;
}
