# Calling the auction program

Use the [instruction and account tables](REFERENCE.md) for the fixed accounts, their permissions, and the address seeds.
The [Codama IDL](../codama/ambient_auction_v2.json) and [Shank IDL](ambient_auction_v2.json) describe the same wire format.

Choose the encoding that the program on your chain accepts. Tag 12 is for historical decoding.
Tag 19 requires a development build with `dev-config-policy-init`.
Flux credits and withdrawals require a program that implements tags 41 and 42.
[Program dispatch](https://github.com/AmbientCrypto/auction-program/blob/eabaa5c420e3490098120944840ad7e98dd2c9d8/program/src/lib.rs)

## Building an instruction

Instruction data starts with a one-byte tag. An alternate argument format uses the same tag.
Select the format used by the escrow and program revision. For Flux finalization, serialize the exact payout the verifiers signed, including a zero fractional remainder.
[Argument types](../src/instruction/mod.rs) · [Flux finalization encoding](../src/instruction/finalize_bundle_verification_v2.rs)

Supply optional accounts in their listed order. Omit unused trailing accounts.
For Small V3 settlement, supply both verifier history and slot hashes.
For replacement evidence, supply the staging page before the dispute account.
For a verifier claim, append the writable verifier pages in ascending page-index order.

For ordinary page-backed finalization, append the canonical pages in ascending order. The Rust client marks them writable.
For disputed finalization, first append the writable dispute account, bond refund recipient, and incinerator.
Then append the read-only staging page and writable canonical page for each page index in order.
For disputed expiry, append the writable dispute account and bond refund recipient.
Paid-verdict expiry also takes the writable winner node.

## Reading accounts

Select a versioned layout by account kind, version, and byte length.
Two supported V4 escrow sizes share a header. The same applies to V4 verifier pages.
The configuration policy has no header. Identify it by its program owner, derived address, and size.

Derive the miner balance address with the target program ID and miner public key.
The miner signs to withdraw whole lamports. The program leaves the fractional earnings in that account.
[Balance layout](../src/state/flux_earnings.rs)
