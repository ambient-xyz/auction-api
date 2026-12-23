#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::wildcard_enum_match_arm
)]

mod support;

use ambient_auction_api::{error::AuctionError, *};
use ambient_auction_interface::instructions::*;
use bytemuck::Zeroable;
use pinocchio::{account_info::AccountInfo, program_error::ProgramError};
use support::{Account, with_accounts};

const VOTE: [u8; 32] = five8_const::decode_32_const("Vote111111111111111111111111111111111111111");
const SYSVAR: [u8; 32] =
    five8_const::decode_32_const("Sysvar1111111111111111111111111111111111111");
const HASHES: [u8; 32] =
    five8_const::decode_32_const("SysvarS1otHashes111111111111111111111111111");
const INSTRUCTIONS: [u8; 32] =
    five8_const::decode_32_const("Sysvar1nstructions1111111111111111111111111");
const INCINERATOR: [u8; 32] =
    five8_const::decode_32_const("1nc1nerator11111111111111111111111111111111");

type Meta = ([u8; 32], bool, bool);
type Parse = fn(&[AccountInfo], &[u8]) -> Result<Vec<Meta>, ProgramError>;

struct Case {
    accounts: Vec<Account>,
    data: Vec<u8>,
    parse: Parse,
    minimum: usize,
}

impl Case {
    fn parse(&self) -> Result<Vec<Meta>, ProgramError> {
        with_accounts(&self.accounts, |accounts| {
            (self.parse)(accounts, &self.data)
        })
    }

    fn assert_valid(&self) {
        let expected: Vec<_> = self
            .accounts
            .iter()
            .map(|account| (account.key, account.writable, account.signer))
            .collect();
        assert_eq!(self.parse(), Ok(expected), "account order and privileges");
    }
}

fn policy() -> Account {
    let (key, bump) = ambient_auction_interface::pda::find_program_address(
        &[CONFIG_SEED, CONFIG_POLICY_V2_SEED],
        &ID,
    );
    let state = ConfigPolicyV2 {
        bump: u64::from(bump),
        ..ConfigPolicyV2::default()
    };
    Account {
        key,
        key_error: Some(ProgramError::InvalidSeeds),
        data: bytemuck::bytes_of(&state).to_vec(),
        ..Account::owned(
            ID,
            ProgramError::Custom(AuctionError::IllegalConfigPolicyV2Owner.code()),
        )
    }
}

fn dispute_pda(escrow_key: [u8; 32], round: u32) -> ([u8; 32], u8) {
    let round_bytes = round.to_le_bytes();
    ambient_auction_interface::pda::find_program_address(
        &[
            BUNDLE_VERIFICATION_DISPUTE_V2_SEED,
            &escrow_key,
            ambient_auction_interface::pda::dispute_round_seed(&round_bytes),
        ],
        &ID,
    )
}

fn dispute_for(escrow_key: [u8; 32], round: u32) -> Account {
    let (key, bump) = dispute_pda(escrow_key, round);
    let mut data = vec![0; BundleVerificationDisputeV2::LEN_V4];
    let state = BundleVerificationDisputeV2 {
        bundle_escrow: escrow_key.into(),
        bump,
        ..BundleVerificationDisputeV2::default()
    };
    assert!(state.write_bytes_with_layout(&mut data, AccountLayoutVersion::V4));
    BundleVerificationDisputeV2::from_bytes_mut(&mut data)
        .unwrap()
        .evidence_mut()
        .unwrap()
        .set_dispute_round(round);
    Account {
        key,
        key_error: Some(ProgramError::InvalidSeeds),
        data,
        ..owned()
    }
}

fn owned() -> Account {
    Account::owned(ID, ProgramError::InvalidAccountOwner)
}

fn escrow() -> Account {
    let mut account = owned()
        .writable()
        .non_executable(ProgramError::InvalidArgument);
    account.data = vec![0; BundleEscrowV2::LEN_V4];
    let state = BundleEscrowV2 {
        reward_tier: RequestTier::Standard as u64,
        ..BundleEscrowV2::default()
    };
    assert!(state.write_bytes_with_layout(&mut account.data, AccountLayoutVersion::V4));
    BundleEscrowV2::from_bytes_mut(&mut account.data)
        .unwrap()
        .lifecycle_mut()
        .unwrap()
        .expected_page_count = 1;
    account
}

fn readonly_escrow() -> Account {
    Account {
        writable: false,
        executable_error: None,
        ..escrow()
    }
}

fn page() -> Account {
    let mut account = owned();
    account.data = vec![0; BundleVerifierPageV2::LEN_V4];
    assert!(
        BundleVerifierPageV2::default()
            .write_bytes_with_layout(&mut account.data, AccountLayoutVersion::V4)
    );
    account
}

fn system() -> Account {
    Account::address([0; 32], ProgramError::IncorrectProgramId)
}

fn selection_sysvar(key: [u8; 32]) -> Account {
    Account {
        owner: SYSVAR,
        owner_error: Some(ProgramError::InvalidAccountOwner),
        ..Account::address(key, ProgramError::InvalidArgument)
    }
}

fn vote() -> Account {
    Account::owned(VOTE, ProgramError::InvalidAccountOwner)
}

fn vote_program() -> Account {
    Account::address(VOTE, ProgramError::IncorrectProgramId)
}

fn instructions_sysvar() -> Account {
    Account::address(INSTRUCTIONS, ProgramError::UnsupportedSysvar)
}

fn token_program() -> Account {
    Account {
        executable: true,
        ..Account::default()
    }
}

fn opening() -> Vec<Account> {
    vec![
        Account::default().signed().writable(),
        Account::default().writable(),
        policy(),
        system(),
    ]
}

fn settlement() -> Vec<Account> {
    vec![Account::default().signed(), escrow(), policy(), vote()]
}

// This match intentionally has no wildcard. An API addition must supply its parser
// and a passing case here, or be explicitly identified as disabled by the program.
fn case(instruction: AuctionInstruction) -> Option<Case> {
    macro_rules! case {
        ($instruction:ident, $args:ident, $accounts:expr, $minimum:expr) => {
            Case {
                accounts: $accounts,
                data: bytemuck::bytes_of(&$args::zeroed()).to_vec(),
                minimum: $minimum,
                parse: |accounts, data| {
                    let instruction = $instruction::try_from((accounts, data))?;
                    Ok(instruction
                        .accounts
                        .to_account_metas()
                        .map(|meta| (*meta.pubkey, meta.is_writable, meta.is_signer))
                        .collect())
                },
            }
        };
    }
    use AuctionInstruction::*;
    let mut case = match instruction {
        OpenBundleEscrowV2 => return None,
        OpenBundleEscrowV4 => case!(
            OpenBundleEscrowV4Instruction,
            OpenBundleEscrowV4Args,
            opening(),
            4
        ),
        OpenPricedBundleEscrowV4 => case!(
            OpenPricedBundleEscrowV4Instruction,
            OpenPricedBundleEscrowV4Args,
            opening(),
            4
        ),
        OpenSmallBundleEscrowV4 => case!(
            OpenSmallBundleEscrowV4Instruction,
            OpenSmallBundleEscrowV4Args,
            opening(),
            4
        ),
        CommitAuctionSettlementV2 => case!(
            CommitAuctionSettlementV2Instruction,
            CommitAuctionSettlementV2Args,
            settlement(),
            4
        ),
        CommitAuctionSettlementV3 => case!(
            CommitAuctionSettlementV3Instruction,
            CommitAuctionSettlementV3Args,
            settlement(),
            4
        ),
        CommitSmallAuctionSettlementV4 => case!(
            CommitSmallAuctionSettlementV4Instruction,
            CommitSmallAuctionSettlementV4Args,
            vec![Account::default().signed(), escrow(), policy()],
            3
        ),
        PostBundleResultV2 => case!(
            PostBundleResultV2Instruction,
            PostBundleResultV2Args,
            vec![Account::default().signed(), escrow(), policy()],
            3
        ),
        FinalizeBundleVerificationV2 => case!(
            FinalizeBundleVerificationV2Instruction,
            FinalizeBundleVerificationV2Args,
            vec![
                Account::default().signed(),
                escrow(),
                Account::default(),
                Account::default(),
                instructions_sysvar(),
                policy()
            ],
            6
        ),
        ClaimWinnerLstakeV2 => case!(
            ClaimWinnerLstakeV2Instruction,
            ClaimWinnerLstakeV2Args,
            vec![
                escrow(),
                vote().writable(),
                vote_program(),
                Account::default().signed(),
                policy()
            ],
            5
        ),
        ClaimFluxEarnings => case!(
            ClaimFluxEarningsInstruction,
            ClaimFluxEarningsArgs,
            vec![
                Account::default().signed().writable(),
                escrow(),
                owned()
                    .writable()
                    .non_executable(ProgramError::InvalidArgument),
                system(),
            ],
            4
        ),
        ClaimBundleRefund => case!(
            ClaimBundleRefundInstruction,
            ClaimBundleRefundArgs,
            vec![escrow(), Account::default().writable()],
            2
        ),
        ClaimDisputeBond => case!(
            ClaimDisputeBondInstruction,
            ClaimDisputeBondArgs,
            vec![
                dispute_for([21; 32], 0)
                    .writable()
                    .non_executable(ProgramError::InvalidArgument),
                Account::address(INCINERATOR, ProgramError::InvalidArgument).writable()
            ],
            2
        ),
        WithdrawFluxEarnings => case!(
            WithdrawFluxEarningsInstruction,
            WithdrawFluxEarningsArgs,
            vec![
                Account::default().signed().writable(),
                owned()
                    .writable()
                    .non_executable(ProgramError::InvalidArgument)
            ],
            2
        ),
        ClaimVerifierLstakeV2 => case!(
            ClaimVerifierLstakeV2Instruction,
            ClaimVerifierLstakeV2Args,
            vec![
                escrow(),
                vote().writable(),
                vote_program(),
                Account::default().signed(),
                policy(),
                page()
                    .writable()
                    .non_executable(ProgramError::InvalidArgument)
            ],
            5
        ),
        ExpireBundleEscrowV2 => case!(
            ExpireBundleEscrowV2Instruction,
            ExpireBundleEscrowV2Args,
            vec![escrow(), Account::default(), policy()],
            3
        ),
        InitConfigPolicyV2 => case!(
            InitConfigPolicyV2Instruction,
            InitConfigPolicyV2Args,
            vec![
                Account::default().signed().writable(),
                Account::default().writable(),
                system()
            ],
            3
        ),
        SetConfigPolicyV2 => case!(
            SetConfigPolicyV2Instruction,
            SetConfigPolicyV2Args,
            vec![
                Account::default().signed(),
                policy()
                    .writable()
                    .non_executable(ProgramError::InvalidArgument)
            ],
            2
        ),
        InitBundleVerifierPageV2 => case!(
            InitBundleVerifierPageV2Instruction,
            InitBundleVerifierPageV2Args,
            vec![
                Account::default().signed().writable(),
                escrow(),
                Account::default().writable(),
                system()
            ],
            4
        ),
        DisputeBundleVerificationV2 => case!(
            DisputeBundleVerificationV2Instruction,
            DisputeBundleVerificationV2Args,
            vec![
                Account::default().signed().writable(),
                escrow(),
                Account::default().writable(),
                Account::default(),
                policy(),
                system()
            ],
            6
        ),
        SelectBundleVerifiersV2 => case!(
            SelectBundleVerifiersV2Instruction,
            SelectBundleVerifiersV2Args,
            vec![
                escrow(),
                selection_sysvar(AUCTION_VERIFIERS_HISTORY_ID),
                selection_sysvar(HASHES)
            ],
            3
        ),
        SlashSmallCredits => case!(
            SlashSmallCreditsInstruction,
            SlashSmallCreditsArgs,
            vec![
                Account::default().signed(),
                policy()
                    .writable()
                    .non_executable(ProgramError::InvalidArgument),
                Account::default().writable(),
                Account::default().writable(),
                token_program()
            ],
            5
        ),
        CloseBundleVerifierPageV4 => case!(
            CloseBundleVerifierPageV4Instruction,
            CloseBundleVerifierPageV4Args,
            vec![
                Account::default().writable(),
                escrow(),
                page()
                    .writable()
                    .non_executable(ProgramError::InvalidArgument)
            ],
            3
        ),
        AuthorizeBundleDisputeEvidenceV4 => case!(
            AuthorizeBundleDisputeEvidenceV4Instruction,
            AuthorizeBundleDisputeEvidenceV4Args,
            vec![
                Account::default().signed(),
                readonly_escrow(),
                owned()
                    .writable()
                    .non_executable(ProgramError::InvalidArgument),
                instructions_sysvar()
            ],
            4
        ),
        ClaimSmallCreditsV4 => case!(
            ClaimSmallCreditsV4Instruction,
            ClaimSmallCreditsV4Args,
            vec![
                escrow(),
                policy(),
                Account::default().writable(),
                Account::default().writable(),
                token_program()
            ],
            5
        ),
        PostBundlePricing => case!(
            PostBundlePricingInstruction,
            PostBundlePricingArgs,
            vec![
                Account::default().signed(),
                escrow(),
                page()
                    .writable()
                    .non_executable(ProgramError::InvalidArgument)
            ],
            3
        ),
        SealBundlePricing => case!(
            SealBundlePricingInstruction,
            SealBundlePricingArgs,
            vec![Account::default().signed(), escrow(), page()],
            3
        ),
    };
    for (index, account) in case.accounts.iter_mut().enumerate() {
        if account.key_error.is_none() {
            account.key = [index as u8 + 10; 32];
        }
    }
    if instruction == DisputeBundleVerificationV2 {
        let (key, _) = dispute_pda(case.accounts[1].key, 0);
        case.accounts[2] = Account::address(key, ProgramError::InvalidSeeds).writable();
    } else if instruction == AuthorizeBundleDisputeEvidenceV4 {
        case.accounts[2] = dispute_for(case.accounts[1].key, 0)
            .writable()
            .non_executable(ProgramError::InvalidArgument);
    }
    if instruction == OpenPricedBundleEscrowV4 {
        case.data = bytemuck::bytes_of(&OpenPricedBundleEscrowV4Args {
            requester_refund_recipient: case.accounts[0].key,
            ..OpenPricedBundleEscrowV4Args::zeroed()
        })
        .to_vec();
    }
    Some(case)
}

fn cases() -> impl Iterator<Item = (AuctionInstruction, Case)> {
    (0..=u8::MAX).filter_map(|tag| {
        let instruction = AuctionInstruction::try_from(tag).ok()?;
        Some((instruction, case(instruction)?))
    })
}

#[test]
fn settlement_accepts_independent_claims_and_readonly_wallets() {
    let mut claim = case(AuctionInstruction::ClaimFluxEarnings).unwrap();
    claim.assert_valid();
    claim.accounts.insert(3, Account::default());
    claim.assert_valid();
    claim.accounts[3].writable = true;
    claim.assert_valid();

    let mut bond = case(AuctionInstruction::ClaimDisputeBond).unwrap();
    bond.assert_valid();
    bond.accounts.insert(1, Account::default().writable());
    bond.accounts[2].writable = false;
    assert_accounts(&bond);

    let mut open = case(AuctionInstruction::OpenPricedBundleEscrowV4).unwrap();
    let refund = [74; 32];
    open.data = bytemuck::bytes_of(&OpenPricedBundleEscrowV4Args {
        requester_refund_recipient: refund,
        ..OpenPricedBundleEscrowV4Args::zeroed()
    })
    .to_vec();
    assert_eq!(open.parse(), Err(ProgramError::NotEnoughAccountKeys));
    open.accounts.push(Account {
        key: refund,
        ..Account::default()
    });
    open.assert_valid();
    open.accounts[4].executable = true;
    assert_eq!(
        open.parse(),
        Err(ProgramError::Custom(
            AuctionError::InvalidRefundRecipient.code()
        ))
    );
    open.accounts[4].executable = false;
    open.accounts[4].key = [75; 32];
    assert_eq!(
        open.parse(),
        Err(ProgramError::Custom(
            AuctionError::InvalidRefundRecipient.code()
        ))
    );
}

#[test]
fn a_dispute_can_request_a_round_without_changing_the_old_payload() {
    let mut case = case(AuctionInstruction::DisputeBundleVerificationV2).unwrap();
    let legacy = DisputeBundleVerificationV2Args {
        kind: BundleVerificationDisputeV2Kind::PaidVerdictDispute,
        _reserved: [12; 7],
    };
    with_accounts(&case.accounts, |accounts| {
        let old = DisputeBundleVerificationV2Instruction::try_from((
            accounts,
            bytemuck::bytes_of(&legacy),
        ))
        .unwrap();
        assert_eq!(old.data, legacy);
        assert_eq!(old.round, None);
    });

    let explicit = DisputeBundleVerificationV2RoundArgs {
        dispute: legacy,
        round: 512,
    };
    with_accounts(&case.accounts, |accounts| {
        assert_eq!(
            DisputeBundleVerificationV2Instruction::try_from((
                accounts,
                bytemuck::bytes_of(&explicit),
            ))
            .err(),
            Some(ProgramError::InvalidSeeds)
        );
    });
    case.accounts[2].key = dispute_pda(case.accounts[1].key, 512).0;
    with_accounts(&case.accounts, |accounts| {
        let new = DisputeBundleVerificationV2Instruction::try_from((
            accounts,
            bytemuck::bytes_of(&explicit),
        ))
        .unwrap();
        assert_eq!(new.data, legacy);
        assert_eq!(new.round, Some(512));
    });
}

#[test]
fn claim_flux_earnings_accepts_an_empty_system_account_for_the_first_claim() {
    let mut claim = case(AuctionInstruction::ClaimFluxEarnings).unwrap();
    claim.accounts[2].owner = [0; 32];
    claim.assert_valid();
    claim.accounts[2].executable = true;
    assert_eq!(claim.parse(), Err(ProgramError::InvalidArgument));
    claim.accounts[2].executable = false;
    claim.accounts[2].data.push(1);
    assert_eq!(claim.parse(), Err(ProgramError::InvalidAccountData));
}

#[test]
fn flux_pricing_preserves_the_page_accounts_and_fractional_payout() {
    let mut pricing = PostBundlePricingArgs::zeroed();
    pricing.pricing_entry_count = 1;
    pricing.pricing_entries[0] = BundleJobPricingV4 {
        job_id: [7; 32].into(),
        max_output_tokens: 512,
        price_per_output_token: 22,
    };
    let args = PostFluxBundlePricingArgs {
        pricing,
        flux: FluxPagePricing {
            job_bitmap: 1,
            micro_lamports: [48_000, 0, 0, 0, 0, 0],
            ..FluxPagePricing::zeroed()
        },
    };
    let mut case = case(AuctionInstruction::PostBundlePricing).unwrap();
    case.data = bytemuck::bytes_of(&args).to_vec();
    assert_eq!(case.parse(), Err(ProgramError::InvalidInstructionData));
    with_accounts(&case.accounts, |accounts| {
        let parsed =
            PostFluxBundlePricingInstruction::try_from((accounts, case.data.as_slice())).unwrap();
        assert_eq!(parsed.data, args);
    });
    case.parse = |accounts, data| {
        let parsed = PostFluxBundlePricingInstruction::try_from((accounts, data))?;
        Ok(parsed
            .accounts
            .to_account_metas()
            .map(|meta| (*meta.pubkey, meta.is_writable, meta.is_signer))
            .collect())
    };
    assert_accounts(&case);
    case.data.pop();
    assert_eq!(case.parse(), Err(ProgramError::InvalidInstructionData));
}

fn assert_accounts(case: &Case) {
    case.assert_valid();
    for (index, account) in case.accounts.iter().enumerate() {
        let mut mutations: Vec<(&str, Account, ProgramError)> = Vec::new();
        if account.signer {
            let mut changed = account.clone();
            changed.signer = false;
            mutations.push(("signature", changed, ProgramError::MissingRequiredSignature));
        }
        if account.writable {
            let mut changed = account.clone();
            changed.writable = false;
            mutations.push(("writable", changed, ProgramError::InvalidArgument));
        }
        if let Some(error) = &account.owner_error {
            let mut changed = account.clone();
            changed.owner = [99; 32];
            mutations.push(("owner", changed, *error));
        }
        if let Some(error) = &account.key_error {
            let mut changed = account.clone();
            changed.key = [99; 32];
            mutations.push(("address", changed, *error));
        }
        if account.executable {
            let mut changed = account.clone();
            changed.executable = false;
            mutations.push(("executable", changed, ProgramError::IncorrectProgramId));
        }
        if let Some(error) = &account.executable_error {
            let mut changed = account.clone();
            changed.executable = true;
            mutations.push(("non-executable", changed, *error));
        }
        for (field, changed, error) in mutations {
            let mut accounts = case.accounts.clone();
            accounts[index] = changed;
            assert_eq!(
                with_accounts(&accounts, |accounts| (case.parse)(accounts, &case.data)),
                Err(error),
                "account {index}: {field}"
            );
        }
    }
}

#[test]
fn every_usable_instruction_preserves_account_order_and_rejects_invalid_accounts() {
    for (instruction, case) in cases() {
        eprintln!("{instruction:?}");
        assert_accounts(&case);
        for count in 0..case.minimum {
            assert_eq!(
                with_accounts(&case.accounts[..count], |accounts| (case.parse)(
                    accounts, &case.data
                )),
                Err(ProgramError::Custom(AuctionError::NotEnoughAccounts.code())),
                "{instruction:?}: {count} accounts"
            );
        }
    }
}

#[test]
fn every_usable_instruction_rejects_invalid_payload_lengths() {
    for (instruction, mut case) in cases() {
        case.assert_valid();
        let original = case.data.clone();
        if !original.is_empty() {
            case.data.pop();
            assert_eq!(
                case.parse(),
                Err(ProgramError::InvalidInstructionData),
                "{instruction:?}: short payload"
            );
        }
        case.data = original;
        case.data.push(0);
        assert_eq!(
            case.parse(),
            Err(ProgramError::InvalidInstructionData),
            "{instruction:?}: long payload"
        );
    }
}

#[test]
fn optional_accounts_keep_their_order_and_validation() {
    use AuctionInstruction::*;
    let mut priced = case(OpenPricedBundleEscrowV4).unwrap();
    let refund = priced.accounts[0].key;
    priced.accounts[0].key = [37; 32];
    priced.accounts.push(Account::address(
        refund,
        ProgramError::Custom(AuctionError::InvalidRefundRecipient.code()),
    ));
    assert_accounts(&priced);

    let mut commit = case(CommitAuctionSettlementV2).unwrap();
    commit
        .accounts
        .push(selection_sysvar(AUCTION_VERIFIERS_HISTORY_ID));
    assert_eq!(commit.parse(), Err(ProgramError::NotEnoughAccountKeys));
    commit.accounts.push(selection_sysvar(HASHES));
    assert_accounts(&commit);
    commit.accounts.push(Account::default());
    assert_eq!(commit.parse(), Err(ProgramError::InvalidArgument));

    let mut post = case(PostBundleResultV2).unwrap();
    post.accounts.push(
        page()
            .writable()
            .non_executable(ProgramError::InvalidArgument),
    );
    assert_accounts(&post);
    let post_escrow_key = post.accounts[1].key;
    post.accounts.push(dispute_for(post_escrow_key, 0));
    assert_accounts(&post);

    let mut dispute = case(DisputeBundleVerificationV2).unwrap();
    dispute
        .accounts
        .push(selection_sysvar(AUCTION_VERIFIERS_HISTORY_ID));
    assert_accounts(&dispute);

    let mut selection = case(SelectBundleVerifiersV2).unwrap();
    selection.accounts.push(Account::default());
    assert_accounts(&selection);
    let selection_escrow_key = selection.accounts[0].key;
    BundleEscrowV2::from_bytes_mut(&mut selection.accounts[0].data)
        .unwrap()
        .status = BundleEscrowV2Status::Disputed;
    selection.accounts[3] = dispute_for(selection_escrow_key, 0)
        .writable()
        .non_executable(ProgramError::InvalidArgument);
    assert_accounts(&selection);
    selection.accounts.push(Account::default());
    assert_accounts(&selection);
    selection.accounts.push(Account::default().writable());
    assert_eq!(
        selection.parse(),
        Err(ProgramError::Custom(
            AuctionError::InvalidVerifierSelectionAccounts.code()
        ))
    );

    let mut finalize_extra = case(FinalizeBundleVerificationV2).unwrap();
    finalize_extra.accounts.extend([
        Account {
            key: [71; 32],
            ..Account::default()
        },
        Account {
            key: [72; 32],
            ..Account::default()
        },
    ]);
    finalize_extra.assert_valid();

    let mut expire_extra = case(ExpireBundleEscrowV2).unwrap();
    let expire_escrow_key = expire_extra.accounts[0].key;
    expire_extra.accounts.extend([
        dispute_for(expire_escrow_key, 0)
            .writable()
            .non_executable(ProgramError::InvalidArgument),
        Account {
            key: [72; 32],
            ..Account::default()
        },
    ]);
    assert_accounts(&expire_extra);

    let mut set_policy_mint = case(SetConfigPolicyV2).unwrap();
    set_policy_mint.accounts.push(Account {
        key: [73; 32],
        ..Account::default().non_executable(ProgramError::InvalidArgument)
    });
    assert_accounts(&set_policy_mint);
    for instruction in [ClaimVerifierLstakeV2, SealBundlePricing] {
        let mut case = case(instruction).unwrap();
        let mut extra = page();
        extra.key = [77; 32];
        extra.writable = instruction == ClaimVerifierLstakeV2;
        case.accounts.push(extra);
        assert_accounts(&case);
    }
}

#[test]
fn selection_sysvars_must_be_readonly_and_unsigned() {
    for instruction in [
        AuctionInstruction::SelectBundleVerifiersV2,
        AuctionInstruction::CommitAuctionSettlementV2,
        AuctionInstruction::DisputeBundleVerificationV2,
    ] {
        let mut case = case(instruction).unwrap();
        if instruction == AuctionInstruction::CommitAuctionSettlementV2 {
            case.accounts.extend([
                selection_sysvar(AUCTION_VERIFIERS_HISTORY_ID),
                selection_sysvar(HASHES),
            ]);
        } else if instruction == AuctionInstruction::DisputeBundleVerificationV2 {
            case.accounts
                .push(selection_sysvar(AUCTION_VERIFIERS_HISTORY_ID));
        }
        case.assert_valid();
        for index in 0..case.accounts.len() {
            if case.accounts[index].owner == SYSVAR {
                case.accounts[index].signer = true;
                assert_eq!(case.parse(), Err(ProgramError::InvalidArgument));
                case.accounts[index].signer = false;
                case.accounts[index].writable = true;
                assert_eq!(case.parse(), Err(ProgramError::InvalidArgument));
                case.accounts[index].writable = false;
            }
        }
    }
}

#[test]
fn small_payloads_keep_their_fields_and_reject_other_forms() {
    let mut init = case(AuctionInstruction::InitConfigPolicyV2).unwrap();
    let mut args = InitConfigPolicySmallV3Args::zeroed();
    args.initial_admin_authority = [41; 32].into();
    init.data = bytemuck::bytes_of(&args).to_vec();
    assert_accounts(&init);
    with_accounts(&init.accounts, |accounts| {
        let instruction =
            InitConfigPolicyV2Instruction::try_from((accounts, init.data.as_slice())).unwrap();
        assert_eq!(
            instruction.data.initial_admin_authority,
            args.initial_admin_authority
        );
        assert_eq!(instruction.data.paid_verification_dispute_window_slots, 0);
    });

    let mut set = case(AuctionInstruction::SetConfigPolicyV2).unwrap();
    let mut args = SetConfigPolicySmallV3Args::zeroed();
    args.patch_kind = ConfigPolicyV2PatchKind::SMALL_CREDIT_SETTINGS;
    args.small_credit_enabled = 1;
    args.authority = [42; 32].into();
    set.data = bytemuck::bytes_of(&args).to_vec();
    assert_accounts(&set);
    with_accounts(&set.accounts, |accounts| {
        let instruction =
            SetConfigPolicyV2Instruction::try_from((accounts, set.data.as_slice())).unwrap();
        assert_eq!(instruction.small_credit_enabled, Some(1));
        assert_eq!(instruction.data.authority, args.authority);
    });
    args.patch_kind = ConfigPolicyV2PatchKind::DISPUTE_SETTINGS;
    set.data = bytemuck::bytes_of(&args).to_vec();
    assert_eq!(set.parse(), Err(ProgramError::InvalidInstructionData));
    let mut full_args = SetConfigPolicyV2Args::zeroed();
    for kind in [
        ConfigPolicyV2PatchKind::SMALL_CREDIT_SETTINGS,
        ConfigPolicyV2PatchKind::SMALL_CREDIT_SLASH_AUTHORITY,
    ] {
        full_args.patch_kind = kind;
        set.data = bytemuck::bytes_of(&full_args).to_vec();
        assert_eq!(set.parse(), Err(ProgramError::InvalidInstructionData));
    }

    let mut post = case(AuctionInstruction::PostBundleResultV2).unwrap();
    let mut args = PostBundleResultV3Args::zeroed();
    args.input_tokens[0] = 123;
    post.data = bytemuck::bytes_of(&args).to_vec();
    assert_eq!(post.parse(), Err(ProgramError::InvalidInstructionData));
    {
        let mut state = BundleEscrowV2::from_bytes_mut(&mut post.accounts[1].data).unwrap();
        state.reward_tier = RequestTier::Small as u64;
        state.lifecycle_mut().unwrap().small_credit_mint = [43; 32].into();
    }
    assert_accounts(&post);
    with_accounts(&post.accounts, |accounts| {
        let instruction =
            PostBundleResultV2Instruction::try_from((accounts, post.data.as_slice())).unwrap();
        assert_eq!(instruction.input_tokens, Some(args.input_tokens));
    });
    post.data = bytemuck::bytes_of(&args.post).to_vec();
    assert_eq!(post.parse(), Err(ProgramError::InvalidInstructionData));
}

#[test]
fn supported_account_layouts_remain_usable() {
    use AuctionInstruction::*;
    for instruction in [
        CommitAuctionSettlementV2,
        PostBundleResultV2,
        FinalizeBundleVerificationV2,
        InitBundleVerifierPageV2,
        ExpireBundleEscrowV2,
        ClaimFluxEarnings,
        ClaimBundleRefund,
    ] {
        let mut case = case(instruction).unwrap();
        let index = usize::from(!matches!(
            instruction,
            ExpireBundleEscrowV2 | ClaimBundleRefund
        ));
        let mut data = vec![0; BundleEscrowV2::LEN_V3];
        let state = BundleEscrowV2 {
            reward_tier: RequestTier::Small as u64,
            ..BundleEscrowV2::default()
        };
        assert!(state.write_bytes_with_layout(&mut data, AccountLayoutVersion::V3));
        BundleEscrowV2::from_bytes_mut(&mut data)
            .unwrap()
            .small_v3_mut()
            .unwrap()
            .mint = [44; 32].into();
        case.accounts[index].data = data;
        if instruction == PostBundleResultV2 {
            case.data = bytemuck::bytes_of(&PostBundleResultV3Args::zeroed()).to_vec();
        }
        // V3 page creation reads the escrow without updating its V4 lifecycle fields.
        if instruction == InitBundleVerifierPageV2 {
            case.accounts[index].writable = false;
            case.assert_valid();
        } else {
            case.assert_valid();
            case.accounts[index].executable = true;
            assert_eq!(
                case.parse(),
                Err(ProgramError::InvalidArgument),
                "{instruction:?}: executable V3 Small escrow"
            );
        }
    }
    for (instruction, mut case) in cases() {
        for index in 0..case.accounts.len() {
            if case.accounts[index].data.len() == BundleEscrowV2::LEN_V4 {
                let original = case.accounts[index].data.clone();
                case.accounts[index].data.pop();
                assert_eq!(
                    case.parse(),
                    Err(ProgramError::Custom(
                        AuctionError::InvalidBundleEscrowV2State.code()
                    )),
                    "{instruction:?}: truncated escrow"
                );
                case.accounts[index].data = original;
                BundleEscrowV2::from_bytes_mut(&mut case.accounts[index].data)
                    .unwrap()
                    .lifecycle_mut()
                    .unwrap()
                    .expected_page_count = 0;
                assert_eq!(
                    case.parse(),
                    Err(ProgramError::Custom(
                        AuctionError::InvalidVerifierPageV2Input.code()
                    )),
                    "{instruction:?}: missing page count"
                );
            }
        }
    }
}

#[test]
fn executable_payout_recipients_remain_allowed() {
    use AuctionInstruction::*;

    let mut refund = case(ClaimBundleRefund).unwrap();
    refund.accounts[1].executable = true;
    refund.assert_valid();

    let mut bond = case(ClaimDisputeBond).unwrap();
    bond.accounts.insert(
        1,
        Account {
            key: [55; 32],
            writable: true,
            executable: true,
            ..Account::default()
        },
    );
    bond.accounts[2].writable = false;
    bond.assert_valid();

    let mut close_page = case(CloseBundleVerifierPageV4).unwrap();
    close_page.accounts[0].executable = true;
    close_page.assert_valid();

    let mut withdraw = case(WithdrawFluxEarnings).unwrap();
    withdraw.accounts[0].executable = true;
    withdraw.assert_valid();
}

#[test]
fn seal_bundle_pricing_rejects_nonzero_reserved_bytes() {
    let mut seal = case(AuctionInstruction::SealBundlePricing).unwrap();
    seal.assert_valid();
    seal.data[7] = 1;
    assert_eq!(seal.parse(), Err(ProgramError::InvalidInstructionData));
}

#[test]
fn init_verifier_page_and_expire_escrow_enforce_writability_boundaries() {
    let mut init_page = case(AuctionInstruction::InitBundleVerifierPageV2).unwrap();
    init_page.assert_valid();
    init_page.accounts[1].writable = false;
    assert_eq!(
        init_page.parse(),
        Err(ProgramError::InvalidArgument),
        "InitBundleVerifierPageV2 must reject non-writable V4 bundle_escrow"
    );

    let mut expire = case(AuctionInstruction::ExpireBundleEscrowV2).unwrap();
    expire.accounts[1].writable = false;
    expire.assert_valid();
    expire.accounts[1].writable = true;
    expire.assert_valid();

    let mut dispute = dispute_for(expire.accounts[0].key, 0)
        .writable()
        .non_executable(ProgramError::InvalidArgument);
    let bond_refund = Account {
        key: [82; 32],
        ..Account::default()
    };

    // A single trailing dispute account without bond_refund_recipient is malformed.
    expire.accounts.push(dispute.clone());
    assert_eq!(
        expire.parse(),
        Err(ProgramError::Custom(AuctionError::NotEnoughAccounts.code())),
        "ExpireBundleEscrowV2 must reject solitary dispute account without bond_refund_recipient"
    );

    expire.accounts.push(bond_refund);
    expire.assert_valid();
    expire.accounts[3].writable = false;
    assert_eq!(
        expire.parse(),
        Err(ProgramError::InvalidArgument),
        "ExpireBundleEscrowV2 must reject non-writable dispute account"
    );
    expire.accounts[3].writable = true;

    expire.accounts[4].writable = true;
    expire.assert_valid();
    expire.accounts[4].writable = false;
    expire.assert_valid();

    // Forging the stored dispute bump must be rejected by create_program_address.
    BundleVerificationDisputeV2::from_bytes_mut(&mut dispute.data)
        .unwrap()
        .bump = dispute.data[66].wrapping_sub(1);
    expire.accounts[3] = dispute;
    assert_eq!(expire.parse(), Err(ProgramError::InvalidSeeds));

    // ConfigPolicyV2 boundary validation rejects wrong byte sizes and forged bumps.
    let mut open = case(AuctionInstruction::OpenBundleEscrowV4).unwrap();
    open.assert_valid();
    let original_policy = open.accounts[2].data.clone();
    open.accounts[2].data.pop();
    assert_eq!(
        open.parse(),
        Err(ProgramError::Custom(
            AuctionError::InvalidConfigPolicyV2Data.code()
        ))
    );
    open.accounts[2].data = original_policy;
    let stored_bump = u64::from_le_bytes(open.accounts[2].data[..8].try_into().unwrap());
    open.accounts[2].data[..8].copy_from_slice(&stored_bump.wrapping_sub(1).to_le_bytes());
    assert_eq!(open.parse(), Err(ProgramError::InvalidSeeds));
}

#[test]
fn select_bundle_verifiers_allows_readonly_refund_recipients_and_guards_dispute_account() {
    // Initial selection accepts a read-only or writable requester refund recipient.
    let mut initial = case(AuctionInstruction::SelectBundleVerifiersV2).unwrap();
    initial.accounts.push(Account {
        key: [61; 32],
        ..Account::default()
    });
    initial.assert_valid();
    initial.accounts[3].writable = true;
    initial.assert_valid();

    // Disputed replacement requires a mutable initialized dispute account and allows
    // a read-only or writable bond refund recipient.
    let mut replacement = case(AuctionInstruction::SelectBundleVerifiersV2).unwrap();
    let escrow_key = replacement.accounts[0].key;
    BundleEscrowV2::from_bytes_mut(&mut replacement.accounts[0].data)
        .unwrap()
        .status = BundleEscrowV2Status::Disputed;
    let dispute = dispute_for(escrow_key, 0)
        .writable()
        .non_executable(ProgramError::InvalidArgument);
    replacement.accounts.push(dispute.clone());
    replacement.accounts.push(Account {
        key: [62; 32],
        ..Account::default()
    });
    replacement.assert_valid();
    replacement.accounts[4].writable = true;
    replacement.assert_valid();
    replacement.accounts[3].writable = false;
    assert_eq!(replacement.parse(), Err(ProgramError::InvalidArgument));

    // Presence of bond_refund_recipient forces dispute validation on selection_account even when
    // the escrow status is not Disputed.
    let mut five_accounts = case(AuctionInstruction::SelectBundleVerifiersV2).unwrap();
    let escrow_key = five_accounts.accounts[0].key;
    five_accounts.accounts.push(Account {
        key: [63; 32],
        ..Account::default()
    });
    five_accounts.accounts.push(Account {
        key: [64; 32],
        ..Account::default()
    });
    assert_eq!(
        five_accounts.parse(),
        Err(ProgramError::InvalidAccountOwner),
        "selection_account must be validated as a dispute account when bond_refund_recipient is present"
    );
    five_accounts.accounts[3] = dispute_for(escrow_key, 0)
        .writable()
        .non_executable(ProgramError::InvalidArgument);
    five_accounts.assert_valid();
}

#[test]
fn set_config_policy_optional_mint_allows_writable_and_signer_but_rejects_executable() {
    let mut set_policy = case(AuctionInstruction::SetConfigPolicyV2).unwrap();
    set_policy.accounts.push(Account {
        key: [73; 32],
        ..Account::default()
    });
    set_policy.assert_valid();

    set_policy.accounts[2].writable = true;
    set_policy.assert_valid();

    set_policy.accounts[2].writable = false;
    set_policy.accounts[2].signer = true;
    set_policy.assert_valid();

    set_policy.accounts[2].writable = true;
    set_policy.accounts[2].signer = true;
    set_policy.assert_valid();

    set_policy.accounts[2].executable = true;
    assert_eq!(set_policy.parse(), Err(ProgramError::InvalidArgument));
}

#[test]
fn validate_initialized_dispute_account_rejects_non_auction_owner() {
    let escrow_key = [88; 32];
    let (_, expected_bump) = dispute_pda(escrow_key, 0);
    let mut dispute = dispute_for(escrow_key, 0);

    with_accounts(std::slice::from_ref(&dispute), |accounts| {
        assert_eq!(
            ambient_auction_interface::pda::validate_initialized_dispute_account(
                &accounts[0],
                Some(&escrow_key),
            ),
            Ok(expected_bump)
        );
    });

    dispute.owner = [99; 32];
    with_accounts(std::slice::from_ref(&dispute), |accounts| {
        assert_eq!(
            ambient_auction_interface::pda::validate_initialized_dispute_account(
                &accounts[0],
                Some(&escrow_key),
            ),
            Err(ProgramError::InvalidAccountOwner)
        );
    });
}

#[test]
fn dispute_validators_reject_tampered_zero_bump_on_initialized_account() {
    let escrow_key = [88; 32];
    let (dispute_key, expected_bump) = dispute_pda(escrow_key, 0);
    assert_ne!(
        expected_bump, 0,
        "test fixture requires nonzero canonical bump"
    );

    let mut dispute = dispute_for(escrow_key, 0);
    BundleVerificationDisputeV2::from_bytes_mut(&mut dispute.data)
        .unwrap()
        .bump = 0;

    with_accounts(std::slice::from_ref(&dispute), |accounts| {
        assert_eq!(
            ambient_auction_interface::pda::validate_initialized_dispute_account(
                &accounts[0],
                Some(&escrow_key),
            ),
            Err(ProgramError::InvalidSeeds)
        );
        assert_eq!(
            ambient_auction_interface::pda::validate_bundle_verification_dispute_v2_pda(
                &escrow_key,
                &accounts[0],
                0,
            ),
            Err(ProgramError::InvalidSeeds)
        );
    });

    // Uninitialized System-owned disputes still fall back to `find_program_address`.
    let uninitialized = Account {
        key: dispute_key,
        owner: [0; 32],
        ..Account::default()
    };
    with_accounts(std::slice::from_ref(&uninitialized), |accounts| {
        assert_eq!(
            ambient_auction_interface::pda::validate_bundle_verification_dispute_v2_pda(
                &escrow_key,
                &accounts[0],
                0,
            ),
            Ok(expected_bump)
        );
    });

    // Truncated ConfigPolicyV2 data fails cleanly without indexing panics.
    let mut short_policy = policy();
    short_policy.data.truncate(4);
    with_accounts(std::slice::from_ref(&short_policy), |accounts| {
        assert_eq!(
            ambient_auction_interface::pda::validate_config_policy_v2(&accounts[0]),
            Err(ProgramError::Custom(
                AuctionError::InvalidConfigPolicyV2Data.code()
            ))
        );
    });
}

#[test]
fn small_v3_set_config_policy_rejects_paid_dispute_bond_rate_and_authorize_validates_escrow() {
    let mut set = case(AuctionInstruction::SetConfigPolicyV2).unwrap();
    let mut args = SetConfigPolicySmallV3Args::zeroed();
    args.patch_kind = ConfigPolicyV2PatchKind::PAID_DISPUTE_BOND_RATE;
    set.data = bytemuck::bytes_of(&args).to_vec();
    assert_eq!(
        set.parse(),
        Err(ProgramError::InvalidInstructionData),
        "SetConfigPolicySmallV3Args must reject PAID_DISPUTE_BOND_RATE"
    );

    let mut auth = case(AuctionInstruction::AuthorizeBundleDisputeEvidenceV4).unwrap();
    auth.assert_valid();
    let mut bad_escrow = escrow().data;
    BundleEscrowV2::from_bytes_mut(&mut bad_escrow)
        .unwrap()
        .reward_tier = RequestTier::Small as u64;
    auth.accounts[1].data = bad_escrow;
    assert_eq!(
        auth.parse(),
        Err(ProgramError::Custom(
            AuctionError::InvalidBundleEscrowV2State.code()
        )),
        "AuthorizeBundleDisputeEvidenceV4 must validate Small-tier/mint consistency on bundle_escrow"
    );

    let mut bad_pages = escrow().data;
    BundleEscrowV2::from_bytes_mut(&mut bad_pages)
        .unwrap()
        .lifecycle_mut()
        .unwrap()
        .expected_page_count = 0;
    auth.accounts[1].data = bad_pages;
    assert_eq!(
        auth.parse(),
        Err(ProgramError::Custom(
            AuctionError::InvalidVerifierPageV2Input.code()
        )),
        "AuthorizeBundleDisputeEvidenceV4 must validate expected_page_count on bundle_escrow"
    );
}

#[test]
fn mutable_auction_accounts_check_owner_before_writability_and_v3_commit_rejects_extra_accounts() {
    use AuctionInstruction::*;

    let mut dispute = case(DisputeBundleVerificationV2).unwrap();
    dispute.accounts[1].owner = [99; 32];
    dispute.accounts[1].writable = false;
    assert_eq!(dispute.parse(), Err(ProgramError::InvalidAccountOwner));

    let mut select = case(SelectBundleVerifiersV2).unwrap();
    select.accounts[0].owner = [99; 32];
    select.accounts[0].writable = false;
    assert_eq!(select.parse(), Err(ProgramError::InvalidAccountOwner));

    let mut verifier_claim = case(ClaimVerifierLstakeV2).unwrap();
    verifier_claim.accounts[5].owner = [99; 32];
    verifier_claim.accounts[5].writable = false;
    assert_eq!(
        verifier_claim.parse(),
        Err(ProgramError::InvalidAccountOwner)
    );

    let mut post = case(PostBundleResultV2).unwrap();
    let mut bad_page = page();
    bad_page.owner = [99; 32];
    bad_page.writable = false;
    post.accounts.push(bad_page);
    assert_eq!(post.parse(), Err(ProgramError::InvalidAccountOwner));

    let mut commit_v3 = case(CommitAuctionSettlementV3).unwrap();
    commit_v3.assert_valid();
    commit_v3
        .accounts
        .push(selection_sysvar(AUCTION_VERIFIERS_HISTORY_ID));
    commit_v3.accounts.push(selection_sysvar(HASHES));
    assert_eq!(commit_v3.parse(), Err(ProgramError::InvalidArgument));
}
