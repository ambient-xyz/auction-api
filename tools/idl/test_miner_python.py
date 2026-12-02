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
API = HERE.parents[1]
CLIENT_URL = "https://github.com/ambient-xyz/auction-client"
CLIENT_REV = "582cfa5664497ef2cd1e6b79d854344a499f17ba"


def rust_fixtures(work, client, fixtures):
    if client is None:
        client = work / "checkout"
        subprocess.run(["git", "init", "--quiet", str(client)], check=True)
        subprocess.run(["git", "fetch", "--quiet", "--depth=1", CLIENT_URL, CLIENT_REV],
                       cwd=client, check=True)
        subprocess.run(["git", "checkout", "--quiet", "--detach", "FETCH_HEAD"],
                       cwd=client, check=True)
    client = Path(client).resolve(strict=True)
    crate = work / "reference"
    shutil.copytree(HERE / "miner-fixtures", crate)
    (crate / "api").symlink_to(API, target_is_directory=True)
    (crate / "client").symlink_to(client, target_is_directory=True)
    # The API and reference locks can use different versions of the same crate.
    target = Path(os.environ.get("CARGO_TARGET_DIR", API / "target")).resolve() / "miner-fixtures"
    env = {**os.environ, "CARGO_TARGET_DIR": str(target)}
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"], cwd=crate, env=env
    )
    packages = json.loads(metadata)["packages"]
    for name, path in (("ambient-auction-api", API), ("ambient-auction-client", client)):
        sources = [p for p in packages if p["name"] == name]
        if len(sources) != 1 or sources[0]["source"] is not None or (
            Path(sources[0]["manifest_path"]).resolve() != path / "Cargo.toml"
        ):
            raise RuntimeError(f"Cargo did not select {name} at {path}")
    with fixtures.open("wb") as output:
        subprocess.run(["cargo", "run", "--locked", "--quiet"], cwd=crate, env=env,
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
                        help="test this auction-client checkout instead of the pinned release")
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
