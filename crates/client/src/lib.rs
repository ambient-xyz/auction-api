#[allow(clippy::all, unused_imports)]
pub mod generated;
pub mod sdk;
#[cfg(feature = "transaction")]
pub mod tx_sender;

#[cfg(feature = "transaction")]
pub use ambient_auction_transaction as transaction;
pub use generated::{accounts, errors, instructions, programs, shared, types};
pub use programs::AMBIENT_AUCTION_V2_ID;
#[cfg(feature = "transaction")]
pub use tx_sender::{
    CompiledV0Transaction, ComputeBudgetConfig, TransactionFailureDetails, TxSendConfig,
    TxSendError, TxSender,
};

use solana_sdk::pubkey::Pubkey;
pub const ID: Pubkey = Pubkey::new_from_array(ambient_auction_api::ID);

// A null entry denotes a missing account. A missing entry makes the entire reply invalid.
#[cfg(feature = "fetch")]
fn check_account_count(expected: usize, actual: usize) -> std::io::Result<()> {
    if actual != expected {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("getMultipleAccounts returned {actual} accounts for {expected} addresses"),
        ));
    }
    Ok(())
}
