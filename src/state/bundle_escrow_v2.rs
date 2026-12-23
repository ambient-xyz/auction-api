use super::{
    AccountDiscriminator, AccountHeaderV1, AccountLayoutVersion, FluxEscrowAward,
    ParsedAccountLayout, Pubkey, RequestTier, CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES,
    MICRO_LAMPORTS_PER_LAMPORT,
};
use crate::error::AuctionError;
use crate::MAX_VERIFIERS_PER_AUCTION;
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use solana_zero_copy::unaligned::U16;
use std::ops::{Deref, DerefMut};

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct RawBundleEscrowV2Data {
    pub status: BundleEscrowV2Status,
    pub reward_tier: u64,
    pub coordinator: Pubkey,
    pub requester_refund_recipient: Pubkey,
    pub bundle_version: u32,
    pub _reserved0: [u8; 4],
    pub bundle_hash: [u8; 32],
    pub total_input_tokens: u64,
    pub max_output_tokens: u64,
    pub escrow_lamports: u64,
    pub winner_node_pubkey: Pubkey,
    pub winner_vote_account: Pubkey,
    pub clearing_price_per_output_token: u64,
    pub selected_verifiers: [Pubkey; MAX_VERIFIERS_PER_AUCTION],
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
    pub paid_dispute_bond_bps: U16,
    pub ordinary_payout_pending: u8,
    pub _reserved1: u8,
    pub verifier_reward_remaining: [u64; MAX_VERIFIERS_PER_AUCTION],
}

pub type BundleEscrowV2 = RawBundleEscrowV2Data;

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleEscrowV3SmallData {
    pub mint: Pubkey,
}

pub const VERIFIER_SELECTION_PHASE_INITIAL: u8 = 0;
pub const VERIFIER_SELECTION_PHASE_REPLACEMENT: u8 = 1;

#[derive(Pod, Clone, Copy, Zeroable, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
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

impl Default for BundleEscrowV2ReservedData {
    fn default() -> Self {
        Self {
            provisional_challenge_deadline_slot: 0,
            verifier_selection_slot: 0,
            verifier_selection_epoch: 0,
            paid_verification_dispute_bond_lamports: 0,
            winner_auction_credits: 0,
            max_auction_credits_per_update: 0,
            missed_verification_dispute_window_slots: 0,
            replacement_verification_window_slots: 0,
            paid_verification_dispute_window_slots: 0,
            verifier_selection_phase: VERIFIER_SELECTION_PHASE_INITIAL,
            verifier_selection_pending: 0,
            verifier_count: 0,
            verifier_quorum: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidBundleEscrowV2Transition {
    pub from: BundleEscrowV2Status,
    pub to: BundleEscrowV2Status,
}

impl InvalidBundleEscrowV2Transition {
    const fn new(from: BundleEscrowV2Status, to: BundleEscrowV2Status) -> Self {
        Self { from, to }
    }
}

#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleEscrowLifecycleV4Data {
    pub expected_page_count: u8,
    /// Bits 0..3 track canonical pages; bits 3..6 track dispute staging pages.
    pub allocated_page_bitmap: u8,
    /// The program revision determines which four bytes hold the dispute round.
    pub dispute_round_bytes: [u8; 6],
    pub small_credit_mint: Pubkey,
    pub small_credit_amount: u64,
}

impl BundleEscrowLifecycleV4Data {
    /// Only for replay-enabled programs. Older programs store part of the round here.
    pub fn replay_lane_enabled(&self) -> bool {
        let [flag, ..] = self.dispute_round_bytes;
        flag == 1
    }

    /// Only for replay-enabled programs. Preserves the reserved byte and the round.
    pub fn set_replay_lane_enabled(&mut self, enabled: bool) {
        let [flag, ..] = &mut self.dispute_round_bytes;
        *flag = u8::from(enabled);
    }

    /// Reads the round on replay-enabled programs. Round zero uses the original dispute address.
    pub fn replay_dispute_round(&self) -> u32 {
        let [_, _, round @ ..] = self.dispute_round_bytes;
        u32::from_le_bytes(round)
    }

    pub fn set_replay_dispute_round(&mut self, round: u32) {
        let [b0, b1, ..] = self.dispute_round_bytes;
        let [r0, r1, r2, r3] = round.to_le_bytes();
        self.dispute_round_bytes = [b0, b1, r0, r1, r2, r3];
    }

    /// Checked increment for replay-enabled programs. Returns `None` without mutating state at `u32::MAX`.
    pub fn try_advance_replay_dispute_round(&mut self) -> Option<u32> {
        let next = self.replay_dispute_round().checked_add(1)?;
        self.set_replay_dispute_round(next);
        Some(next)
    }

    /// Saturating wrapper kept for legacy callers; prefer [`Self::try_advance_replay_dispute_round`].
    pub fn advance_replay_dispute_round(&mut self) {
        self.set_replay_dispute_round(self.replay_dispute_round().saturating_add(1));
    }

    /// Reads the round on programs that predate replay support.
    pub fn pre_replay_dispute_round(&self) -> u32 {
        let [round @ .., _, _] = self.dispute_round_bytes;
        u32::from_le_bytes(round)
    }

    /// Writes the round on programs that predate replay support.
    pub fn set_pre_replay_dispute_round(&mut self, round: u32) {
        let [.., b4, b5] = self.dispute_round_bytes;
        let [r0, r1, r2, r3] = round.to_le_bytes();
        self.dispute_round_bytes = [r0, r1, r2, r3, b4, b5];
    }

    /// Checked increment for programs that predate replay support. Returns `None` without mutating state at `u32::MAX`.
    pub fn try_advance_pre_replay_dispute_round(&mut self) -> Option<u32> {
        let next = self.pre_replay_dispute_round().checked_add(1)?;
        self.set_pre_replay_dispute_round(next);
        Some(next)
    }

    /// Saturating wrapper kept for legacy callers; prefer [`Self::try_advance_pre_replay_dispute_round`].
    pub fn advance_pre_replay_dispute_round(&mut self) {
        self.set_pre_replay_dispute_round(self.pre_replay_dispute_round().saturating_add(1));
    }
}

/// Pricing metadata in the combined V4 layout.
#[derive(Pod, Clone, Copy, Zeroable, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Deserialize, Serialize))]
#[repr(C)]
pub struct BundleEscrowPricingV4Data {
    /// Bits 0..3 track which canonical pages had pricing information filled in
    pub pricing_posted_page_bitmap: u8,
    pub pricing_sealed: u8,
    pub _reserved0: [u8; 6],

    /// Hash of agreed pricing table
    pub pricing_commitment: [u8; 32],
}

impl BundleEscrowPricingV4Data {
    /// Checks structural consistency between `pricing_commitment`, `pricing_sealed`,
    /// `pricing_posted_page_bitmap`, and `_reserved0`.
    pub const fn is_consistent(&self) -> bool {
        const ALL_PAGES_MASK: u8 = (1u8 << 3) - 1;
        const _: () = assert!(crate::MAX_BUNDLE_VERIFIER_PAGES == 3);

        let [r0, r1, r2, r3, r4, r5] = self._reserved0;
        if (r0 | r1 | r2 | r3 | r4 | r5) != 0 {
            return false;
        }
        if self.pricing_sealed > 1 || (self.pricing_posted_page_bitmap & !ALL_PAGES_MASK) != 0 {
            return false;
        }
        let [c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12, c13, c14, c15, c16, c17, c18, c19, c20, c21, c22, c23, c24, c25, c26, c27, c28, c29, c30, c31] =
            self.pricing_commitment;
        let commitment_is_zero = (c0
            | c1
            | c2
            | c3
            | c4
            | c5
            | c6
            | c7
            | c8
            | c9
            | c10
            | c11
            | c12
            | c13
            | c14
            | c15
            | c16
            | c17
            | c18
            | c19
            | c20
            | c21
            | c22
            | c23
            | c24
            | c25
            | c26
            | c27
            | c28
            | c29
            | c30
            | c31)
            == 0;
        if commitment_is_zero {
            self.pricing_sealed == 0 && self.pricing_posted_page_bitmap == 0
        } else {
            true
        }
    }
}

#[derive(Debug)]
pub struct BundleEscrowV2Ref<'a> {
    header: &'a AccountHeaderV1,
    layout: ParsedAccountLayout,
    raw: &'a RawBundleEscrowV2Data,
    tail: &'a [u8],
}

#[derive(Debug)]
pub struct BundleEscrowV2Mut<'a> {
    header: &'a mut AccountHeaderV1,
    layout: ParsedAccountLayout,
    raw: &'a mut RawBundleEscrowV2Data,
    tail: &'a mut [u8],
}

const LIFECYCLE_V4_START: usize = CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES;
const LIFECYCLE_V4_END: usize =
    LIFECYCLE_V4_START + std::mem::size_of::<BundleEscrowLifecycleV4Data>();
const PRICING_V4_END: usize =
    RawBundleEscrowV2Data::LEN_V4_ORIGINAL - RawBundleEscrowV2Data::LEN_V1;
const PRICING_V4_START: usize = PRICING_V4_END - std::mem::size_of::<BundleEscrowPricingV4Data>();
const FLUX_AWARD_START: usize = PRICING_V4_END;

impl<'a> BundleEscrowV2Ref<'a> {
    /// Calculates the bond from the full saved payout, including any Flux fraction.
    pub fn paid_dispute_bond_lamports(&self, minimum: u64) -> Option<u64> {
        self.raw.dispute_bond_with_award(minimum, self.flux_award())
    }

    pub fn lifecycle(&self) -> Option<&BundleEscrowLifecycleV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get(LIFECYCLE_V4_START..LIFECYCLE_V4_END)?;
        bytemuck::try_from_bytes(slice).ok()
    }

    pub fn pricing(&self) -> Option<&BundleEscrowPricingV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get(PRICING_V4_START..PRICING_V4_END)?;
        bytemuck::try_from_bytes(slice).ok()
    }

    pub fn flux_award(&self) -> Option<&FluxEscrowAward> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get(FLUX_AWARD_START..)?;
        bytemuck::try_from_bytes(slice).ok()
    }

    pub fn header(&self) -> &AccountHeaderV1 {
        self.header
    }

    pub fn layout(&self) -> ParsedAccountLayout {
        self.layout
    }

    pub fn as_raw(&self) -> &RawBundleEscrowV2Data {
        self.raw
    }

    pub fn request_tier(&self) -> Result<RequestTier, AuctionError> {
        self.raw.request_tier()
    }

    pub fn into_raw(self) -> &'a RawBundleEscrowV2Data {
        self.raw
    }

    pub fn reserved_v2(&self) -> Option<&BundleEscrowV2ReservedData> {
        if !matches!(
            self.layout().version,
            AccountLayoutVersion::V2 | AccountLayoutVersion::V4
        ) {
            return None;
        }
        let slice = self
            .tail
            .get(..CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES)?;
        bytemuck::try_from_bytes(slice).ok()
    }

    pub fn provisional_challenge_deadline_slot(&self) -> u64 {
        self.reserved_v2()
            .map(|reserved| reserved.provisional_challenge_deadline_slot)
            .unwrap_or(0)
    }

    pub fn small_v3(&self) -> Option<&BundleEscrowV3SmallData> {
        if self.layout().version != AccountLayoutVersion::V3 {
            return None;
        }
        bytemuck::try_from_bytes(self.tail).ok()
    }
}

impl Deref for BundleEscrowV2Ref<'_> {
    type Target = RawBundleEscrowV2Data;

    fn deref(&self) -> &Self::Target {
        self.raw
    }
}

impl<'a> BundleEscrowV2Mut<'a> {
    /// Calculates the bond from the full saved payout, including any Flux fraction.
    pub fn paid_dispute_bond_lamports(&self, minimum: u64) -> Option<u64> {
        self.raw.dispute_bond_with_award(minimum, self.flux_award())
    }

    pub fn lifecycle(&self) -> Option<&BundleEscrowLifecycleV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get(LIFECYCLE_V4_START..LIFECYCLE_V4_END)?;
        bytemuck::try_from_bytes(slice).ok()
    }

    pub fn lifecycle_mut(&mut self) -> Option<&mut BundleEscrowLifecycleV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get_mut(LIFECYCLE_V4_START..LIFECYCLE_V4_END)?;
        bytemuck::try_from_bytes_mut(slice).ok()
    }

    pub fn pricing(&self) -> Option<&BundleEscrowPricingV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get(PRICING_V4_START..PRICING_V4_END)?;
        bytemuck::try_from_bytes(slice).ok()
    }

    pub fn flux_award(&self) -> Option<&FluxEscrowAward> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get(FLUX_AWARD_START..)?;
        bytemuck::try_from_bytes(slice).ok()
    }

    pub fn pricing_mut(&mut self) -> Option<&mut BundleEscrowPricingV4Data> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get_mut(PRICING_V4_START..PRICING_V4_END)?;
        bytemuck::try_from_bytes_mut(slice).ok()
    }

    pub fn flux_award_mut(&mut self) -> Option<&mut FluxEscrowAward> {
        if self.layout().version != AccountLayoutVersion::V4 {
            return None;
        }
        let slice = self.tail.get_mut(FLUX_AWARD_START..)?;
        bytemuck::try_from_bytes_mut(slice).ok()
    }

    pub fn header(&self) -> &AccountHeaderV1 {
        self.header
    }

    pub fn layout(&self) -> ParsedAccountLayout {
        self.layout
    }

    pub fn as_raw(&self) -> &RawBundleEscrowV2Data {
        self.raw
    }

    pub fn header_mut(&mut self) -> &mut AccountHeaderV1 {
        self.header
    }

    pub fn request_tier(&self) -> Result<RequestTier, AuctionError> {
        self.raw.request_tier()
    }

    pub fn as_raw_mut(&mut self) -> &mut RawBundleEscrowV2Data {
        self.raw
    }

    pub fn into_raw(self) -> &'a mut RawBundleEscrowV2Data {
        self.raw
    }

    pub fn reserved_v2(&self) -> Option<&BundleEscrowV2ReservedData> {
        if !matches!(
            self.layout().version,
            AccountLayoutVersion::V2 | AccountLayoutVersion::V4
        ) {
            return None;
        }
        let slice = self
            .tail
            .get(..CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES)?;
        bytemuck::try_from_bytes(slice).ok()
    }

    pub fn reserved_v2_mut(&mut self) -> Option<&mut BundleEscrowV2ReservedData> {
        if !matches!(
            self.layout().version,
            AccountLayoutVersion::V2 | AccountLayoutVersion::V4
        ) {
            return None;
        }
        let slice = self
            .tail
            .get_mut(..CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES)?;
        bytemuck::try_from_bytes_mut(slice).ok()
    }

    pub fn provisional_challenge_deadline_slot(&self) -> u64 {
        self.reserved_v2()
            .map(|reserved| reserved.provisional_challenge_deadline_slot)
            .unwrap_or(0)
    }

    pub fn set_provisional_challenge_deadline_slot(&mut self, slot: u64) -> bool {
        let Some(reserved) = self.reserved_v2_mut() else {
            return false;
        };
        reserved.provisional_challenge_deadline_slot = slot;
        true
    }

    pub fn begin_verifier_selection(
        &mut self,
        slot: u64,
        epoch: u64,
        phase: u8,
        verifier_count: u8,
        verifier_quorum: u8,
    ) -> bool {
        let Some(reserved) = self.reserved_v2_mut() else {
            return false;
        };
        if reserved.verifier_selection_pending != 0 {
            return false;
        }
        reserved.verifier_selection_slot = slot;
        reserved.verifier_selection_epoch = epoch;
        reserved.verifier_selection_phase = phase;
        reserved.verifier_selection_pending = 1;
        reserved.verifier_count = verifier_count;
        reserved.verifier_quorum = verifier_quorum;
        true
    }

    pub fn complete_verifier_selection(&mut self) -> bool {
        let Some(reserved) = self.reserved_v2_mut() else {
            return false;
        };
        if reserved.verifier_selection_pending == 0 {
            return false;
        }
        reserved.verifier_selection_pending = 0;
        true
    }

    pub fn small_v3(&self) -> Option<&BundleEscrowV3SmallData> {
        if self.layout().version != AccountLayoutVersion::V3 {
            return None;
        }
        bytemuck::try_from_bytes(&*self.tail).ok()
    }

    pub fn small_v3_mut(&mut self) -> Option<&mut BundleEscrowV3SmallData> {
        if self.layout().version != AccountLayoutVersion::V3 {
            return None;
        }
        bytemuck::try_from_bytes_mut(self.tail).ok()
    }
}

impl Deref for BundleEscrowV2Mut<'_> {
    type Target = RawBundleEscrowV2Data;

    fn deref(&self) -> &Self::Target {
        self.raw
    }
}

impl DerefMut for BundleEscrowV2Mut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.raw
    }
}

impl RawBundleEscrowV2Data {
    pub fn request_tier(&self) -> Result<RequestTier, AuctionError> {
        RequestTier::try_from(self.reward_tier)
            .map_err(|_| AuctionError::InvalidBundleEscrowV2State)
    }

    /// Older settlements paid ordinary earnings directly and left this byte zero.
    pub fn ordinary_payout_pending(&self) -> bool {
        self.ordinary_payout_pending != 0
    }

    pub fn set_ordinary_payout_pending(&mut self, pending: bool) {
        self.ordinary_payout_pending = u8::from(pending);
    }

    /// Escrows opened before the rate was introduced have a zero rate.
    pub fn paid_dispute_bond_bps(&self) -> u16 {
        u16::from(self.paid_dispute_bond_bps)
    }

    pub fn set_paid_dispute_bond_bps(&mut self, bps: u16) {
        self.paid_dispute_bond_bps = bps.into();
    }

    /// Calculates the bond from the whole lamports in the raw account prefix.
    /// Use the full escrow view for a payout that includes a Flux fraction.
    pub fn paid_dispute_bond_lamports(&self, minimum: u64) -> Option<u64> {
        self.dispute_bond_with_award(minimum, None)
    }

    fn dispute_bond_with_award(
        &self,
        minimum: u64,
        award: Option<&FluxEscrowAward>,
    ) -> Option<u64> {
        let bps = self.paid_dispute_bond_bps();
        if bps > 10_000 {
            return None;
        }
        let fraction = match award {
            None => 0,
            Some(award) => {
                if !award.is_valid() {
                    return None;
                }
                award.micro_lamports
            }
        };
        const SCALE: u128 = 1_000_000;
        const _: () = assert!(MICRO_LAMPORTS_PER_LAMPORT == 1_000_000);
        const BOND_DENOM: u128 = 10_000 * SCALE;

        let payout = u128::from(self.winner_payout_lamports)
            .checked_mul(SCALE)?
            .checked_add(u128::from(fraction))?;
        let bond = payout.checked_mul(u128::from(bps))?.div_ceil(BOND_DENOM);
        Some(minimum.max(u64::try_from(bond).ok()?))
    }

    pub const PAYLOAD_LEN: usize = std::mem::size_of::<RawBundleEscrowV2Data>();
    pub const LEN: usize = Self::LEN_V1;
    pub const LEN_V1: usize = AccountHeaderV1::LEN + Self::PAYLOAD_LEN;
    pub const LEN_V2: usize =
        AccountHeaderV1::LEN + Self::PAYLOAD_LEN + CONFIG_POLICY_V2_BUNDLE_ESCROW_RESERVED_BYTES;

    pub const LEN_V3: usize = Self::LEN_V1 + std::mem::size_of::<BundleEscrowV3SmallData>();

    pub const LEN_V4_ORIGINAL: usize = Self::LEN_V2
        + std::mem::size_of::<BundleEscrowLifecycleV4Data>()
        + std::mem::size_of::<BundleEscrowPricingV4Data>();
    pub const LEN_V4: usize = Self::LEN_V4_ORIGINAL + std::mem::size_of::<FluxEscrowAward>();

    pub const fn account_len(version: AccountLayoutVersion) -> usize {
        match version {
            AccountLayoutVersion::V1 => Self::LEN_V1,
            AccountLayoutVersion::V2 => Self::LEN_V2,
            AccountLayoutVersion::V3 => Self::LEN_V3,
            AccountLayoutVersion::V4 => Self::LEN_V4,
            AccountLayoutVersion::LegacyV0 => 0,
        }
    }

    fn supports_len(version: AccountLayoutVersion, len: usize) -> bool {
        (version == AccountLayoutVersion::V4 && len == Self::LEN_V4_ORIGINAL)
            || (len != 0 && len == Self::account_len(version))
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<BundleEscrowV2Ref<'_>> {
        let (header_bytes, raw_bytes) = bytes.split_at_checked(AccountHeaderV1::LEN)?;
        let header = bytemuck::try_from_bytes::<AccountHeaderV1>(header_bytes).ok()?;
        let layout = header.layout()?;
        if layout.discriminator != AccountDiscriminator::BundleEscrowV2 {
            return None;
        }
        if !Self::supports_len(layout.version, bytes.len()) {
            return None;
        }

        let (raw_bytes, tail) = raw_bytes.split_at_checked(Self::PAYLOAD_LEN)?;
        let raw = bytemuck::try_from_bytes::<RawBundleEscrowV2Data>(raw_bytes).ok()?;
        Some(BundleEscrowV2Ref {
            header,
            layout,
            raw,
            tail,
        })
    }

    pub fn from_bytes_mut(bytes: &mut [u8]) -> Option<BundleEscrowV2Mut<'_>> {
        let bytes_len = bytes.len();
        let (header_bytes, raw_bytes) = bytes.split_at_mut_checked(AccountHeaderV1::LEN)?;
        let header = bytemuck::try_from_bytes_mut::<AccountHeaderV1>(header_bytes).ok()?;
        let layout = header.layout()?;
        if layout.discriminator != AccountDiscriminator::BundleEscrowV2 {
            return None;
        }
        if !Self::supports_len(layout.version, bytes_len) {
            return None;
        }

        let (raw_bytes, tail) = raw_bytes.split_at_mut_checked(Self::PAYLOAD_LEN)?;
        let raw = bytemuck::try_from_bytes_mut::<RawBundleEscrowV2Data>(raw_bytes).ok()?;
        Some(BundleEscrowV2Mut {
            header,
            layout,
            raw,
            tail,
        })
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        Self::from_bytes(bytes).map(|account| *account.as_raw())
    }

    pub fn write_v1_bytes(&self, bytes: &mut [u8]) -> bool {
        self.write_bytes_with_layout(bytes, AccountLayoutVersion::V1)
    }

    pub fn write_v2_bytes(&self, bytes: &mut [u8]) -> bool {
        self.write_bytes_with_layout(bytes, AccountLayoutVersion::V2)
    }

    pub fn write_v3_bytes(&self, bytes: &mut [u8]) -> bool {
        self.write_bytes_with_layout(bytes, AccountLayoutVersion::V3)
    }

    pub fn write_bytes_with_layout(&self, bytes: &mut [u8], version: AccountLayoutVersion) -> bool {
        if !Self::supports_len(version, bytes.len()) {
            return false;
        }

        let Some((header_bytes, raw_bytes)) = bytes.split_at_mut_checked(AccountHeaderV1::LEN)
        else {
            return false;
        };
        let Some((raw_bytes, reserved_bytes)) = raw_bytes.split_at_mut_checked(Self::PAYLOAD_LEN)
        else {
            return false;
        };
        header_bytes.copy_from_slice(bytemuck::bytes_of(&AccountHeaderV1::with_version(
            AccountDiscriminator::BundleEscrowV2,
            version,
        )));
        raw_bytes.copy_from_slice(bytemuck::bytes_of(self));
        reserved_bytes.fill(0);
        true
    }

    pub fn commit_award(
        &mut self,
        auction_hash: [u8; 32],
        winner_node_pubkey: Pubkey,
        winner_vote_account: Pubkey,
        clearing_price_per_output_token: u64,
    ) -> Result<(), InvalidBundleEscrowV2Transition> {
        if self.status != BundleEscrowV2Status::Open {
            return Err(InvalidBundleEscrowV2Transition::new(
                self.status,
                BundleEscrowV2Status::Awarded,
            ));
        }

        self.auction_hash = auction_hash;
        self.winner_node_pubkey = winner_node_pubkey;
        self.winner_vote_account = winner_vote_account;
        self.clearing_price_per_output_token = clearing_price_per_output_token;

        Ok(())
    }

    pub fn complete_award(
        &mut self,
        selected_verifiers: [Pubkey; MAX_VERIFIERS_PER_AUCTION],
    ) -> Result<(), InvalidBundleEscrowV2Transition> {
        if self.status != BundleEscrowV2Status::Open {
            return Err(InvalidBundleEscrowV2Transition::new(
                self.status,
                BundleEscrowV2Status::Awarded,
            ));
        }

        self.selected_verifiers = selected_verifiers;
        self.status = BundleEscrowV2Status::Awarded;

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn award(
        &mut self,
        auction_hash: [u8; 32],
        winner_node_pubkey: Pubkey,
        winner_vote_account: Pubkey,
        clearing_price_per_output_token: u64,
        selected_verifiers: [Pubkey; MAX_VERIFIERS_PER_AUCTION],
    ) -> Result<(), InvalidBundleEscrowV2Transition> {
        self.commit_award(
            auction_hash,
            winner_node_pubkey,
            winner_vote_account,
            clearing_price_per_output_token,
        )?;
        self.complete_award(selected_verifiers)
    }

    pub fn post_result(
        &mut self,
        result_hash: [u8; 32],
        posted_output_tokens: u64,
    ) -> Result<(), InvalidBundleEscrowV2Transition> {
        if self.status != BundleEscrowV2Status::Awarded {
            return Err(InvalidBundleEscrowV2Transition::new(
                self.status,
                BundleEscrowV2Status::ResultPosted,
            ));
        }

        self.result_hash = result_hash;
        self.posted_output_tokens = posted_output_tokens;
        self.status = BundleEscrowV2Status::ResultPosted;

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finalize(
        &mut self,
        final_status: BundleEscrowV2Status,
        verification_hash: [u8; 32],
        accepted_output_tokens: u64,
        winner_payout_lamports: u64,
        quorum_verifier_bitmap: u8,
        verifier_page_count: u8,
        verifier_reward_remaining: [u64; MAX_VERIFIERS_PER_AUCTION],
    ) -> Result<(), InvalidBundleEscrowV2Transition> {
        match (self.status, final_status) {
            (
                BundleEscrowV2Status::ResultPosted,
                BundleEscrowV2Status::FinalizedVerified
                | BundleEscrowV2Status::FinalizedRejected
                | BundleEscrowV2Status::ProvisionalVerified
                | BundleEscrowV2Status::ProvisionalRejected,
            )
            | (
                BundleEscrowV2Status::Disputed,
                BundleEscrowV2Status::FinalizedVerified | BundleEscrowV2Status::FinalizedRejected,
            )
            | (
                BundleEscrowV2Status::ProvisionalVerified,
                BundleEscrowV2Status::FinalizedVerified,
            )
            | (
                BundleEscrowV2Status::ProvisionalRejected,
                BundleEscrowV2Status::FinalizedRejected,
            ) => {}
            _ => {
                return Err(InvalidBundleEscrowV2Transition::new(
                    self.status,
                    final_status,
                ))
            }
        }

        self.verification_hash = verification_hash;
        self.accepted_output_tokens = accepted_output_tokens;
        self.winner_payout_lamports = winner_payout_lamports;
        self.quorum_verifier_bitmap = quorum_verifier_bitmap;
        self.verifier_page_count = verifier_page_count;
        self.verifier_reward_remaining = verifier_reward_remaining;
        self.status = final_status;

        Ok(())
    }

    /// Deducts `claimed_amount` from `verifier_reward_remaining[verifier_index]` without panicking.
    /// Returns `None` without mutating state when `verifier_index` is out of bounds or
    /// `claimed_amount` exceeds the remaining reward. Returns `Some(true)` once the remaining
    /// reward reaches zero (setting the claimed bitmap bit), or `Some(false)` for partial claims.
    pub fn try_claim_verifier_reward(
        &mut self,
        verifier_index: usize,
        claimed_amount: u64,
    ) -> Option<bool> {
        let shift = u32::try_from(verifier_index).ok()?;
        let bit = 1u8.checked_shl(shift)?;
        let slot = self.verifier_reward_remaining.get_mut(verifier_index)?;
        let remaining = slot.checked_sub(claimed_amount)?;
        *slot = remaining;
        if remaining == 0 {
            self.verifier_reward_claimed_bitmap |= bit;
        }
        Some(remaining == 0)
    }

    /// Panic-free wrapper around [`Self::try_claim_verifier_reward`].
    /// Returns `false` without mutating state on invalid index or underflow; prefer
    /// `try_claim_verifier_reward` when callers need to distinguish errors from partial claims.
    pub fn claim_verifier_reward(&mut self, verifier_index: usize, claimed_amount: u64) -> bool {
        self.try_claim_verifier_reward(verifier_index, claimed_amount)
            .unwrap_or(false)
    }

    pub fn expire(&mut self) -> Result<(), InvalidBundleEscrowV2Transition> {
        match self.status {
            BundleEscrowV2Status::Open
            | BundleEscrowV2Status::Awarded
            | BundleEscrowV2Status::ResultPosted
            | BundleEscrowV2Status::ProvisionalVerified
            | BundleEscrowV2Status::ProvisionalRejected
            | BundleEscrowV2Status::Disputed => {
                self.status = BundleEscrowV2Status::Expired;
                Ok(())
            }
            status => Err(InvalidBundleEscrowV2Transition::new(
                status,
                BundleEscrowV2Status::Expired,
            )),
        }
    }

    pub fn all_quorum_verifier_rewards_claimed(&self) -> bool {
        self.verifier_reward_claimed_bitmap & self.quorum_verifier_bitmap
            == self.quorum_verifier_bitmap
    }

    pub fn final_reward_claims_complete(&self) -> bool {
        let winner_done = self.status != BundleEscrowV2Status::FinalizedVerified
            || self.winner_reward_claimed != 0;
        winner_done && self.all_quorum_verifier_rewards_claimed()
    }
}

impl Default for RawBundleEscrowV2Data {
    fn default() -> Self {
        Self {
            status: BundleEscrowV2Status::Open,
            reward_tier: u64::from(RequestTier::Eco),
            coordinator: Pubkey::default(),
            requester_refund_recipient: Pubkey::default(),
            bundle_version: 0,
            _reserved0: [0; 4],
            bundle_hash: [0; 32],
            total_input_tokens: 0,
            max_output_tokens: 0,
            escrow_lamports: 0,
            winner_node_pubkey: Pubkey::default(),
            winner_vote_account: Pubkey::default(),
            clearing_price_per_output_token: 0,
            selected_verifiers: [Pubkey::default(); MAX_VERIFIERS_PER_AUCTION],
            auction_hash: [0; 32],
            result_hash: [0; 32],
            verification_hash: [0; 32],
            posted_output_tokens: 0,
            accepted_output_tokens: 0,
            winner_payout_lamports: 0,
            settlement_deadline_slot: 0,
            result_deadline_slot: 0,
            verification_deadline_slot: 0,
            claim_deadline_slot: 0,
            winner_reward_claimed: 0,
            verifier_reward_claimed_bitmap: 0,
            quorum_verifier_bitmap: 0,
            verifier_page_count: 0,
            paid_dispute_bond_bps: U16::default(),
            ordinary_payout_pending: 0,
            _reserved1: 0,
            verifier_reward_remaining: [0; MAX_VERIFIERS_PER_AUCTION],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Zeroable, Pod)]
#[cfg_attr(
    feature = "serde",
    derive(Deserialize, Serialize),
    serde(into = "u64", try_from = "u64")
)]
#[repr(transparent)]
pub struct BundleEscrowV2Status(u64);

#[allow(non_upper_case_globals)]
impl BundleEscrowV2Status {
    pub const Open: Self = Self(0);
    pub const Awarded: Self = Self(1);
    pub const ResultPosted: Self = Self(2);
    pub const FinalizedVerified: Self = Self(3);
    pub const FinalizedRejected: Self = Self(4);
    pub const Expired: Self = Self(5);
    pub const ProvisionalVerified: Self = Self(6);
    pub const ProvisionalRejected: Self = Self(7);
    pub const Disputed: Self = Self(8);
    pub const InsufficientEligibleVerifiers: Self = Self(9);

    pub const fn into_u64(self) -> u64 {
        self.0
    }

    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::FinalizedVerified
                | Self::FinalizedRejected
                | Self::Expired
                | Self::InsufficientEligibleVerifiers
        )
    }
}

impl Default for BundleEscrowV2Status {
    fn default() -> Self {
        Self::Open
    }
}

impl From<BundleEscrowV2Status> for u64 {
    fn from(value: BundleEscrowV2Status) -> Self {
        value.0
    }
}

impl TryFrom<u64> for BundleEscrowV2Status {
    type Error = u64;

    fn try_from(value: u64) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Open),
            1 => Ok(Self::Awarded),
            2 => Ok(Self::ResultPosted),
            3 => Ok(Self::FinalizedVerified),
            4 => Ok(Self::FinalizedRejected),
            5 => Ok(Self::Expired),
            6 => Ok(Self::ProvisionalVerified),
            7 => Ok(Self::ProvisionalRejected),
            8 => Ok(Self::Disputed),
            9 => Ok(Self::InsufficientEligibleVerifiers),
            _ => Err(value),
        }
    }
}
