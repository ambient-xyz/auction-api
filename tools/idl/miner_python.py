"""Generate the miner's instructions, constants, and Flux balance layout from Codama.

The output package uses only the Python standard library and solders. Other
instructions and account layouts stay in the shared IDL. Reject new wire shapes
for these operations until the renderer and the Rust comparison support them.
"""

import argparse
import json
import re
import struct
from pathlib import Path


IDL = Path(__file__).resolve().parents[2] / "codama" / "ambient_auction_v2.json"
PDAS = {"configPolicyV2": "config_policy_address", "minerFluxBalance": "miner_flux_balance_address"}
INSTRUCTIONS = ("claimWinnerLstakeV2", "claimVerifierLstakeV2", "withdrawFluxEarnings")
ERROR_CONSTANTS = (
    ("rewardAlreadyClaimed", "REWARD_ALREADY_CLAIMED_CODE"),
    ("insufficientEscrowBalance", "INSUFFICIENT_ESCROW_BALANCE_CODE"),
    ("claimDeadlinePassed", "CLAIM_DEADLINE_PASSED_CODE"),
)
NUMBERS = {"u8": "B", "u16": "H", "u32": "I", "u64": "Q"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def named(nodes, name):
    for node in nodes:
        if node["name"] == name:
            return node
    raise ValueError(f"Codama IDL is missing {name}")


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def field_format(ty):
    if ty["kind"] == "numberTypeNode" and ty["endian"] == "le":
        return NUMBERS[ty["format"]]
    if ty["kind"] == "fixedSizeTypeNode" and ty["type"]["kind"] == "bytesTypeNode":
        return f"{ty['size']}s"
    if ty["kind"] == "arrayTypeNode" and ty["count"]["kind"] == "fixedCountNode":
        item = field_format(ty["item"])
        require(item == "B", f"Unsupported array item in fixed header: {ty}")
        return f"{ty['count']['value']}s"
    raise ValueError(f"Unsupported fixed account field: {ty}")


def header_size(program, header_type_name="accountHeaderV1"):
    header = named(program["definedTypes"], header_type_name)["type"]["fields"]
    return sum(struct.calcsize("<" + field_format(f["type"])) for f in header)


def instruction_tag(node):
    fields = node["arguments"]
    require(len(fields) == 1 and fields[0]["name"] == "discriminator"
            and fields[0]["type"] == {"kind": "numberTypeNode", "format": "u8", "endian": "le"}
            and fields[0].get("defaultValueStrategy") == "omitted"
            and fields[0]["defaultValue"]["kind"] == "numberValueNode"
            and node["discriminators"] == [
                {"kind": "fieldDiscriminatorNode", "name": "discriminator", "offset": 0}
            ], f"{node['name']} must carry only its one-byte instruction tag")
    return fields[0]["defaultValue"]["number"]


def vote_program_id(program):
    found = set()
    for name in ("claimWinnerLstakeV2", "claimVerifierLstakeV2"):
        node = named(program["instructions"], name)
        account = named(node["accounts"], "voteProgram")
        default = account.get("defaultValue")
        require(default is not None and default.get("kind") == "publicKeyValueNode",
                f"{name}.voteProgram must carry a fixed publicKeyValueNode default")
        found.add(default["publicKey"])
    require(len(found) == 1, f"Conflicting voteProgram defaults: {sorted(found)}")
    return next(iter(found))


def bundle_escrow_layouts(program):
    discriminators = set()
    sizes_by_version: dict[int, list[int]] = {}
    for account in program["accounts"]:
        pda = account.get("pda")
        if not (isinstance(pda, dict) and pda.get("name") == "bundleEscrowV2"):
            continue
        disc = None
        ver = None
        size = None
        for entry in account.get("discriminators", []):
            if entry["kind"] == "sizeDiscriminatorNode":
                require(entry["size"] == account["size"], f"Inconsistent size for {account['name']}")
                size = entry["size"]
            elif entry["kind"] == "constantDiscriminatorNode":
                const = entry["constant"]
                require(field_format(const["type"]) == "B", f"Expected byte discriminator in {account['name']}")
                if entry["offset"] == 0:
                    disc = const["value"]["number"]
                elif entry["offset"] == 1:
                    ver = const["value"]["number"]
        require(disc is not None and ver is not None and size is not None,
                f"Incomplete bundle escrow discriminators on {account['name']}")
        discriminators.add(disc)
        sizes_by_version.setdefault(ver, []).append(size)
    require(len(discriminators) == 1 and sizes_by_version,
            "Codama IDL must define bundle escrow discriminator and versioned sizes")
    normalized = {ver: tuple(sorted(sizes)) for ver, sizes in sorted(sizes_by_version.items())}
    return next(iter(discriminators)), normalized


def pda_function(node):
    args, seeds = [], []
    for seed in node["seeds"]:
        ty = seed["type"]
        if seed["kind"] == "variablePdaSeedNode" and ty["kind"] == "publicKeyTypeNode":
            name = snake(seed["name"])
            args.append(f"{name}: Pubkey")
            seeds.append(f"bytes({name})")
        elif (seed["kind"] == "constantPdaSeedNode" and ty.get("encoding") == "utf8"
              and seed["value"]["kind"] == "stringValueNode"):
            seeds.append(repr(seed["value"]["string"].encode("utf8")))
        else:
            raise ValueError(f"Unsupported seed for {node['name']}: {seed}")
    args.extend(["*", "program_id: Pubkey = PROGRAM_ID"])
    return (f"def {PDAS[node['name']]}({', '.join(args)}) -> Pubkey:\n"
            f"    return Pubkey.find_program_address([{', '.join(seeds)}], program_id)[0]")


def account_value(account, args):
    name = snake(account["name"])
    default = account.get("defaultValue")
    if default is None:
        args.append(f"{name}: Pubkey")
        return name
    if default["kind"] == "publicKeyValueNode":
        return f"Pubkey.from_string({default['publicKey']!r})"
    require(default["kind"] == "pdaValueNode", f"Unsupported default for {name}: {default}")
    bindings = []
    for seed in default.get("seeds", []):
        value = seed["value"]
        require(value["kind"] == "accountValueNode", f"Unsupported PDA value for {name}: {seed}")
        bindings.append(f"{snake(seed['name'])}={snake(value['name'])}")
    bindings.append("program_id=program_id")
    return f"{PDAS[default['pda']['name']]}({', '.join(bindings)})"


def privileges(account):
    signer, writable = account.get("isSigner"), account.get("isWritable")
    require(type(signer) is bool and type(writable) is bool,
            f"Expected fixed account privileges: {account}")
    return f"{signer}, {writable}"


def instruction_function(node):
    name = node["name"]
    args, metas = [], []
    for account in node["accounts"]:
        require(not account["isOptional"], f"Unexpected optional account in {name}")
        key = account_value(account, args)
        metas.append(f"        AccountMeta({key}, {privileges(account)}),")
    tail = node.get("remainingAccounts", [])
    if name == "claimVerifierLstakeV2":
        require(len(tail) == 1 and tail[0]["kind"] == "instructionRemainingAccountsNode"
                and tail[0]["isOptional"] and tail[0]["value"] == {
            "kind": "argumentValueNode", "name": "bundleVerifierPages",
        }, f"Missing verifier page accounts in {name}")
        args.append("verifier_pages: Sequence[Pubkey]")
    else:
        require(not tail, f"Unexpected additional accounts in {name}")
    data = bytes([instruction_tag(node)])
    args.extend(["*", "program_id: Pubkey = PROGRAM_ID"])
    lines = [f"def {snake(name)}(", *(f"    {arg}," for arg in args), ") -> Instruction:",
             "    accounts = [", *metas, "    ]"]
    if tail:
        lines.append(f"    accounts.extend(AccountMeta(page, {privileges(tail[0])}) for page in verifier_pages)")
    lines.append(f"    return Instruction(program_id, {data!r}, accounts)")
    return "\n".join(lines)


def balance_metadata(program):
    account = named(program["accounts"], "minerFluxBalance")
    fields = account["data"]["fields"]
    header_field, *amounts = fields
    require(header_field["name"] == "header" and header_field["type"]["kind"] == "definedTypeLinkNode",
            "Expected the Flux balance to start with its account header")
    expected = bytearray(header_size(program, header_field["type"]["name"]))
    covered = set()
    for discriminator in account["discriminators"]:
        if discriminator["kind"] == "sizeDiscriminatorNode":
            require(discriminator["size"] == account["size"], "Inconsistent Flux balance size")
            continue
        require(discriminator["kind"] == "constantDiscriminatorNode", "Unsupported Flux balance header")
        const = discriminator["constant"]
        require(field_format(const["type"]) == "B", "Expected a byte discriminator in the Flux balance header")
        offset = discriminator["offset"]
        require(0 <= offset < len(expected) and offset not in covered, "Invalid Flux balance header offset")
        expected[offset] = const["value"]["number"]
        covered.add(offset)
    require(len(covered) == len(expected), "IDL must specify every byte of the Flux balance header")
    layout = f"<{len(expected)}x" + "".join(field_format(f["type"]) for f in amounts)
    require(struct.calcsize(layout) == account["size"], "Flux balance fields disagree with its IDL size")
    names = [snake(f["name"]) for f in amounts]
    require(set(names) == {"amb", "lamports", "micro_lamports"}, "Unknown Flux balance amount fields")
    lamports = named(program["constants"], "lamportsPerAmb")["value"]["number"]
    micro = named(program["constants"], "microLamportsPerLamport")["value"]["number"]
    return {
        "layout": layout,
        "header": bytes(expected),
        "size": account["size"],
        "discriminator": expected[0],
        "names": names,
        "lamports": lamports,
        "micro": micro,
    }


def constants_block(program, balance):
    winner_tag = instruction_tag(named(program["instructions"], "claimWinnerLstakeV2"))
    verifier_tag = instruction_tag(named(program["instructions"], "claimVerifierLstakeV2"))
    withdraw_tag = instruction_tag(named(program["instructions"], "withdrawFluxEarnings"))
    hdr_len = header_size(program)
    escrow_disc, escrow_sizes = bundle_escrow_layouts(program)
    errors = program.get("errors", [])
    error_lines = [
        f"{const_name} = {named(errors, err_name)['code']}"
        for err_name, const_name in ERROR_CONSTANTS
    ]
    return "\n".join([
        f"PROGRAM_ID = Pubkey.from_string({program['publicKey']!r})",
        f"VOTE_PROGRAM_ID = Pubkey.from_string({vote_program_id(program)!r})",
        f"CLAIM_WINNER_LSTAKE_V2_TAG = {winner_tag}",
        f"CLAIM_VERIFIER_LSTAKE_V2_TAG = {verifier_tag}",
        f"WITHDRAW_FLUX_EARNINGS_TAG = {withdraw_tag}",
        f"ACCOUNT_HEADER_LEN = {hdr_len}",
        f"BUNDLE_ESCROW_DISCRIMINATOR = {escrow_disc}",
        f"BUNDLE_ESCROW_SIZES_BY_VERSION: dict[int, tuple[int, ...]] = {escrow_sizes!r}",
        f"MINER_FLUX_BALANCE_DISCRIMINATOR = {balance['discriminator']}",
        f"MINER_FLUX_BALANCE_SIZE = {balance['size']}",
        f"MINER_FLUX_BALANCE_HEADER = {balance['header']!r}",
        f"LAMPORTS_PER_AMB = {balance['lamports']}",
        f"MICRO_LAMPORTS_PER_LAMPORT = {balance['micro']}",
        *error_lines,
    ])


def balance_class(balance):
    members = "\n".join(f"    {name}: int" for name in balance["names"])
    return f'''_BALANCE_LAYOUT = struct.Struct({balance["layout"]!r})


@dataclass(frozen=True)
class MinerFluxBalance:
{members}

    def __post_init__(self) -> None:
        if (
            type(self.amb) is not int
            or type(self.lamports) is not int
            or type(self.micro_lamports) is not int
        ):
            raise TypeError("MinerFluxBalance fields must be ints")
        if self.amb < 0 or self.amb.bit_length() > 64:
            raise ValueError("MinerFluxBalance amb must fit in u64")
        if not (0 <= self.lamports < LAMPORTS_PER_AMB) or not (
            0 <= self.micro_lamports < MICRO_LAMPORTS_PER_LAMPORT
        ):
            raise ValueError("MinerFluxBalance amounts are not normalized")

    @classmethod
    def from_bytes(cls, data: bytes) -> "MinerFluxBalance":
        if len(data) != _BALANCE_LAYOUT.size or not data.startswith(MINER_FLUX_BALANCE_HEADER):
            raise ValueError("Invalid MinerFluxBalance header or length")
        return cls(*_BALANCE_LAYOUT.unpack(data))

    def whole_lamports(self) -> int:
        amount = self.amb * LAMPORTS_PER_AMB + self.lamports
        if amount.bit_length() > 64:
            raise OverflowError("MinerFluxBalance exceeds u64 lamports")
        return amount

    def backing_lamports(self) -> int:
        amount = self.whole_lamports() + int(self.micro_lamports != 0)
        if amount.bit_length() > 64:
            raise OverflowError("MinerFluxBalance backing exceeds u64 lamports")
        return amount'''


def render_module(program) -> str:
    balance = balance_metadata(program)
    prelude = '''"""Miner instructions, constants, and Flux balance reader generated from the auction Codama IDL.

DO NOT EDIT BY HAND. Run `pnpm idl` in `ambient-xyz/auction-api` to regenerate.
"""

import struct
from collections.abc import Sequence
from dataclasses import dataclass

from solders.instruction import AccountMeta, Instruction
from solders.pubkey import Pubkey'''
    all_exports = [
        "PROGRAM_ID",
        "VOTE_PROGRAM_ID",
        "CLAIM_WINNER_LSTAKE_V2_TAG",
        "CLAIM_VERIFIER_LSTAKE_V2_TAG",
        "WITHDRAW_FLUX_EARNINGS_TAG",
        "ACCOUNT_HEADER_LEN",
        "BUNDLE_ESCROW_DISCRIMINATOR",
        "BUNDLE_ESCROW_SIZES_BY_VERSION",
        "MINER_FLUX_BALANCE_DISCRIMINATOR",
        "MINER_FLUX_BALANCE_SIZE",
        "MINER_FLUX_BALANCE_HEADER",
        "LAMPORTS_PER_AMB",
        "MICRO_LAMPORTS_PER_LAMPORT",
        *(const_name for _, const_name in ERROR_CONSTANTS),
        *PDAS.values(),
        *(snake(name) for name in INSTRUCTIONS),
        "MinerFluxBalance",
    ]
    all_block = "__all__ = [\n" + "".join(f'    "{name}",\n' for name in all_exports) + "]"
    sections = [prelude, constants_block(program, balance)]
    sections.extend(pda_function(named(program["pdas"], name)) for name in PDAS)
    sections.extend(instruction_function(named(program["instructions"], name)) for name in INSTRUCTIONS)
    sections.append(balance_class(balance))
    sections.append(all_block)
    return "\n\n\n".join(sections) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out-dir", type=Path, required=True, help="write the package's __init__.py here")
    parser.add_argument("--idl", type=Path, default=IDL, help="input Codama JSON")
    args = parser.parse_args()
    program = json.loads(args.idl.read_bytes())["program"]
    args.out_dir.mkdir(parents=True, exist_ok=True)
    (args.out_dir / "__init__.py").write_text(render_module(program), encoding="utf8")


if __name__ == "__main__":
    main()
