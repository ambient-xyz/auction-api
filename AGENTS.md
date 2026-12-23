# Repository instructions

This workspace defines the shared wire formats, account layouts, instruction types, and on-chain account validators for the Ambient auction protocol:

- `src/` (`ambient-auction-api`): shared account layouts, instruction payloads, constants, errors, and state helpers compiled into the Solana on-chain program.
- `crates/interface/` (`ambient-auction-interface`): Pinocchio on-chain instruction decoders and account/PDA validators compiled into the Solana on-chain program.
- `crates/client/` and `crates/transaction/`: host-side SDK helpers for building, signing, and sending transactions.

Follow these rules for every change to the on-chain crates (`src/` and `crates/interface/src/`).

## Keep the on-chain crates panic-free and safe

`Cargo.toml` enables `overflow-checks = true` for release builds. Both `Cargo.toml` and `crates/interface/Cargo.toml` set `[lints.rust] unsafe_code = "deny"` and deny panic-prone patterns in `[lints.clippy]`. `crates/interface/src/lib.rs` additionally enforces `#![forbid(unsafe_code)]`.

Make sure that every change to `src/` and `crates/interface/src/` follows these rules:

- Do not add `unsafe` blocks, functions, or trait implementations anywhere in `src/` or `crates/interface/src/`.
- Do not call `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `unreachable!()` in `src/` or `crates/interface/src/` outside `#[cfg(test)]` items.
- Do not use direct slice indexing such as `slice[i]` or `slice[a..b]`. Use `.get()`, `.get_mut()`, `.split_at_checked()`, `.as_chunks()`, or iterators and return an explicit error or `Option`/`Result` on failure.
- Do not use silent `as` casts between numeric types. Use `From`, `Into`, or `TryFrom` and handle conversion failures explicitly.
- Do not use bare `+`, `-`, `*`, `/`, `%`, `<<`, or `>>` on untrusted or accounting values. Use `checked_*` or `saturating_*` arithmetic (including `checked_shl` and `checked_shr`) and return an explicit error or `None` on overflow.
- Do not use wildcard `_` arms when matching a Rust enum. List every variant explicitly so the compiler stops the build when an enum adds a variant.
- Do not add new `#[allow(...)]`, `#![allow(...)]`, `#[expect(...)]`, or `#![expect(...)]` attributes in `src/` or `crates/interface/src/` to bypass lints. `crates/interface/src/` allows none; `src/` pins only its small pre-existing style/IDL list and never allows safety or panic lints.

## Keep wire layouts and validators consistent

- Keep account layouts, discriminators, and historical layout readers backward-compatible with deployed accounts.
- Keep `crates/interface` PDA and account checks aligned with the on-chain auction program.
- When an instruction, argument format, account layout, or address seed changes, follow `CONTRIBUTING.md` to update the IDLs and generated clients in the same pull request.

## Test and run guardrails

Run these steps before you commit or open a pull request:

1. If you fix a bug, panic path, or validation gap, write a failing unit or interface test first and record its failing output.
2. Apply the smallest safe change that fixes the failure without relaxing any lint or guardrail.
3. Run `./scripts/check-hardening.sh --static-only` and `./scripts/test-check-hardening.sh`.
4. Run `./scripts/check-hardening.sh` (or `./scripts/check-hardening.sh --offline` when Cargo dependencies are cached locally) to verify formatting, static guardrails, guardrail self-tests, strict Clippy (`-D warnings`), and all workspace tests under both default features and `--all-features`.
5. Keep `Cargo.lock` unchanged unless dependencies intentionally change.
