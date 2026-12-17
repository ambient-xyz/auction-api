#![cfg(feature = "decoder")]
use std::io::{self, Read as _};

use ambient_auction_api::{
    BundleEscrowV2, BundleVerificationDisputeV2, BundleVerifierPageV2, ConfigPolicyV2,
    MinerFluxBalance,
};
use base64::Engine as _;
use clap::{Parser, Subcommand, ValueEnum};

fn print_pretty_json(label: &str, value: &impl serde::Serialize) -> Result<(), String> {
    let formatted = serde_json::to_string_pretty(value)
        .map_err(|e| format!("Failed to serialize {label} JSON: {e}"))?;
    println!("{formatted}");
    Ok(())
}

fn display_bundle_escrow_v2(buffer: &[u8]) -> Result<(), String> {
    eprintln!(
        "Expected len: {} (V1), {} (V2), {} (V3), {} (V4 original), or {} (V4)",
        BundleEscrowV2::LEN_V1,
        BundleEscrowV2::LEN_V2,
        BundleEscrowV2::LEN_V3,
        BundleEscrowV2::LEN_V4_ORIGINAL,
        BundleEscrowV2::LEN_V4
    );
    let data = BundleEscrowV2::from_bytes(buffer).ok_or_else(|| {
        "Unable to decode BundleEscrowV2 from account bytes. Check the account type and layout version."
            .to_string()
    })?;
    print_pretty_json(
        "BundleEscrowV2",
        &serde_json::json!({
            "layout_version": data.header().version,
            "refund_retention_started": data.header().refund_retention_started(),
            "state": data.as_raw(),
            "policy": data.reserved_v2(),
            "small": data.small_v3(),
            "pages": data.lifecycle(),
            "pricing": data.pricing(),
            "flux_award": data.flux_award(),
            "paid_dispute_bond_bps": data.as_raw().paid_dispute_bond_bps(),
            "ordinary_payout_pending": data.ordinary_payout_pending(),
            "pre_replay_dispute_round": data.lifecycle().map(|lifecycle| lifecycle.pre_replay_dispute_round()),
            "replay_dispute_round": data.lifecycle().map(|lifecycle| lifecycle.replay_dispute_round()),
        }),
    )
}

fn display_bundle_verifier_page_v2(buffer: &[u8]) -> Result<(), String> {
    eprintln!(
        "Expected len: {} (V1), {} (V2), {} (V3), {} (V4 original), or {} (V4)",
        BundleVerifierPageV2::LEN_V1,
        BundleVerifierPageV2::LEN_V2,
        BundleVerifierPageV2::LEN_V3,
        BundleVerifierPageV2::LEN_V4_ORIGINAL,
        BundleVerifierPageV2::LEN_V4
    );
    let page = BundleVerifierPageV2::from_bytes(buffer).ok_or_else(|| {
        "Unable to decode BundleVerifierPageV2 from account bytes. Check the account type and layout version."
            .to_string()
    })?;
    print_pretty_json(
        "BundleVerifierPageV2",
        &serde_json::json!({
            "layout_version": page.header().version,
            "state": page.as_raw(),
            "small": page.small_v3(),
            "lifecycle": page.lifecycle(),
            "pricing": page.pricing(),
            "flux_pricing": page.flux_pricing(),
        }),
    )
}

fn display_bundle_verification_dispute_v2(buffer: &[u8]) -> Result<(), String> {
    eprintln!(
        "Expected len: {} (V1) or {} (V4)",
        BundleVerificationDisputeV2::LEN,
        BundleVerificationDisputeV2::LEN_V4
    );
    let dispute = BundleVerificationDisputeV2::from_bytes(buffer).ok_or_else(|| {
        "Unable to decode BundleVerificationDisputeV2 from account bytes. Check the account type and layout version."
            .to_string()
    })?;
    print_pretty_json(
        "BundleVerificationDisputeV2",
        &serde_json::json!({
            "layout_version": dispute.header().version,
            "state": dispute.as_raw(),
            "evidence": dispute.evidence(),
            "bond_disposition": dispute.evidence().map(|evidence| evidence.bond_disposition()),
            "dispute_round": dispute.evidence().map(|evidence| evidence.dispute_round()),
        }),
    )
}

fn display_config_policy_v2(buffer: &[u8]) -> Result<(), String> {
    eprintln!("Expected len: {}", ConfigPolicyV2::LEN);
    if buffer.len() != ConfigPolicyV2::LEN {
        return Err(format!(
            "Invalid ConfigPolicyV2 length: expected {}, got {}",
            ConfigPolicyV2::LEN,
            buffer.len()
        ));
    }
    let policy = bytemuck::try_pod_read_unaligned::<ConfigPolicyV2>(buffer)
        .map_err(|e| format!("Unable to decode ConfigPolicyV2 from account bytes: {e}"))?;
    print_pretty_json(
        "ConfigPolicyV2",
        &serde_json::json!({
            "policy": policy,
            "paid_dispute_bond_bps": policy.paid_dispute_bond_bps(),
        }),
    )
}

fn display_miner_flux_balance(buffer: &[u8]) -> Result<(), String> {
    eprintln!("Expected len: {}", MinerFluxBalance::LEN);
    let balance = MinerFluxBalance::from_bytes(buffer).ok_or("Invalid miner Flux balance")?;
    print_pretty_json(
        "MinerFluxBalance",
        &serde_json::json!({
            "layout_version": balance.header.version,
            "amb": balance.amb,
            "lamports": balance.lamports,
            "micro_lamports": balance.micro_lamports,
        }),
    )
}

#[derive(Parser)]
struct Cli {
    /// Whether to treat input as encoded text before passing it to the struct decoder
    #[arg(short = 'd', long, value_enum, default_value_t = Default::default())]
    decoder: Decoder,
    #[command(subcommand)]
    command: Commands,
}

#[derive(ValueEnum, Clone, Default, Debug)]
enum Decoder {
    #[default]
    Raw,
    Base64,
    Base58,
    Hex,
}

#[derive(Subcommand)]
enum Commands {
    BundleEscrowV2,
    BundleVerifierPageV2,
    BundleVerificationDisputeV2,
    ConfigPolicyV2,
    MinerFluxBalance,
}

fn parse_string(buf: Vec<u8>) -> Result<String, String> {
    String::from_utf8(buf)
        .map_err(|e| format!("Unable to decode into utf-8, are you sure it's text encoded? {e}"))
}

fn main() -> Result<(), String> {
    let cli = Cli::parse();
    let mut buffer = Vec::new();
    io::stdin()
        .read_to_end(&mut buffer)
        .map_err(|e| format!("Failed to read account bytes from stdin: {e}"))?;

    match cli.decoder {
        Decoder::Raw => {}
        Decoder::Base64 => {
            let s = parse_string(buffer)?;
            buffer = base64::engine::general_purpose::STANDARD
                .decode(s.trim())
                .map_err(|e| format!("Unable to decode as base64: {e}"))?;
        }
        Decoder::Base58 => {
            let s = parse_string(buffer)?;
            buffer = bs58::decode(s.trim())
                .into_vec()
                .map_err(|e| format!("Unable to decode as base58: {e}"))?;
        }
        Decoder::Hex => {
            let s = parse_string(buffer)?;
            buffer = hex::decode(s.trim())
                .map_err(|e| format!("Unable to decode as hexadecimal: {e}"))?;
        }
    }
    eprintln!("Data len: {}", buffer.len());

    match cli.command {
        Commands::BundleEscrowV2 => display_bundle_escrow_v2(&buffer),
        Commands::BundleVerifierPageV2 => display_bundle_verifier_page_v2(&buffer),
        Commands::BundleVerificationDisputeV2 => display_bundle_verification_dispute_v2(&buffer),
        Commands::ConfigPolicyV2 => display_config_policy_v2(&buffer),
        Commands::MinerFluxBalance => display_miner_flux_balance(&buffer),
    }
}
