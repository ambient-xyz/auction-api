# Contribute to the auction SDK

Open one pull request in [ambient-xyz/auction-api](https://github.com/ambient-xyz/auction-api) for each change.
Include the related code, generated files, and tests together.
While [#61](https://github.com/ambient-xyz/auction-api/pull/61) is open, base your work on its branch, `hema/eng-786-independent-payouts`.
After it merges, target `main`.

| Change | Where to work |
| --- | --- |
| Shared types, instruction definitions, and account layouts | [Root API crate](src) |
| Instruction parsing and account validation | [Interface](crates/interface) |
| Address helpers and instruction builders | [Client](crates/client) |
| Transaction signing, broadcast, and confirmation | [Transaction](crates/transaction) |

## Add or change an instruction

1. Update the API definition and test its encoding.
2. Add the interface parser and test valid and invalid accounts, including optional accounts.
3. Update the client builder and test the instruction bytes, account order, and permissions.

The `Interface compatibility` workflow tests all four crates from the same checkout.

The interface checks signatures, account owners, write permissions, and fixed addresses.
Keep decisions about stored authorities, deadlines, and payments in the auction program.

The interface test match must name each API instruction explicitly.
A new variant without an interface case fails compilation.
For new argument formats under an existing instruction number, add cases for each accepted format.

The `Transaction parser` workflow builds the optional `parser` feature on every API pull request.
Its instruction match names every variant. A new variant without a parser case fails compilation.
When instruction fields or accepted formats change, update the parser and its expected JSON tests in the same pull request.
Keep cases for historical formats that RPC clients still read.

## Update generated clients

The `Interface compatibility` job also checks both interface definition files (IDLs) and their generated clients.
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
