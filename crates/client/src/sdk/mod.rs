mod errors;
mod instructions;
mod keys;
mod plans;

#[cfg(test)]
mod tests;

pub use errors::*;
pub use instructions::*;
pub use keys::*;
pub use plans::*;

impl crate::types::BundleEscrowLifecycleV4Data {
    /// Reads the V4 round on programs that predate replay support.
    pub fn pre_replay_dispute_round(&self) -> u32 {
        let [round @ .., _, _] = self.dispute_round_bytes;
        u32::from_le_bytes(round)
    }

    /// Reads the V4 round on replay-enabled programs.
    pub fn replay_dispute_round(&self) -> u32 {
        let [_, _, round @ ..] = self.dispute_round_bytes;
        u32::from_le_bytes(round)
    }
}
