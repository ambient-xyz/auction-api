# Ambient Auction Miner IDL (Python)

This package holds Python instruction builders, program-derived address (PDA) helpers, account layout constants, error codes, and the `MinerFluxBalance` decoder generated from the Rust auction IDL (`codama/ambient_auction_v2.json`).

Do not edit `src/ambient_auction_miner_idl/__init__.py` by hand. Run `pnpm idl` from the repository root to regenerate it from Rust, and run `pnpm idl:check` and `pnpm idl:test-python` to test parity with `ambient-auction-api` and `ambient-auction-client`.
