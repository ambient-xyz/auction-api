# Calling the auction program

Use the [instruction and account tables](REFERENCE.md) for the fixed accounts, their permissions, and the address seeds.
The [Codama IDL](../codama/ambient_auction_v2.json) and [Shank IDL](ambient_auction_v2.json) describe the same wire format.

Choose the encoding that the program on your chain accepts. Tag 12 is for historical decoding.
Tag 19 requires a development build with `dev-config-policy-init`.
Miner credits and withdrawals use tags 41 and 42. Independent requester and bond claims require tags 43 and 44.
[Program dispatch](https://github.com/AmbientCrypto/auction-program/blob/a05b8332325240458ae78ea78f896e41df73c64f/program/src/lib.rs)

## Building an instruction

Instruction data starts with a one-byte tag. An alternate argument format uses the same tag.
Codama distinguishes the formats of tags 14, 19, 20, 22, and 31 by the total byte length.
Each alternate builder uses the [argument type name](REFERENCE.md#alternate-argument-formats) without the `Args` suffix.
Supply the dispute address for `DisputeBundleVerificationV2Round` and the page address for `PostFluxBundlePricing`.
Select the format used by the escrow and program revision. For Flux finalization, serialize the exact payout the verifiers signed, including a zero fractional remainder.
[Argument types](../src/instruction/mod.rs) · [Flux finalization encoding](../src/instruction/finalize_bundle_verification_v2.rs)

Supply optional accounts in their listed order. Omit an unused optional account entirely, including a refund wallet before the system program (tag 41) or incinerator (tag 44).
For Small V3 settlement, supply both verifier history and slot hashes.
For replacement evidence, supply the staging page before the dispute account.

| Operation | Accounts to append, in order |
| --- | --- |
| Verifier claim | Writable verifier pages in ascending page-index order. |
| Ordinary page-backed finalization | Writable canonical pages in ascending page-index order. |
| Disputed finalization | Dispute account, bond refund recipient, incinerator (all writable). Then for each page index in ascending order, append the read-only staging page followed by the writable canonical page. [Rust builder](https://github.com/ambient-xyz/auction-client/blob/582cfa5664497ef2cd1e6b79d854344a499f17ba/src/sdk/instructions.rs#L1337-L1346) |
| Disputed expiry | Writable dispute account, then writable bond refund recipient. For a paid verdict, append the writable winner node last. |

Round zero uses the original dispute address. For a positive round, append its four little-endian bytes to the dispute PDA seeds and serialize `DisputeBundleVerificationV2RoundArgs` when opening it. Use the resulting address for evidence, settlement, and bond collection.

## Reading accounts

Select a versioned layout by account kind, version, and byte length.
Two supported V4 escrow sizes share a header. The same applies to V4 verifier pages.
The configuration policy has no header. Identify it by its program owner, derived address, and size.

Both V4 escrow sizes store six bytes at offsets 570 through 575 in `lifecycle.disputeRoundBytes`.
Use the program revision to select the round. The account header and length cannot distinguish these layouts.
Read a little-endian `u32` from the first four bytes before replay support or the last four bytes with replay support.
The generated Rust client exposes `pre_replay_dispute_round()` and `replay_dispute_round()`.
The account decoder prints both interpretations as `pre_replay_dispute_round` and `replay_dispute_round`.

Derive the miner balance address with the target program ID and miner public key.
The miner signs to withdraw whole lamports. The program leaves the fractional earnings in that account.
[Balance layout](../src/state/flux_earnings.rs)

### Replay anchors

A replay anchor records the last eight commitments from one miner for one engine.
Use `find_replay_anchor_v1` with the auction program ID, miner node key and SHA-256 hash of the engine ID.
The address seeds are `replay_anchor_v1`, the node key and the engine hash, in that order.
Check the address, program owner and non-executable flag. Require 480 bytes and the header `0b 01 00 00 00 00 00 00`.
Match the stored node and engine to the requested pair. The [Rust reader](../src/state/replay_anchor_v1.rs) checks the length and header.
The SDK reads this account without adding an instruction to write anchors.

On programs with replay support, escrow byte 570 is the replay flag and bytes 572 through 575 hold the dispute round.
Use `replay_lane_enabled()` only on these programs. On older programs a round of one also sets byte 570 to one.
The [replay policy](../src/state/replay_policy_v1.rs) uses bytes 1448 through 1543 of the configuration account.

### Replay class removals

This layout is proposed for ENG-914. It does not add a program instruction.
Derive the address under the target auction program with `replay_class_removal_v1`, the 32 raw bytes of the class ID and the verifier node public key, in that order.
Check the address, program owner and non-executable flag before reading the data.

The first administrative removal creates the account with a count of one.
Require exactly 16 bytes, the header `0e 01 00 00 00 00 00 00` and a positive little-endian `u64` count.
Generated clients expose the raw fields. Reject a stored zero or malformed data.

Before the first removal, the logical count is zero. A signer may infer this only from a complete, current, finalized read of the derived address on the trusted chain.
The account must be absent or an empty, non-executable System Program account, including one funded in advance.
Withhold signatures on a failed or stale read, a pending removal, a count below the last recorded count, or a missing account after a known removal.
[Validated Rust reader](../src/state/replay_class_removal_v1.rs)
