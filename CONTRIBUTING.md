# Add or change an instruction

Every instruction that the auction program accepts needs a parser and tests in `ambient-auction-interface`.
The `Interface compatibility` workflow tests the proposed API code against interface `main`.
It also makes sure that Cargo uses this API checkout rather than the pinned dependency.

1. Update the API instruction definition and its encoding tests.
2. Add the matching interface parser and account validation tests.
3. Pin the proposed API commit in the interface pull request.
4. Merge the interface pull request after `Interface tests` passes.
5. Rerun `Interface compatibility` on this API pull request.
6. Merge this API pull request after that check passes.

The interface test match must name each API instruction explicitly.
A new variant without an interface case fails compilation.
For new argument formats under an existing instruction number, add cases for each accepted format.

The `Transaction parser` workflow builds the optional `parser` feature on every API pull request.
Its instruction match names every variant. A new variant without a parser case fails compilation.
When instruction fields or accepted formats change, update the parser and its expected JSON tests in the same pull request.
Keep cases for historical formats that RPC clients still read.

The required `Interface compatibility` job also checks both IDLs and their generated clients.
When an instruction, argument format, account layout, or address seed changes, update its IDL definition in this pull request.
Run `pnpm idl` and commit both JSON files, the generated reference, the generated Rust client, and the generated Python miner package (`python/src/ambient_auction_miner_idl/__init__.py`).
The Rust tests compare the published definitions with the API and cover historical account bytes.
The client tests compare the resulting instruction data, ordered accounts, constants, and permissions.

Use the same Rust, Node, Python, and pnpm versions as the workflow.
Run these commands from the API checkout.

```sh
pnpm install --frozen-lockfile
python -m pip install -r tools/idl/requirements.txt
cargo test --locked --workspace --all-targets --all-features
pnpm idl:check
pnpm idl:renderers
pnpm idl:test-python
```

`pnpm idl:test-python` compares `python/src/ambient_auction_miner_idl` against workspace `crates/client` by default.
To test an external Rust client checkout, set `AUCTION_CLIENT_DIR`.
To test an installed miner package wheel, run `pnpm idl:test-python --package ambient_auction_miner_idl` in its Python environment.
