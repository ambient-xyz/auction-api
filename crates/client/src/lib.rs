#[allow(clippy::all, unused_imports)]
pub mod generated;
pub mod sdk;
pub mod tx_sender;

pub use generated::{accounts, errors, instructions, programs, shared, types};
pub use programs::AMBIENT_AUCTION_V2_ID;
pub use tx_sender::{
    CompiledV0Transaction, ComputeBudgetConfig, TransactionFailureDetails, TxSendConfig,
    TxSendError, TxSender,
};

use solana_sdk::pubkey::Pubkey;
pub const ID: Pubkey = Pubkey::new_from_array(ambient_auction_api::ID);
