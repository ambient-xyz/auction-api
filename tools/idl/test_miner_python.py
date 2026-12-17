"""Compare the committed Python miner IDL package with the Rust client and account decoder."""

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
PYTHON_PACKAGE_NAME = "ambient_auction_miner_idl"
PYTHON_PACKAGE_SRC = API / "python" / "src"
PYTHON_PACKAGE_INIT = PYTHON_PACKAGE_SRC / PYTHON_PACKAGE_NAME / "__init__.py"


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
            'solana-sdk = "2.3.1"\n'
            'solana-vote-interface = "2.2.6"\n\n'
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


def check_constants(client, constants):
    assert str(client.PROGRAM_ID) == constants["program_id"]
    assert str(client.VOTE_PROGRAM_ID) == constants["vote_program_id"]
    assert client.CLAIM_WINNER_LSTAKE_V2_TAG == constants["claim_winner_lstake_v2_tag"]
    assert client.CLAIM_VERIFIER_LSTAKE_V2_TAG == constants["claim_verifier_lstake_v2_tag"]
    assert client.WITHDRAW_FLUX_EARNINGS_TAG == constants["withdraw_flux_earnings_tag"]
    assert client.ACCOUNT_HEADER_LEN == constants["account_header_len"]
    assert client.BUNDLE_ESCROW_DISCRIMINATOR == constants["bundle_escrow_discriminator"]
    expected_sizes = {
        int(version): tuple(sizes)
        for version, sizes in constants["bundle_escrow_sizes_by_version"].items()
    }
    assert client.BUNDLE_ESCROW_SIZES_BY_VERSION == expected_sizes
    assert client.MINER_FLUX_BALANCE_DISCRIMINATOR == constants["miner_flux_balance_discriminator"]
    assert client.MINER_FLUX_BALANCE_SIZE == constants["miner_flux_balance_size"]
    assert client.MINER_FLUX_BALANCE_HEADER == bytes(constants["miner_flux_balance_header"])
    assert client.LAMPORTS_PER_AMB == constants["lamports_per_amb"]
    assert client.MICRO_LAMPORTS_PER_LAMPORT == constants["micro_lamports_per_lamport"]
    assert client.REWARD_ALREADY_CLAIMED_CODE == constants["reward_already_claimed_code"]
    assert client.INSUFFICIENT_ESCROW_BALANCE_CODE == constants["insufficient_escrow_balance_code"]
    assert client.CLAIM_DEADLINE_PASSED_CODE == constants["claim_deadline_passed_code"]


def check_client(client, fixtures):
    check_constants(client, fixtures["constants"])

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
        try:
            backing = balance.backing_lamports()
        except OverflowError:
            assert expected["backing"] is None, case["name"]
        else:
            assert backing == expected["backing"], case["name"]

    for bad_args in (
        (-1, 0, 0),
        (1 << 64, 0, 0),
        (0, -1, 0),
        (0, client.LAMPORTS_PER_AMB, 0),
        (0, 0, -1),
        (0, 0, client.MICRO_LAMPORTS_PER_LAMPORT),
    ):
        try:
            client.MinerFluxBalance(*bad_args)
        except ValueError:
            pass
        else:
            raise AssertionError(f"Expected ValueError for MinerFluxBalance{bad_args}")
    try:
        client.MinerFluxBalance(True, 0, 0)
    except TypeError:
        pass
    else:
        raise AssertionError("Expected TypeError for bool MinerFluxBalance field")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", help="import an installed miner package instead of python/src")
    parser.add_argument("--client-dir", default=os.getenv("AUCTION_CLIENT_DIR"),
                        help="test this auction-client checkout instead of workspace crates/client")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="auction-miner-idl-") as directory:
        work = Path(directory)
        package = args.package
        if package is None:
            if not PYTHON_PACKAGE_INIT.is_file():
                raise RuntimeError(f"Missing generated Python package: {PYTHON_PACKAGE_INIT}; run pnpm idl")
            rendered_dir = work / "rendered"
            subprocess.run(
                [sys.executable, str(HERE / "miner_python.py"), "--out-dir", str(rendered_dir)],
                check=True,
            )
            if PYTHON_PACKAGE_INIT.read_bytes() != (rendered_dir / "__init__.py").read_bytes():
                raise RuntimeError(f"{PYTHON_PACKAGE_INIT} is stale; run pnpm idl")
            sys.path.insert(0, str(PYTHON_PACKAGE_SRC))
            package = PYTHON_PACKAGE_NAME
        client = importlib.import_module(package)
        fixtures = work / "fixtures.json"
        rust_fixtures(work, args.client_dir, fixtures)
        check_client(client, json.loads(fixtures.read_bytes()))
    print("Python miner instructions, addresses, constants and balance decoding match Rust.")


if __name__ == "__main__":
    main()
