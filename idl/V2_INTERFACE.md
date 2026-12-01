# Ambient Auction V2 interface

`ambient_auction_v2.json` is the Shank/Anchor-compatible source IDL. The
corresponding Codama tree is committed at `codama/ambient_auction_v2.json`.
These files cover the 12 original V2 instruction numbers, 12 through 23. The
current auction program dispatches ten of them in a default build. It rejects tag 12
(`OpenBundleEscrowV2`), which remains useful for reading old transactions.
Tag 19 (`InitConfigPolicyV2`) requires a program built with
`dev-config-policy-init`. Other builds load the policy from genesis.
[Program dispatch](https://github.com/AmbientCrypto/auction-program/blob/a0ca0fd0efa8ad53946ea32d5225cf4d4a0dce31/program/src/lib.rs)

## Encoding

Instruction data starts with its one-byte tag. The listed fields follow in
order. Integers use little-endian encoding and public keys occupy 32 bytes.
Write zero to reserved fields except where the API assigns them a meaning.

Three tags also accept a second layout. The IDLs publish these as named types.
To encode the alternate form, write the original tag followed by the bytes of
the named type.

| Tag | Alternate argument type | When to use it |
| --- | --- | --- |
| 14 | `PostBundleResultV3Args` | Small V3 and V4 result evidence. The six per-entry input-token counts follow the ordinary post arguments. |
| 19 | `InitConfigPolicySmallV3Args` | Short Small policy initialization payload, in builds that enable initialization. |
| 20 | `SetConfigPolicySmallV3Args` | Short Small policy update payload. It includes the Small credit enable byte. |

The current API uses the six `reserved` bytes of tag 15 to distinguish an
ordinary payout (all zero) from a Flux payout. Flux uses a leading 1, a
four-byte little-endian remainder in micro-lamports below 1,000,000, and a
trailing zero. A flagged zero remainder still selects Flux. The program
revision linked above pins an earlier API. Use the ordinary encoding with
that revision. For tag 20, bytes 1 and 2 of the full layout's `reserved0`
hold the paid-dispute bond rate as a little-endian `u16` in basis points.
[API payout encoding](../src/instruction/finalize_bundle_verification_v2.rs) ·
[Program API pin](https://github.com/AmbientCrypto/auction-program/blob/a0ca0fd0efa8ad53946ea32d5225cf4d4a0dce31/program/Cargo.toml)

## Accounts that vary by operation

Account indexes start at zero. Supply optional accounts in the order listed.
The generated clients omit absent trailing accounts. A later optional account
cannot stand in for a missing earlier account.

| Instruction | Accounts after the fixed prefix |
| --- | --- |
| `CommitAuctionSettlementV2` | For Small V3, supply the read-only auction verifier history and slot hashes together at indexes 4 and 5. |
| `PostBundleResultV2` | Supply the writable verifier page at index 3 for page entries or Small input-token counts. For authorized replacement evidence, supply the staging page at index 3 and the read-only dispute account at index 4. |
| `DisputeBundleVerificationV2` | For a paid-verdict dispute, supply the read-only auction verifier history at index 6. A missed-verification dispute uses the six fixed accounts. |
| `SelectBundleVerifiersV2` | The escrow, verifier history, and slot hashes are always at indexes 0–2. For initial selection, supply the writable requester refund recipient at index 3 so the program can refund a shortage. For replacement selection, index 3 is the writable dispute account. A paid replacement uses the writable bond refund recipient at index 4 to refund a shortage. A missed-verification replacement ends at index 3. |

`InitBundleVerifierPageV2` writes to both the escrow and the page. The page
address identifies a canonical page or a dispute staging page.

### Finalization, claims, and expiry

- For page-backed `FinalizeBundleVerificationV2`, append each writable
  canonical verifier page in ascending page order. A disputed finalization
  starts with the writable dispute account, the writable bond refund recipient
  stored there, and the writable Solana incinerator
  (`1nc1nerator11111111111111111111111111111111`). Then supply the read-only
  staging page and writable canonical page for each page index in order.
  Ordinary page-backed settlement accepts quorum signatures or the configured
  service override. A signed disputed finalization can exceed the legacy transaction
  size limit. Check the size after adding all accounts and signatures.
- For `ClaimVerifierLstakeV2`, append the writable canonical verifier pages in
  ascending order. The program records claimed rewards in those pages.
- For `ExpireBundleEscrowV2`, ordinary expiry uses the fixed accounts.
  For either dispute timeout, append the writable dispute account and bond
  refund recipient. Paid-verdict expiry also requires the writable winner node.

## PDA seeds

All PDAs use program ID `Auction111111111111111111111111111111111111`.

| PDA | Seeds, in order |
| --- | --- |
| Config policy | UTF-8 `global_config`, UTF-8 `policy_v2` |
| Bundle escrow | UTF-8 `bundle_escrow_v2`, payer public key, 32-byte bundle hash, `bundle_version` as little-endian `u32` |
| Canonical verifier page | UTF-8 `bundle_verifier_page_v2`, bundle escrow public key, `page_index` as little-endian `u16` |
| Dispute staging page | UTF-8 `bundle_dispute_verifier_page_v2`, bundle escrow public key, `page_index` as little-endian `u16` |
| Verification dispute | UTF-8 `bundle_verification_dispute_v2`, bundle escrow public key |

The Codama IDL exposes these as native PDA nodes. The Shank IDL retains the same
information in `metadata.pdas` because Shank 0.4.8 does not emit seed metadata
in its legacy Anchor JSON schema.

## Account layouts

| Account | Byte layout | Size |
| --- | --- | ---: |
| `BundleEscrowV2` | 8-byte header, 496-byte POD payload, 64-byte typed reserved region | 568 |
| `BundleVerifierPageV2` | 8-byte header, 808-byte POD payload, 64 reserved bytes | 880 |
| `BundleVerificationDisputeV2` | 8-byte header, 184-byte POD payload | 192 |
| `ConfigPolicyV2` | direct POD policy layout (no account header) | 1568 |

The first two bytes identify the account kind and layout version. They are
`[8, 2]` for the escrow above, `[9, 2]` for the page, and `[10, 1]` for the
dispute. Six reserved bytes follow. Newer layouts can use the same first
byte. Check both bytes before using these fixed-size decoders. The policy
uses its PDA and size for identification and has no version header.

The policy layout includes the Small credit mint, enabled flag, slash
authority and slash sequence. Its `reserved1` starts with the paid-dispute
bond rate in basis points. The escrow's `reserved1` stores the same rate.
Escrow status 9 means `InsufficientEligibleVerifiers`.

## Regeneration

Install Rust, Node.js 20.18 or newer, and pnpm 11.19.0, then run:

```sh
pnpm install --frozen-lockfile
pnpm idl
```

`pnpm idl:check` regenerates into a temporary directory and fails if either
committed IDL differs byte-for-byte. Run `pnpm idl:renderers` to generate and
test JavaScript and Rust clients against the documented account order.
