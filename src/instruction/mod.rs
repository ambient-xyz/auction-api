use bytemuck::Pod;
use num_enum::{IntoPrimitive, TryFromPrimitive};

mod authorize_bundle_dispute_evidence_v4;
mod claim_payments;
mod claim_small_credits_v4;
mod claim_verifier_lstake_v2;
mod claim_winner_lstake_v2;
mod close_bundle_verifier_page_v4;
mod commit_auction_settlement_v2;
mod commit_auction_settlement_v3;
mod commit_small_auction_settlement_v4;
mod dispute_bundle_verification_v2;
mod expire_bundle_escrow_v2;
mod finalize_bundle_verification_v2;
mod flux_earnings;
mod init_bundle_verifier_page_v2;
mod init_config_policy_v2;
mod open_bundle_escrow_v2;
mod post_bundle_pricing;
mod post_bundle_result_v2;
mod seal_bundle_pricing;
mod select_bundle_verifiers_v2;
mod set_config_policy_v2;
mod slash_small_credits;

use crate::macros::impl_instruction_data;
pub use authorize_bundle_dispute_evidence_v4::*;
pub use claim_payments::*;
pub use claim_small_credits_v4::*;
pub use claim_verifier_lstake_v2::*;
pub use claim_winner_lstake_v2::*;
pub use close_bundle_verifier_page_v4::*;
pub use commit_auction_settlement_v2::*;
pub use commit_auction_settlement_v3::*;
pub use commit_small_auction_settlement_v4::*;
pub use dispute_bundle_verification_v2::*;
pub use expire_bundle_escrow_v2::*;
pub use finalize_bundle_verification_v2::*;
pub use flux_earnings::*;
pub use init_bundle_verifier_page_v2::*;
pub use init_config_policy_v2::*;
pub use open_bundle_escrow_v2::*;
pub use post_bundle_pricing::*;
pub use post_bundle_result_v2::*;
pub use seal_bundle_pricing::*;
pub use select_bundle_verifiers_v2::*;
pub use set_config_policy_v2::*;
pub use slash_small_credits::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, TryFromPrimitive, IntoPrimitive)]
#[repr(u8)]
pub enum AuctionInstruction {
    OpenBundleEscrowV2 = 12,
    CommitAuctionSettlementV2 = 13,
    PostBundleResultV2 = 14,
    FinalizeBundleVerificationV2 = 15,
    ClaimWinnerLstakeV2 = 16,
    ClaimVerifierLstakeV2 = 17,
    ExpireBundleEscrowV2 = 18,
    InitConfigPolicyV2 = 19,
    SetConfigPolicyV2 = 20,
    InitBundleVerifierPageV2 = 21,
    DisputeBundleVerificationV2 = 22,
    SelectBundleVerifiersV2 = 23,
    SlashSmallCredits = 25,
    // 24 and 25 are reserved by the separate Small instruction family.
    OpenBundleEscrowV4 = 26,
    CloseBundleVerifierPageV4 = 27,
    AuthorizeBundleDisputeEvidenceV4 = 28,
    ClaimSmallCreditsV4 = 29,
    OpenPricedBundleEscrowV4 = 30,
    PostBundlePricing = 31,
    SealBundlePricing = 32,
    CommitAuctionSettlementV3 = 33,
    OpenSmallBundleEscrowV4 = 34,
    CommitSmallAuctionSettlementV4 = 35,
    ClaimFluxEarnings = 41,
    WithdrawFluxEarnings = 42,
    ClaimBundleRefund = 43,
    ClaimDisputeBond = 44,
}

pub trait InstructionBytes: Pod {
    const INSTRUCTION: AuctionInstruction;
    fn to_bytes(&self) -> Vec<u8> {
        [
            vec![Self::INSTRUCTION.into()],
            bytemuck::bytes_of::<Self>(self).to_vec(),
        ]
        .concat()
    }
}
pub trait InstructionData<'a>: InstructionBytes + TryFrom<&'a [u8]> {}
pub trait InstructionAccounts<'a, T> {
    fn iter(&'a self) -> impl Iterator<Item = &'a T>
    where
        T: 'a;
    fn iter_owned(&'a self) -> impl Iterator<Item = T>
    where
        T: Clone + 'a,
    {
        self.iter().cloned()
    }
}

impl_instruction_data!(
    OpenBundleEscrowV2Args => OpenBundleEscrowV2,
    OpenBundleEscrowV4Args => OpenBundleEscrowV4,
    CloseBundleVerifierPageV4Args => CloseBundleVerifierPageV4,
    AuthorizeBundleDisputeEvidenceV4Args => AuthorizeBundleDisputeEvidenceV4,
    CommitAuctionSettlementV2Args => CommitAuctionSettlementV2,
    PostBundleResultV2Args => PostBundleResultV2,
    FinalizeBundleVerificationV2Args => FinalizeBundleVerificationV2,
    ClaimWinnerLstakeV2Args => ClaimWinnerLstakeV2,
    ClaimSmallCreditsV4Args => ClaimSmallCreditsV4,
    ClaimVerifierLstakeV2Args => ClaimVerifierLstakeV2,
    ExpireBundleEscrowV2Args => ExpireBundleEscrowV2,
    InitConfigPolicyV2Args => InitConfigPolicyV2,
    SetConfigPolicyV2Args => SetConfigPolicyV2,
    SetConfigPolicySmallV3Args => SetConfigPolicyV2,
    InitConfigPolicySmallV3Args => InitConfigPolicyV2,
    InitBundleVerifierPageV2Args => InitBundleVerifierPageV2,
    DisputeBundleVerificationV2Args => DisputeBundleVerificationV2,
    DisputeBundleVerificationV2RoundArgs => DisputeBundleVerificationV2,
    SelectBundleVerifiersV2Args => SelectBundleVerifiersV2,
    PostBundleResultV3Args => PostBundleResultV2,
    SlashSmallCreditsArgs => SlashSmallCredits,
    OpenPricedBundleEscrowV4Args => OpenPricedBundleEscrowV4,
    PostBundlePricingArgs => PostBundlePricing,
    PostFluxBundlePricingArgs => PostBundlePricing,
    ClaimFluxEarningsArgs => ClaimFluxEarnings,
    WithdrawFluxEarningsArgs => WithdrawFluxEarnings,
    ClaimBundleRefundArgs => ClaimBundleRefund,
    ClaimDisputeBondArgs => ClaimDisputeBond,
    SealBundlePricingArgs => SealBundlePricing,
    CommitAuctionSettlementV3Args => CommitAuctionSettlementV3,
    OpenSmallBundleEscrowV4Args => OpenSmallBundleEscrowV4,
    CommitSmallAuctionSettlementV4Args => CommitSmallAuctionSettlementV4,
);
