# Ambient Auction SDK

Open all auction SDK pull requests in [ambient-xyz/auction-api](https://github.com/ambient-xyz/auction-api).
Include related API, interface, client, and test changes in one pull request.
The [contribution guide](CONTRIBUTING.md) shows where each change belongs and how to test it.

The auction program, clients, and services share the data formats in the root crate.
Changes to instruction numbers, payloads, account order, or account layouts change the protocol.

## Set the auction program ID

Set `AMBIENT_AUCTION_PROGRAM_ID` before building or testing the Rust workspace.
The API decodes the base58 public key at compile time. A missing or invalid key stops the build.
Use the same value in each downstream build that depends on the API.
The repository tests and generated clients use the following program ID.

```shell
export AMBIENT_AUCTION_PROGRAM_ID=Auction111111111111111111111111111111111111
```

## Sending Solana transactions

Use `ambient-auction-transaction` directly or through `ambient_auction_client::transaction`.
The client enables the `transaction` feature by default. Consumers that only build
instructions can set `default-features = false` to omit both transaction senders.
The crate accepts Solana SDK 2.x instructions and signers for any program.
It uses Solana's v1 compiler and `wincode` to encode the transaction.
The validator and RPC provider must support v1 and transaction history.

1. Get a recent blockhash and its last valid block height from the same RPC response.
2. Call `prepare` with the payer, instructions, blockhash, and `Budget`.
   Set nonzero limits for compute units and loaded account bytes.
   Set the total priority fee in lamports. Use zero for no priority fee.
   The v1 message carries these settings directly and includes every address.
   Preparation rejects compute budget instructions and packets over 4,096 bytes, including signatures.
3. To inspect the expected result, call `simulate` on the unsigned message.
   Call `PreparedTransaction::sign` on that same message after the result passes your checks.
4. For a payment, store the signed bytes, signature, and last valid height before broadcast.
   Call `send_and_confirm`, or call `broadcast` and `confirm` separately.
   After an interruption, use `SignedTransaction::from_wire` to verify and recover the exact bytes.
   Check the original signature before replacing a payment. A timeout leaves the outcome unknown.

`SignedTransaction::from_wire` accepts legacy, v0, and v1 receipts.
The existing `TxSender` builds v0 transactions with optional address lookup tables.
It shares the confirmation loop with the v1 sender.
Both senders use the requested commitment to report a transaction result.
They use `getEpochInfo` at finalized commitment to check when a blockhash expires.
After the last valid height, the sender checks transaction history for the original signature.
If a response is older than the latest observed slot, the sender keeps polling.

## Versioned bundle pricing

`AccountLayoutVersion::V4` combines lifecycle, Small credit, and pricing metadata.
Lifecycle metadata records page allocation, deadlines, and credit amounts.
Use `pre_replay_dispute_round()` for the original program and `replay_dispute_round()`
for programs with replay enabled. The two layouts share the same V4 header.
The account decoder shows both readings because round 1 can also be a replay flag.
New V4 escrows use 672 bytes, and new V4 verifier pages use 1,232 bytes.
The readers also accept the original 656-byte escrows and 1,200-byte verifier pages.
Both readers reject headers 5 and 6 and retired lengths of 616 and 904 bytes.
Existing V1, V2, and SmallV3 layouts and instruction encodings stay unchanged.
The policy default selects V4. `OpenBundleEscrowV4` keeps instruction number 26.
`OpenPricedBundleEscrowV4` keeps instruction number 30.
Ordinary pricing keeps its existing instruction numbers, payloads, and account order.

A pricing commitment is a hash of the agreed job prices.
For an ordinary bundle, hash the bytes from `BundlePricingCommitmentV4Message::as_bytes()`.
The message contains the zero-padded `ambient.bundle.pricing.v6` domain, bundle
hash, entry count, and ordered pricing entries. Unused entries and reserved bytes
are zero-filled.
For a bundle with Flux jobs, hash the bytes from `BundleFluxPricingCommitmentMessage::as_bytes()`.
These bytes identify the Flux jobs and include their payouts to a millionth of a lamport.

For V4 pages, evidence hashes cover the V1 prefix and all six input-token values.
They exclude rent and pricing metadata. The pricing commitment authenticates pricing separately.
The `lifecycle()` and `pricing()` accessors read separate metadata slices.
Dispute accounts expose `evidence()` and `evidence_mut()`.
The API removes former V5 and V6 source names without compatibility aliases.
Ordinary pricing keeps its `ambient.bundle.pricing.v6` domain to preserve commitment hashes.
Other signature domains stay unchanged. New evidence hashes include account header 4.

`ConfigPolicyV2` exposes `small_credit_mint`, `small_credit_enabled`,
`small_credit_slash_authority`, and `small_credit_slash_sequence` in Rust and JSON.
Their byte offsets remain 1320, 1352, 1384, and 1416.
The `_reserved_small_credit_enabled` and `_reserved_small_credit_slash_sequence`
fields preserve padding in the former 32-byte slots.
Older programs reserve three words at offset 1448.
Programs with replay support store the 96 bytes of `ReplayPolicyV1` there.
Use `replay_policy()` only for those programs. See [replay account layouts](idl/V2_INTERFACE.md#replay-anchors).
The layout byte remains at 1544, and the account remains 1,568 bytes.
Existing policy bytes and helper signatures stay unchanged.
New default policies change only the layout byte from 5 to 4.
Consumers must adopt these V4 source names before deployment.

## Sending miner reward claims

Use `TxSender::compile_v0_transaction` with a single winner or verifier claim.
Set the auction program ID on the sender and let it add the compute budget.
Pass the signed transaction, blockhash and last valid block height to
`TxSender::send_and_confirm_compiled_claim`.

When a node returns only text, the sender reads the error from the last
program failure line. That line must name the configured auction program.
`TxSendError::is_terminal_claim_error()` tells the caller to stop retrying.
It covers both an earlier claim and a passed deadline, so it cannot prove payment.

## Building

The optional `parser` feature exposes `parser::parse_instruction` for RPC clients.
It accepts instruction bytes and 32-byte account addresses in instruction order.
It returns the instruction name and JSON fields. It preserves the JSON format
from Agave's auction transaction parser, including historical instruction formats.
Earlier programs ignored six bytes in each finalization instruction.
If the transaction comes from a program version that supports exact Flux payouts, use `parser::parse_instruction_with_flux`.
It reads the payout fraction from those bytes, including a marked zero fraction.
If the program version is unknown, use `parser::parse_instruction`.
It does not validate whether the program accepts or authorizes the instruction.
The feature adds no Solana SDK or command-line dependencies and stays disabled by default.

This crate is largely intended to be a library. However, there is a debugging utiltity
called `decode-account` that allows for decoding raw or base64/base58/hex encoded
accounts and displaying their most relevant information as text.

The binary is `cfg`-ed out by default and requires the `decoder` feature to be enabled
in order to build.
The `decoder` feature includes the shared parser and the command-line dependencies.

To build the binary:

```shell
cargo build --release --bin decode-account --features decoder
```

Configuration accounts are unconditional. Remove the `global-config` Cargo feature from downstream manifests and build commands.
`RequestJobAccountKeys` and `RequestJobAccounts` always include `config` after `system_program`.
That build-interface change did not renumber existing instructions, alter existing account layouts, or change the `global_config` address seed.
The current auction program still rejects legacy instruction numbers `0..=11`, including `InitConfig`, before account parsing.
This Rust build-interface change requires no on-chain account migration.

## V2 interface definitions

The Shank and Codama files describe the versioned auction instructions and account layouts.
The caller guide covers optional accounts, verifier page order, and differences between program versions.
[Interface guide](idl/V2_INTERFACE.md) · [Generated reference](idl/REFERENCE.md) · [Shank IDL](idl/ambient_auction_v2.json) · [Codama IDL](codama/ambient_auction_v2.json)

Use `pnpm install --frozen-lockfile` and `pnpm idl` to regenerate the files.
Run `pnpm idl:check` to compare them with the committed versions.
