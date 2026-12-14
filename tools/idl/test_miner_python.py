"""Compare the generated miner package with the Rust client and account decoder."""

import argparse
import importlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from solders.pubkey import Pubkey


if not __debug__:
    raise RuntimeError("Run the Rust comparison with Python assertions enabled")

HERE = Path(__file__).resolve().parent
API = HERE.parents[1].resolve(strict=True)
WORKSPACE_CLIENT = (API / "crates" / "client").resolve(strict=True)


def cargo_extra_flags():
    flags = ["--locked"]
    if os.getenv("CARGO_OFFLINE") == "1":
        flags.append("--offline")
    return flags


def rust_fixtures(work, client, fixtures):
    client_path = WORKSPACE_CLIENT if client is None else Path(client).resolve(strict=True)
    if client_path == WORKSPACE_CLIENT:
        crate = HERE / "miner-fixtures"
        cargo_flags = cargo_extra_flags()
        target_dir = os.environ.get("CARGO_TARGET_DIR", str(API / "target"))
    else:
        crate = work / "reference"
        shutil.copytree(HERE / "miner-fixtures", crate)
        api_literal = json.dumps(str(API))
        client_literal = json.dumps(str(client_path))
        manifest = (
            "[package]\n"
            'name = "auction-miner-idl-fixtures"\n'
            'version = "0.0.0"\n'
            'edition = "2024"\n'
            "publish = false\n\n"
            "[dependencies]\n"
            f"ambient-auction-api = {{ path = {api_literal} }}\n"
            f"ambient-auction-client = {{ path = {client_literal} }}\n"
            'bytemuck = "1"\n'
            'serde_json = "1"\n'
            'solana-sdk = "2.3.1"\n\n'
            '[patch."https://github.com/ambient-xyz/auction-api"]\n'
            f"ambient-auction-api = {{ path = {api_literal} }}\n\n"
            "[workspace]\n"
        )
        (crate / "Cargo.toml").write_text(manifest, encoding="utf-8")
        cargo_flags = ["--offline"] if os.getenv("CARGO_OFFLINE") == "1" else []
        target_dir = str(work / "target")

    env = {**os.environ, "CARGO_TARGET_DIR": target_dir}
    metadata = subprocess.check_output(
        ["cargo", "metadata", *cargo_flags, "--format-version", "1"], cwd=crate, env=env
    )
    packages = json.loads(metadata)["packages"]
    for name, path in (("ambient-auction-api", API), ("ambient-auction-client", client_path)):
        sources = [p for p in packages if p["name"] == name]
        if len(sources) != 1 or sources[0]["source"] is not None or (
            Path(sources[0]["manifest_path"]).resolve() != path / "Cargo.toml"
        ):
            raise RuntimeError(f"Cargo did not select {name} at {path}")
    with fixtures.open("wb") as output:
        subprocess.run(["cargo", "run", *cargo_flags, "--quiet"], cwd=crate, env=env,
                       stdout=output, check=True)


def same_instruction(actual, expected):
    assert str(actual.program_id) == expected["program"]
    assert list(actual.data) == expected["data"]
    assert [[str(a.pubkey), a.is_signer, a.is_writable] for a in actual.accounts] == expected["accounts"]


def check_client(client, fixtures):
    for index, case in enumerate(fixtures["programs"]):
        program, escrow, vote, signer, miner = (
            Pubkey.from_string(case[key]) for key in ("program", "escrow", "vote", "signer", "miner")
        )
        # Exercise the IDL's default program as well as an explicit different program.
        if index == 0:
            assert program == client.PROGRAM_ID
        args = {} if index == 0 else {"program_id": program}
        assert str(client.config_policy_address(**args)) == case["policy"]
        assert str(client.miner_flux_balance_address(miner, **args)) == case["balance"]
        same_instruction(client.claim_winner_lstake_v2(escrow, vote, signer, **args), case["winner"])
        pages = [Pubkey.from_string(page) for page in case["pages"]]
        for count, reference in enumerate(case["verifiers"]):
            same_instruction(client.claim_verifier_lstake_v2(escrow, vote, signer, pages[:count], **args), reference)
        same_instruction(client.withdraw_flux_earnings(miner, **args), case["withdrawal"])

    for case in fixtures["balances"]:
        try:
            balance = client.MinerFluxBalance.from_bytes(bytes(case["bytes"]))
        except ValueError:
            assert case["decoded"] is None, case["name"]
            continue
        expected = case["decoded"]
        assert expected is not None, case["name"]
        assert [balance.amb, balance.lamports, balance.micro_lamports] == expected["parts"], case["name"]
        try:
            whole = balance.whole_lamports()
        except OverflowError:
            assert expected["whole"] is None, case["name"]
        else:
            assert whole == expected["whole"], case["name"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", help="import an installed miner package instead of generating one")
    parser.add_argument("--client-dir", default=os.getenv("AUCTION_CLIENT_DIR"),
                        help="test this auction-client checkout instead of workspace crates/client")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="auction-miner-idl-") as directory:
        work = Path(directory)
        package = args.package
        if package is None:
            package = "generated_miner"
            subprocess.run([sys.executable, str(HERE / "miner_python.py"),
                            "--out-dir", str(work / package)], check=True)
            sys.path.insert(0, directory)
        client = importlib.import_module(package)
        fixtures = work / "fixtures.json"
        rust_fixtures(work, args.client_dir, fixtures)
        check_client(client, json.loads(fixtures.read_bytes()))
    print("Python miner instructions, addresses and balance decoding match Rust.")


if __name__ == "__main__":
    main()
