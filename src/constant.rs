/// Number of bytes in a pubkey
pub const PUBKEY_BYTES: usize = 32;

pub const CONFIG_SEED: &[u8] = b"global_config";
pub const CONFIG_POLICY_V2_SEED: &[u8] = b"policy_v2";
pub const BUNDLE_ESCROW_V2_SEED: &[u8] = b"bundle_escrow_v2";
pub const MINER_FLUX_BALANCE_SEED: &[u8] = b"miner_flux_balance";
pub const REPLAY_ANCHOR_V1_SEED: &[u8] = b"replay_anchor_v1";
pub const REPLAY_CLASS_REMOVAL_V1_SEED: &[u8] = b"replay_class_removal_v1";
pub const BUNDLE_VERIFIER_PAGE_V2_SEED: &[u8] = b"bundle_verifier_page_v2";
pub const BUNDLE_DISPUTE_VERIFIER_PAGE_V2_SEED: &[u8] = b"bundle_dispute_verifier_page_v2";
pub const BUNDLE_VERIFICATION_DISPUTE_V2_SEED: &[u8] = b"bundle_verification_dispute_v2";
/// Base58 auction program ID used by this build.
pub const PROGRAM_ID_B58: &str = env!(
    "AMBIENT_AUCTION_PROGRAM_ID",
    "AMBIENT_AUCTION_PROGRAM_ID must be set when building ambient-auction-api"
);
/// Auction Program ID
pub const ID: [u8; PUBKEY_BYTES] = five8_const::decode_32_const(PROGRAM_ID_B58);
/// Native verifier registry address used by verifier selection instructions.
pub const AUCTION_VERIFIERS_SYSVAR_ID: [u8; PUBKEY_BYTES] =
    five8_const::decode_32_const("SysvarAuctionVerifiers111111111111111111111");

/// Protocol-level verifier capacity for auction layouts and instruction payloads.
pub const MAX_VERIFIERS_PER_AUCTION: usize = 3;
/// Compatibility alias for one release cycle. Prefer `MAX_VERIFIERS_PER_AUCTION`.
pub const VERIFIERS_PER_AUCTION: usize = MAX_VERIFIERS_PER_AUCTION;

pub const AUCTION_VERIFIERS_HISTORY_ID: [u8; PUBKEY_BYTES] =
    five8_const::decode_32_const("FhVPJKzKCFcx4miARcLoLc84jPLGxL6e7FaLv2QCFbzh");
