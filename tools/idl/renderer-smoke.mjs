import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createFromJson } from 'codama';
import { renderVisitor as renderJavaScript } from '@codama/renderers-js';
import { renderVisitor as renderRust } from '@codama/renderers-rust';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
mkdirSync(join(root, 'target'), { recursive: true });
const temporary = mkdtempSync(join(root, 'target', 'idl-render-'));
const jsRoot = join(temporary, 'js');
const jsOut = join(temporary, 'js-out');
const rustRoot = join(temporary, 'rust');
mkdirSync(jsRoot, { recursive: true });
mkdirSync(join(rustRoot, 'src'), { recursive: true });
writeFileSync(
  join(rustRoot, 'Cargo.toml'),
  '[package]\nname = "ambient-auction-v2-idl-smoke"\nversion = "0.0.0"\nedition = "2021"\n\n[features]\nfetch = []\n\n[dependencies]\nnum-traits = "^0.2"\n',
);
writeFileSync(join(rustRoot, 'src', 'lib.rs'), 'pub mod generated;\npub use generated::*;\n');

const codama = createFromJson(readFileSync(join(root, 'codama', 'ambient_auction_v2.json'), 'utf8'));
await codama.accept(renderJavaScript(jsRoot, { formatCode: false, syncPackageJson: false }));
codama.accept(renderRust(rustRoot, {
  anchorTraits: false,
  formatCode: false,
  syncCargoToml: true,
}));

const run = (command, args, options = {}) => {
  const result = spawnSync(command, args, {
    cwd: root,
    encoding: 'utf8',
    stdio: 'inherit',
    ...options,
  });
  if (result.status !== 0) {
    console.error(`renderer smoke artifacts retained at ${temporary}`);
    process.exit(result.status ?? 1);
  }
};

// Type-check generated JS.
run('pnpm', [
  'exec',
  'tsc',
  '--noEmit',
  '--target',
  'ES2022',
  '--module',
  'ESNext',
  '--moduleResolution',
  'Bundler',
  '--types',
  'node',
  '--skipLibCheck',
  join(jsRoot, 'src', 'generated', 'index.ts'),
]);

// Compile generated JS to CommonJS so Node can resolve directory imports.
writeFileSync(join(jsRoot, 'package.json'), '{"type": "commonjs"}');
mkdirSync(jsOut, { recursive: true });
writeFileSync(join(jsOut, 'package.json'), '{"type": "commonjs"}');
run('pnpm', [
  'exec',
  'tsc',
  '--outDir', jsOut,
  '--target', 'ES2022',
  '--module', 'CommonJS',
  '--moduleResolution', 'Node',
  '--types', 'node',
  '--skipLibCheck',
  '--esModuleInterop',
  join(jsRoot, 'src', 'generated', 'index.ts'),
]);

// Exercise the generated clients with the actual optional-account shapes.
const jsSmoke = `
const assert = require('node:assert/strict');
const {
  getSelectBundleVerifiersV2Instruction, parseSelectBundleVerifiersV2Instruction,
  getPostBundleResultV2Instruction, parsePostBundleResultV2Instruction,
  getPostBundleResultV3ArgsEncoder, getInitConfigPolicySmallV3ArgsEncoder, getSetConfigPolicySmallV3ArgsEncoder,
  getDisputeBundleVerificationV2Instruction,
  getCommitAuctionSettlementV2Instruction,
} = require('${join(jsOut, 'index.js').replace(/\\/g, '/')}');

const escrow = '11111111111111111111111111111112';
const dispute = '11111111111111111111111111111113';
const authority = { address: '11111111111111111111111111111114' };
const page = '11111111111111111111111111111115';
const refund = '11111111111111111111111111111116';
const history = 'FhVPJKzKCFcx4miARcLoLc84jPLGxL6e7FaLv2QCFbzh';
const hashes = 'SysvarS1otHashes111111111111111111111111111';
const system = '11111111111111111111111111111111';
const addresses = (ix) => ix.accounts.map((account) => account.address);

for (const [tail, expected] of [
  [{}, []],
  [{ selectionAccount: refund }, [refund]],
  [{ selectionAccount: dispute }, [dispute]],
  [{ selectionAccount: dispute, bondRefundRecipient: refund }, [dispute, refund]],
]) {
  const ix = getSelectBundleVerifiersV2Instruction({ bundleEscrow: escrow, ...tail });
  assert.deepEqual(addresses(ix), [escrow, history, hashes, ...expected]);
  const parsed = parseSelectBundleVerifiersV2Instruction(ix);
  assert.equal(parsed.accounts.selectionAccount?.address, expected[0]);
  assert.equal(parsed.accounts.bondRefundRecipient?.address, expected[1]);
  assert.equal(ix.data[0], 23);
}

const entries = Array.from({ length: 6 }, () => ({
  jobId: escrow, postedOutputTokens: 0n, acceptedOutputTokens: 0n,
  assignedVerifiersTokenRanges: [0n, 0n, 0n, 0n, 0n, 0n],
  verifierRewardTokens: [0n, 0n, 0n], verdict: 0, verifierClaimedBitmap: 0,
  reserved: new Uint8Array(6),
}));
const post = {
  resultHash: new Uint8Array(32), postedOutputTokens: 0n, pageIndex: 0, pageEntryCount: 0,
  reserved: new Uint8Array(4), pageEntries: entries,
};
for (const [tail, expected] of [
  [{}, []],
  [{ bundleVerifierPage: page }, [page]],
  [{ bundleVerifierPage: page, bundleVerificationDispute: dispute }, [page, dispute]],
]) {
  const ix = getPostBundleResultV2Instruction({
    authority, bundleEscrow: escrow, configPolicy: escrow, ...post, ...tail,
  });
  assert.deepEqual(addresses(ix), [authority.address, escrow, escrow, ...expected]);
  const parsed = parsePostBundleResultV2Instruction(ix);
  assert.equal(parsed.accounts.bundleVerifierPage?.address, expected[0]);
  assert.equal(parsed.accounts.bundleVerificationDispute?.address, expected[1]);
  if (expected.length === 2) assert.equal(ix.accounts[4].role, 0);
}
const ordinary = getPostBundleResultV2Instruction({ authority, bundleEscrow: escrow, configPolicy: escrow, ...post });
const inputTokens = [1n, 2n, 3n, 4n, 5n, 6n];
const smallPost = Buffer.from(getPostBundleResultV3ArgsEncoder().encode({ post, inputTokens }));
assert.deepEqual(smallPost.subarray(0, -48), Buffer.from(ordinary.data.subarray(1)));
assert.deepEqual(inputTokens.map((_, index) => smallPost.readBigUInt64LE(smallPost.length - 48 + 8 * index)), inputTokens);
assert.equal(getInitConfigPolicySmallV3ArgsEncoder().fixedSize, 584);
assert.equal(getSetConfigPolicySmallV3ArgsEncoder().fixedSize, 160);

for (const paid of [false, true]) {
  const ix = getDisputeBundleVerificationV2Instruction({
    disputePayer: authority, bundleEscrow: escrow, bundleVerificationDispute: dispute,
    bondRefundRecipient: refund, configPolicy: escrow, systemProgram: system,
    kind: paid ? 2 : 1, reserved: new Uint8Array(7),
    ...(paid ? { auctionVerifiers: history } : {}),
  });
  assert.deepEqual(addresses(ix).slice(6), paid ? [history] : []);
}
for (const small of [false, true]) {
  const ix = getCommitAuctionSettlementV2Instruction({
    coordinator: authority, bundleEscrow: escrow, configPolicy: escrow, winnerVoteAccount: page,
    auctionHash: new Uint8Array(32), winnerNodePubkey: refund, clearingPricePerOutputToken: 0n,
    ...(small ? { auctionVerifiers: history, slotHashes: hashes } : {}),
  });
  assert.deepEqual(addresses(ix).slice(4), small ? [history, hashes] : []);
}
console.log('JavaScript account order and alternate payloads passed.');
`;
writeFileSync(join(temporary, 'js-smoke.cjs'), jsSmoke);
run('node', [join(temporary, 'js-smoke.cjs')]);

// Rust behavioral checks: verify account counts for the same instructions.
const rustSmoke = `
use ambient_auction_v2_idl_smoke::instructions::*;
use ambient_auction_v2_idl_smoke::types::BundleVerifierPageV2Entry;
use solana_address::Address;

fn empty_entry() -> BundleVerifierPageV2Entry {
    BundleVerifierPageV2Entry {
        job_id: Address::default(),
        posted_output_tokens: 0,
        accepted_output_tokens: 0,
        assigned_verifiers_token_ranges: [0; 6],
        verifier_reward_tokens: [0; 3],
        verdict: 0,
        verifier_claimed_bitmap: 0,
        reserved: [0; 6],
    }
}

#[test]
fn select_emits_three_fixed_accounts_and_the_supplied_tail() {
    let escrow = Address::new_from_array([1; 32]);
    let dispute = Address::new_from_array([2; 32]);
    let refund = Address::new_from_array([3; 32]);
    let history = "FhVPJKzKCFcx4miARcLoLc84jPLGxL6e7FaLv2QCFbzh".parse::<Address>().unwrap();
    let hashes = "SysvarS1otHashes111111111111111111111111111".parse::<Address>().unwrap();
    for (selection, bond) in [(None,None), (Some(refund),None), (Some(dispute),None), (Some(dispute),Some(refund))] {
        let ix = SelectBundleVerifiersV2Builder::new().bundle_escrow(escrow)
            .selection_account(selection).bond_refund_recipient(bond).instruction();
        let expected: Vec<_> = [escrow, history, hashes].into_iter().chain(selection).chain(bond).collect();
        assert_eq!(ix.accounts.iter().map(|meta| meta.pubkey).collect::<Vec<_>>(), expected);
        assert!(!ix.accounts[1].is_writable && !ix.accounts[2].is_writable);
        assert_eq!(ix.data, [23]);
    }
}

#[test]
fn post_emits_only_supplied_page_and_dispute() {
    let page = Address::new_from_array([2; 32]);
    let dispute = Address::new_from_array([3; 32]);
    for (page, dispute) in [(None,None), (Some(page),None), (Some(page),Some(dispute))] {
        let ix = PostBundleResultV2 {
            authority: Address::default(), bundle_escrow: Address::default(), config_policy: Address::default(),
            bundle_verifier_page: page, bundle_verification_dispute: dispute,
        }.instruction(PostBundleResultV2InstructionArgs {
            result_hash: [0;32], posted_output_tokens: 0, page_index: 0, page_entry_count: 0,
            reserved: [0;4], page_entries: std::array::from_fn(|_| empty_entry()),
        });
        let expected: Vec<_> = page.into_iter().chain(dispute).collect();
        assert_eq!(ix.accounts[3..].iter().map(|meta| meta.pubkey).collect::<Vec<_>>(),expected);
        if dispute.is_some() { assert!(!ix.accounts[4].is_writable); }
    }
}
`;
mkdirSync(join(rustRoot, 'tests'), { recursive: true });
writeFileSync(join(rustRoot, 'tests', 'smoke.rs'), rustSmoke);
writeFileSync(
  join(rustRoot, 'Cargo.toml'),
  readFileSync(join(rustRoot, 'Cargo.toml'), 'utf8') + '\n[[test]]\nname = "smoke"\npath = "tests/smoke.rs"\n',
);

copyFileSync(join(root, 'tools', 'idl', 'renderer-Cargo.lock'), join(rustRoot, 'Cargo.lock'));
run('cargo', ['test', '--locked', '--quiet', '--manifest-path', join(rustRoot, 'Cargo.toml'), '--test', 'smoke'], {
  env: { ...process.env, CARGO_TARGET_DIR: process.env.CARGO_TARGET_DIR ?? join(temporary, 'cargo-target') },
});

rmSync(temporary, { recursive: true, force: true });
