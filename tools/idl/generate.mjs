import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { rootNodeFromAnchor } from '@codama/nodes-from-anchor';
import {
  accountLinkNode,
  accountNode,
  accountValueNode,
  argumentValueNode,
  bytesTypeNode,
  constantDiscriminatorNode,
  constantNode,
  constantPdaSeedNodeFromString,
  constantValueNode,
  createFromRoot,
  fixedSizeTypeNode,
  instructionArgumentNode,
  numberTypeNode,
  numberValueNode,
  pdaLinkNode,
  pdaNode,
  pdaSeedValueNode,
  pdaValueNode,
  publicKeyTypeNode,
  publicKeyValueNode,
  stringTypeNode,
  stringValueNode,
  variablePdaSeedNode,
} from 'codama';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const args = process.argv.slice(2);
const check = args.includes('--check');
const outIndex = args.indexOf('--out-dir');
const outputRoot = outIndex === -1 ? root : resolve(args[outIndex + 1]);
const temporary = mkdtempSync(join(tmpdir(), 'ambient-auction-v2-idl-'));
const rawPath = join(temporary, 'shank.json');
const generated = spawnSync(
  'cargo', ['run', '--quiet', '--locked', '--features', 'idl', '--example', 'generate_v2_idl', '--', rawPath],
  { cwd: root, stdio: 'inherit' },
);
if (generated.status !== 0) process.exit(generated.status ?? 1);

const shank = JSON.parse(readFileSync(rawPath, 'utf8'));
shank.name = 'ambient_auction_v2';

const instructionDocs = {
  OpenBundleEscrowV2: 'Historical encoding. The current program rejects instruction 12.',
  CommitAuctionSettlementV2: 'For Small V3 settlement, append the read-only verifier history and slot hashes together.',
  PostBundleResultV2: 'Small jobs use the PostBundleResultV3Args layout under the same instruction number. For authorized replacement evidence, append the page and then the read-only dispute account.',
  FinalizeBundleVerificationV2: 'Append the page and dispute accounts for this settlement. See idl/V2_INTERFACE.md for their order and the optional Flux payout encoding.',
  ClaimVerifierLstakeV2: 'Append the writable verifier pages in ascending page order.',
  ExpireBundleEscrowV2: 'Append dispute and refund accounts for disputed expiry. See idl/V2_INTERFACE.md.',
  InitConfigPolicyV2: 'Only builds with dev-config-policy-init accept instruction 19. The alternate Small layout is InitConfigPolicySmallV3Args.',
  SetConfigPolicyV2: 'SetConfigPolicySmallV3Args encodes the shorter Small policy payload under the same instruction number.',
  DisputeBundleVerificationV2: 'Append the read-only verifier history account for a paid verdict dispute.',
  SelectBundleVerifiersV2: 'The writable selection account is the requester refund recipient for initial selection or the dispute account for replacement. A paid replacement can append the bond refund recipient.',
};
for (const instruction of shank.instructions) {
  if (instructionDocs[instruction.name]) instruction.docs = [instructionDocs[instruction.name]];
}

const constants = [
  ['PROGRAM_ID', 'publicKey', 'Auction111111111111111111111111111111111111'],
  ['CONFIG_SEED', 'string', 'global_config'],
  ['CONFIG_POLICY_V2_SEED', 'string', 'policy_v2'],
  ['BUNDLE_ESCROW_V2_SEED', 'string', 'bundle_escrow_v2'],
  ['BUNDLE_VERIFIER_PAGE_V2_SEED', 'string', 'bundle_verifier_page_v2'],
  ['BUNDLE_DISPUTE_VERIFIER_PAGE_V2_SEED', 'string', 'bundle_dispute_verifier_page_v2'],
  ['BUNDLE_VERIFICATION_DISPUTE_V2_SEED', 'string', 'bundle_verification_dispute_v2'],
  ['MAX_VERIFIERS_PER_AUCTION', 'u64', 3],
  ['MAX_BUNDLE_VERIFIER_PAGE_V2_ENTRIES', 'u64', 6],
  ['BUNDLE_ESCROW_V2_ACCOUNT_SIZE', 'u64', 568],
  ['BUNDLE_VERIFIER_PAGE_V2_ACCOUNT_SIZE', 'u64', 880],
  ['BUNDLE_VERIFICATION_DISPUTE_V2_ACCOUNT_SIZE', 'u64', 192],
  ['CONFIG_POLICY_V2_ACCOUNT_SIZE', 'u64', 1568],
  ['ACCOUNT_LAYOUT_VERSION_V1', 'u8', 1],
  ['ACCOUNT_LAYOUT_VERSION_V2', 'u8', 2],
  ['VERIFICATION_VERDICT_V2_UNSET', 'u8', 0],
  ['VERIFICATION_VERDICT_V2_VERIFIED', 'u8', 1],
  ['VERIFICATION_VERDICT_V2_REJECTED', 'u8', 2],
  ['BUNDLE_VERIFICATION_DISPUTE_V2_KIND_UNSET', 'u8', 0],
  ['BUNDLE_VERIFICATION_DISPUTE_V2_KIND_MISSED_VERIFICATION', 'u8', 1],
  ['BUNDLE_VERIFICATION_DISPUTE_V2_KIND_PAID_VERDICT_DISPUTE', 'u8', 2],
  ['BUNDLE_ESCROW_V2_STATUS_OPEN', 'u64', 0],
  ['BUNDLE_ESCROW_V2_STATUS_AWARDED', 'u64', 1],
  ['BUNDLE_ESCROW_V2_STATUS_RESULT_POSTED', 'u64', 2],
  ['BUNDLE_ESCROW_V2_STATUS_FINALIZED_VERIFIED', 'u64', 3],
  ['BUNDLE_ESCROW_V2_STATUS_FINALIZED_REJECTED', 'u64', 4],
  ['BUNDLE_ESCROW_V2_STATUS_EXPIRED', 'u64', 5],
  ['BUNDLE_ESCROW_V2_STATUS_PROVISIONAL_VERIFIED', 'u64', 6],
  ['BUNDLE_ESCROW_V2_STATUS_PROVISIONAL_REJECTED', 'u64', 7],
  ['BUNDLE_ESCROW_V2_STATUS_DISPUTED', 'u64', 8],
  ['BUNDLE_ESCROW_V2_STATUS_INSUFFICIENT_ELIGIBLE_VERIFIERS', 'u64', 9],
];

shank.constants = constants.map(([name, type, value]) => ({
  name,
  type,
  value: type === 'string' || type === 'publicKey' ? JSON.stringify(value) : String(value),
}));
const accountHeaders = {
  bundleEscrowV2: [8, 2],
  bundleVerifierPageV2: [9, 2],
  bundleVerificationDisputeV2: [10, 1],
};
shank.metadata = {
  ...shank.metadata,
  dynamicAccounts: 'See idl/V2_INTERFACE.md',
  accountHeaders,
  pdas: [
    ['configPolicyV2', ['global_config', 'policy_v2']],
    ['bundleEscrowV2', ['bundle_escrow_v2', 'payer', 'bundle_hash', 'bundle_version_le']],
    ['bundleVerifierPageV2', ['bundle_verifier_page_v2', 'bundle_escrow', 'page_index_le']],
    ['bundleDisputeVerifierPageV2', ['bundle_dispute_verifier_page_v2', 'bundle_escrow', 'page_index_le']],
    ['bundleVerificationDisputeV2', ['bundle_verification_dispute_v2', 'bundle_escrow']],
  ].map(([name, seeds]) => ({ name, seeds })),
};

const literal = (value) => constantPdaSeedNodeFromString('utf8', value);
const pdas = [
  pdaNode({ name: 'configPolicyV2', seeds: [literal('global_config'), literal('policy_v2')] }),
  pdaNode({
    name: 'bundleEscrowV2',
    seeds: [
      literal('bundle_escrow_v2'),
      variablePdaSeedNode('payer', publicKeyTypeNode()),
      variablePdaSeedNode('bundleHash', fixedSizeTypeNode(bytesTypeNode(), 32)),
      variablePdaSeedNode('bundleVersion', numberTypeNode('u32')),
    ],
  }),
  pdaNode({
    name: 'bundleVerifierPageV2',
    seeds: [
      literal('bundle_verifier_page_v2'),
      variablePdaSeedNode('bundleEscrow', publicKeyTypeNode()),
      variablePdaSeedNode('pageIndex', numberTypeNode('u16')),
    ],
  }),
  pdaNode({
    name: 'bundleDisputeVerifierPageV2',
    seeds: [
      literal('bundle_dispute_verifier_page_v2'),
      variablePdaSeedNode('bundleEscrow', publicKeyTypeNode()),
      variablePdaSeedNode('pageIndex', numberTypeNode('u16')),
    ],
  }),
  pdaNode({
    name: 'bundleVerificationDisputeV2',
    seeds: [
      literal('bundle_verification_dispute_v2'),
      variablePdaSeedNode('bundleEscrow', publicKeyTypeNode()),
    ],
  }),
];

const nativeConstant = ([name, type, value]) => {
  if (type === 'publicKey') return constantNode(name, publicKeyTypeNode(), publicKeyValueNode(value));
  if (type === 'string') return constantNode(name, stringTypeNode('utf8'), stringValueNode(value));
  return constantNode(name, numberTypeNode(type), numberValueNode(value));
};

const source = createFromRoot(rootNodeFromAnchor(shank)).getRoot();
const accountPdas = {
  bundleEscrowV2: 'bundleEscrowV2',
  bundleVerifierPageV2: 'bundleVerifierPageV2',
  bundleVerificationDisputeV2: 'bundleVerificationDisputeV2',
  configPolicyV2: 'configPolicyV2',
};
const accounts = source.program.accounts.map((account) => accountNode({
  ...account,
  pda: pdaLinkNode(accountPdas[account.name]),
  discriminators: accountHeaders[account.name]?.map((byte, offset) =>
    constantDiscriminatorNode(constantValueNode(numberTypeNode('u8'), numberValueNode(byte)), offset)),
}));

const pdaSeeds = (...entries) => entries.map(([name, value]) => pdaSeedValueNode(name, value));
const instructionsWithOmittedOptionals = new Set([
  'commitAuctionSettlementV2',
  'selectBundleVerifiersV2',
  'postBundleResultV2',
  'disputeBundleVerificationV2',
]);
// The Small payload nests the existing post arguments. Keep the ordinary client builder flat.
const postArgs = source.program.definedTypes.find((type) => type.name === 'postBundleResultV2Args');
const instructions = source.program.instructions.map((instruction) => ({
  ...instruction,
  arguments: instruction.arguments.flatMap((argument) => argument.type.kind === 'definedTypeLinkNode'
    && argument.type.name === postArgs.name
    ? postArgs.type.fields.map((field) => instructionArgumentNode(field))
    : [argument]),
  optionalAccountStrategy: instructionsWithOmittedOptionals.has(instruction.name)
    ? 'omitted'
    : instruction.optionalAccountStrategy,
  accounts: instruction.accounts.map((account) => {
    let defaultValue = account.defaultValue;
    if (instruction.name === 'selectBundleVerifiersV2' && account.name === 'auctionVerifiers') {
      defaultValue = publicKeyValueNode('FhVPJKzKCFcx4miARcLoLc84jPLGxL6e7FaLv2QCFbzh');
    }
    if (instruction.name === 'selectBundleVerifiersV2' && account.name === 'slotHashes') {
      defaultValue = publicKeyValueNode('SysvarS1otHashes111111111111111111111111111');
    }
    if (account.name === 'configPolicy') defaultValue = pdaValueNode('configPolicyV2');
    if (instruction.name === 'openBundleEscrowV2' && account.name === 'bundleEscrow') {
      defaultValue = pdaValueNode('bundleEscrowV2', pdaSeeds(
        ['payer', accountValueNode('payer')],
        ['bundleHash', argumentValueNode('bundleHash')],
        ['bundleVersion', argumentValueNode('bundleVersion')],
      ));
    }
    if (instruction.name === 'initBundleVerifierPageV2' && account.name === 'bundleVerifierPage') {
      defaultValue = pdaValueNode('bundleVerifierPageV2', pdaSeeds(
        ['bundleEscrow', accountValueNode('bundleEscrow')],
        ['pageIndex', argumentValueNode('pageIndex')],
      ));
    }
    if (instruction.name === 'disputeBundleVerificationV2' && account.name === 'bundleVerificationDispute') {
      defaultValue = pdaValueNode('bundleVerificationDisputeV2', pdaSeeds(
        ['bundleEscrow', accountValueNode('bundleEscrow')],
      ));
    }
    const accountLink = accountPdas[account.name] ? accountLinkNode(accountPdas[account.name]) : account.accountLink;
    return { ...account, ...(defaultValue ? { defaultValue } : {}), ...(accountLink ? { accountLink } : {}) };
  }),
}));

const codama = {
  ...source,
  program: {
    ...source.program,
    name: 'ambientAuctionV2',
    docs: ['Auction instruction numbers 12 through 23. See idl/V2_INTERFACE.md for program support and additional accounts.'],
    accounts,
    instructions,
    pdas,
    constants: constants.map(nativeConstant),
  },
};

const outputs = new Map([
  [join(outputRoot, 'idl', 'ambient_auction_v2.json'), `${JSON.stringify(shank, null, 2)}\n`],
  [join(outputRoot, 'codama', 'ambient_auction_v2.json'), `${JSON.stringify(codama, null, 2)}\n`],
]);

for (const [path, contents] of outputs) {
  if (check) {
    if (readFileSync(path, 'utf8') !== contents) {
      console.error(`${path} is stale; run pnpm idl`);
      process.exitCode = 1;
    }
  } else {
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, contents);
  }
}

rmSync(temporary, { recursive: true, force: true });
