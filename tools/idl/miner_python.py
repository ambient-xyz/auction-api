"""Generate the miner's three instructions and fixed Flux balance layout from Codama.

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
    fields = node["arguments"]
    require(len(fields) == 1 and fields[0]["name"] == "discriminator"
            and fields[0]["type"] == {"kind": "numberTypeNode", "format": "u8", "endian": "le"}
            and fields[0].get("defaultValueStrategy") == "omitted"
            and fields[0]["defaultValue"]["kind"] == "numberValueNode"
            and node["discriminators"] == [
                {"kind": "fieldDiscriminatorNode", "name": "discriminator", "offset": 0}
            ], f"{name} must carry only its one-byte instruction tag")
    data = bytes([fields[0]["defaultValue"]["number"]])
    args.extend(["*", "program_id: Pubkey = PROGRAM_ID"])
    lines = [f"def {snake(name)}(", *(f"    {arg}," for arg in args), ") -> Instruction:",
             "    accounts = [", *metas, "    ]"]
    if tail:
        lines.append(f"    accounts.extend(AccountMeta(page, {privileges(tail[0])}) for page in verifier_pages)")
    lines.append(f"    return Instruction(program_id, {data!r}, accounts)")
    return "\n".join(lines)


def field_format(ty):
    if ty["kind"] == "numberTypeNode" and ty["endian"] == "le":
        return NUMBERS[ty["format"]]
    if ty["kind"] == "fixedSizeTypeNode" and ty["type"]["kind"] == "bytesTypeNode":
        return f"{ty['size']}s"
    raise ValueError(f"Unsupported fixed balance field: {ty}")


def balance_class(program):
    account = named(program["accounts"], "minerFluxBalance")
    fields = account["data"]["fields"]
    header_field, *amounts = fields
    require(header_field["name"] == "header" and header_field["type"]["kind"] == "definedTypeLinkNode",
            "Expected the Flux balance to start with its account header")
    header = named(program["definedTypes"], header_field["type"]["name"])["type"]["fields"]
    expected = bytearray(sum(struct.calcsize("<" + field_format(f["type"])) for f in header))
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
    members = "\n".join(f"    {name}: int" for name in names)
    return f'''_BALANCE_LAYOUT = struct.Struct({layout!r})
_BALANCE_HEADER = {bytes(expected)!r}
_LAMPORTS_PER_AMB = {lamports}
_MICRO_LAMPORTS_PER_LAMPORT = {micro}


@dataclass(frozen=True)
class MinerFluxBalance:
{members}

    @classmethod
    def from_bytes(cls, data: bytes) -> "MinerFluxBalance":
        if len(data) != _BALANCE_LAYOUT.size or not data.startswith(_BALANCE_HEADER):
            raise ValueError("Invalid MinerFluxBalance header or length")
        balance = cls(*_BALANCE_LAYOUT.unpack(data))
        if balance.lamports >= _LAMPORTS_PER_AMB or balance.micro_lamports >= _MICRO_LAMPORTS_PER_LAMPORT:
            raise ValueError("MinerFluxBalance amounts are not normalized")
        return balance

    def whole_lamports(self) -> int:
        amount = self.amb * _LAMPORTS_PER_AMB + self.lamports
        if amount.bit_length() > 64:
            raise OverflowError("MinerFluxBalance exceeds u64 lamports")
        return amount'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out-dir", type=Path, required=True, help="write the package's __init__.py here")
    parser.add_argument("--idl", type=Path, default=IDL, help="input Codama JSON")
    args = parser.parse_args()
    program = json.loads(args.idl.read_bytes())["program"]
    prelude = f'''"""Miner instructions and Flux balance reader generated from the auction Codama IDL."""

import struct
from collections.abc import Sequence
from dataclasses import dataclass

from solders.instruction import AccountMeta, Instruction
from solders.pubkey import Pubkey

PROGRAM_ID = Pubkey.from_string({program["publicKey"]!r})'''
    sections = [prelude]
    sections.extend(pda_function(named(program["pdas"], name)) for name in PDAS)
    sections.extend(instruction_function(named(program["instructions"], name)) for name in INSTRUCTIONS)
    sections.append(balance_class(program))
    args.out_dir.mkdir(parents=True, exist_ok=True)
    (args.out_dir / "__init__.py").write_text("\n\n\n".join(sections) + "\n", encoding="utf8")


if __name__ == "__main__":
    main()
