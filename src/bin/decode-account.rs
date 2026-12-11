#![cfg(feature = "decoder")]
use std::io::{self, Read as _};

use ambient_auction_api::{BundleEscrowV2, MinerFluxBalance};
use base64::Engine as _;
use clap::{Parser, Subcommand, ValueEnum};

fn display_bundle_escrow_v2(buffer: Vec<u8>) -> Result<(), String> {
    eprintln!(
        "Expected len: {} (V1), {} (V2), or {} (V4)",
        BundleEscrowV2::LEN_V1,
        BundleEscrowV2::LEN_V2,
        BundleEscrowV2::LEN_V4
    );
    let data = BundleEscrowV2::from_bytes(&buffer).ok_or_else(|| {
        "To decode BundleEscrowV2 from account bytes. Is it the right versioned account type?"
            .to_string()
    })?;
    let formatted = serde_json::to_string_pretty(&serde_json::json!({
        "layout_version": data.header().version,
        "state": data.as_raw(),
        "policy": data.reserved_v2(),
        "pages": data.lifecycle(),
        "pricing": data.pricing(),
        "flux_award": data.flux_award(),
        "ordinary_payout_pending": data.ordinary_payout_pending(),
        "dispute_round": data.lifecycle().map(|lifecycle| lifecycle.dispute_round()),
    }))
    .map_err(|e| format!("Failed to serialize BundleEscrowV2 JSON: {e}"))?;
    println!("{formatted}");
    Ok(())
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
        Commands::BundleEscrowV2 => display_bundle_escrow_v2(buffer),
        Commands::MinerFluxBalance => {
            let balance =
                MinerFluxBalance::from_bytes(&buffer).ok_or("Invalid miner Flux balance")?;
            println!(
                "{}",
                serde_json::json!({
                    "amb": balance.amb,
                    "lamports": balance.lamports,
                    "micro_lamports": balance.micro_lamports,
                })
            );
            Ok(())
        }
    }
}
