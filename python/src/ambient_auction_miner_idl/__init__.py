"""Miner instructions, constants, and Flux balance reader generated from the auction Codama IDL.

DO NOT EDIT BY HAND. Run `pnpm idl` in `ambient-xyz/auction-api` to regenerate.
"""

import struct
from collections.abc import Sequence
from dataclasses import dataclass

from solders.instruction import AccountMeta, Instruction
from solders.pubkey import Pubkey


PROGRAM_ID = Pubkey.from_string('Auction111111111111111111111111111111111111')
VOTE_PROGRAM_ID = Pubkey.from_string('Vote111111111111111111111111111111111111111')
CLAIM_WINNER_LSTAKE_V2_TAG = 16
CLAIM_VERIFIER_LSTAKE_V2_TAG = 17
WITHDRAW_FLUX_EARNINGS_TAG = 42
ACCOUNT_HEADER_LEN = 8
BUNDLE_ESCROW_DISCRIMINATOR = 8
BUNDLE_ESCROW_SIZES_BY_VERSION: dict[int, tuple[int, ...]] = {1: (504,), 2: (568,), 3: (536,), 4: (656, 672)}
MINER_FLUX_BALANCE_DISCRIMINATOR = 13
MINER_FLUX_BALANCE_SIZE = 24
MINER_FLUX_BALANCE_HEADER = b'\r\x01\x00\x00\x00\x00\x00\x00'
LAMPORTS_PER_AMB = 1000000000
MICRO_LAMPORTS_PER_LAMPORT = 1000000
REWARD_ALREADY_CLAIMED_CODE = 45
INSUFFICIENT_ESCROW_BALANCE_CODE = 53
CLAIM_DEADLINE_PASSED_CODE = 68


def config_policy_address(*, program_id: Pubkey = PROGRAM_ID) -> Pubkey:
    return Pubkey.find_program_address([b'global_config', b'policy_v2'], program_id)[0]


def miner_flux_balance_address(miner: Pubkey, *, program_id: Pubkey = PROGRAM_ID) -> Pubkey:
    return Pubkey.find_program_address([b'miner_flux_balance', bytes(miner)], program_id)[0]


def claim_winner_lstake_v2(
    bundle_escrow: Pubkey,
    winner_vote_account: Pubkey,
    vote_authority: Pubkey,
    *,
    program_id: Pubkey = PROGRAM_ID,
) -> Instruction:
    accounts = [
        AccountMeta(bundle_escrow, False, True),
        AccountMeta(winner_vote_account, False, True),
        AccountMeta(Pubkey.from_string('Vote111111111111111111111111111111111111111'), False, False),
        AccountMeta(vote_authority, True, True),
        AccountMeta(config_policy_address(program_id=program_id), False, False),
    ]
    return Instruction(program_id, b'\x10', accounts)


def claim_verifier_lstake_v2(
    bundle_escrow: Pubkey,
    verifier_vote_account: Pubkey,
    vote_authority: Pubkey,
    verifier_pages: Sequence[Pubkey],
    *,
    program_id: Pubkey = PROGRAM_ID,
) -> Instruction:
    accounts = [
        AccountMeta(bundle_escrow, False, True),
        AccountMeta(verifier_vote_account, False, True),
        AccountMeta(Pubkey.from_string('Vote111111111111111111111111111111111111111'), False, False),
        AccountMeta(vote_authority, True, True),
        AccountMeta(config_policy_address(program_id=program_id), False, False),
    ]
    accounts.extend(AccountMeta(page, False, True) for page in verifier_pages)
    return Instruction(program_id, b'\x11', accounts)


def withdraw_flux_earnings(
    miner: Pubkey,
    *,
    program_id: Pubkey = PROGRAM_ID,
) -> Instruction:
    accounts = [
        AccountMeta(miner, True, True),
        AccountMeta(miner_flux_balance_address(miner=miner, program_id=program_id), False, True),
    ]
    return Instruction(program_id, b'*', accounts)


_BALANCE_LAYOUT = struct.Struct('<8xQII')


@dataclass(frozen=True)
class MinerFluxBalance:
    amb: int
    lamports: int
    micro_lamports: int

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
        return amount


__all__ = [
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
    "REWARD_ALREADY_CLAIMED_CODE",
    "INSUFFICIENT_ESCROW_BALANCE_CODE",
    "CLAIM_DEADLINE_PASSED_CODE",
    "config_policy_address",
    "miner_flux_balance_address",
    "claim_winner_lstake_v2",
    "claim_verifier_lstake_v2",
    "withdraw_flux_earnings",
    "MinerFluxBalance",
]
