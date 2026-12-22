import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { renderReference } from './reference.mjs';
import { rootNodeFromAnchor } from '@codama/nodes-from-anchor';
import { getRenderMapVisitor } from '@codama/renderers-rust';
import {
  accountLinkNode,
  accountNode,
  accountValueNode,
  argumentValueNode,
  bytesTypeNode,
  camelCase,
  constantDiscriminatorNode,
  constantNode,
  constantPdaSeedNodeFromString,
  constantValueNode,
  createFromRoot,
  fixedSizeTypeNode,
  instructionArgumentNode,
  instructionRemainingAccountsNode,
  numberTypeNode,
  numberValueNode,
  pascalCase,
  pdaLinkNode,
  pdaNode,
  pdaSeedValueNode,
  pdaValueNode,
  publicKeyTypeNode,
  publicKeyValueNode,
  sizeDiscriminatorNode,
  snakeCase,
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
const cargoArgs = ['run'];
if (process.env.CARGO_OFFLINE === '1') cargoArgs.push('--offline');
cargoArgs.push('--quiet', '--locked', '--features', 'idl', '--example', 'generate_v2_idl', '--', rawPath);
const generated = spawnSync('cargo', cargoArgs, { cwd: root, stdio: 'inherit' });
if (generated.status !== 0) process.exit(generated.status ?? 1);

const shank = JSON.parse(readFileSync(rawPath, 'utf8'), (_key, value) =>
  value?.defined === 'PageHashV4' ? { array: ['u8', 32] } : value);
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
  CloseBundleVerifierPageV4: 'Use the canonical page when disputed is zero and the dispute page when it is one. The writable funder receives the page rent.',
  AuthorizeBundleDisputeEvidenceV4: 'The instructions sysvar supplies the verifier signatures over the replacement evidence.',
  ClaimSmallCreditsV4: 'The token account is the winning node’s Token-2022 associated token account for Small credits.',
  OpenPricedBundleEscrowV4: 'Append the recorded refund recipient when it differs from the payer.',
  PostBundlePricing: 'For pages with fixed Flux awards, use PostFluxBundlePricingArgs under the same instruction number.',
  SealBundlePricing: 'Append one to three read-only verifier pages in ascending page order. The count must equal the escrow’s expected page count.',
  ClaimFluxEarnings: 'A signing payer credits the winning miner’s ordinary and exact Flux earnings and funds any new balance account. Omit the refund wallet for an independent credit.',
  ClaimBundleRefund: 'Collect the terminal escrow’s available refund. A later miner credit can free a rounding lamport for another claim.',
  ClaimDisputeBond: 'Use the recorded recipient to collect a refundable bond and rent, or rent after forfeiture. Omit the recipient to burn a forfeited bond and leave the rent for later.',
  WithdrawFluxEarnings: 'The miner signs to withdraw whole lamports from its balance. Any fraction stays in the balance.',
};
for (const instruction of shank.instructions) {
  if (instructionDocs[instruction.name]) instruction.docs = [instructionDocs[instruction.name]];
}

const accountLayouts = shank.metadata.accountLayouts;
const rustConstants = shank.constants.map(({ name, type, value }) => [name, type, JSON.parse(value)]);
const seeds = Object.fromEntries(rustConstants
  .filter(([, type]) => type === 'string').map(([name, , value]) => [name, value]));
const constants = [
  ['PROGRAM_ID', 'publicKey', shank.metadata.address],
  ...rustConstants.filter(([name]) => name.startsWith('MAX_')),
  ['BUNDLE_ESCROW_V2_ACCOUNT_SIZE', 'u64', accountLayouts.bundleEscrowV2.size],
  ['BUNDLE_VERIFIER_PAGE_V2_ACCOUNT_SIZE', 'u64', accountLayouts.bundleVerifierPageV2.size],
  ['BUNDLE_VERIFICATION_DISPUTE_V2_ACCOUNT_SIZE', 'u64', accountLayouts.bundleVerificationDisputeV2.size],
  ['CONFIG_POLICY_V2_ACCOUNT_SIZE', 'u64', accountLayouts.configPolicyV2.size],
  ['MINER_FLUX_BALANCE_ACCOUNT_SIZE', 'u64', accountLayouts.minerFluxBalance.size],
  ['REPLAY_ANCHOR_V1_ACCOUNT_SIZE', 'u64', accountLayouts.replayAnchorV1.size],
  ['REPLAY_CLASS_REMOVAL_V1_ACCOUNT_SIZE', 'u64', accountLayouts.replayClassRemovalV1.size],
  ['ACCOUNT_LAYOUT_VERSION_V1', 'u8', 1],
  ['ACCOUNT_LAYOUT_VERSION_V2', 'u8', 2],
  ['ACCOUNT_LAYOUT_VERSION_V3', 'u8', 3],
  ['ACCOUNT_LAYOUT_VERSION_V4', 'u8', 4],
  ...rustConstants.filter(([name]) => !name.startsWith('MAX_')),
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
  value: JSON.stringify(value),
}));
const accountHeaders = Object.fromEntries(Object.entries(accountLayouts)
  .filter(([, layout]) => layout.header)
  .map(([name, layout]) => [name, layout.header]));
const literal = (value) => constantPdaSeedNodeFromString('utf8', value);
const pdas = [
  pdaNode({ name: 'configPolicyV2', seeds: [literal(seeds.CONFIG_SEED), literal(seeds.CONFIG_POLICY_V2_SEED)] }),
  pdaNode({
    name: 'bundleEscrowV2',
    seeds: [
      literal(seeds.BUNDLE_ESCROW_V2_SEED),
      variablePdaSeedNode('payer', publicKeyTypeNode()),
      variablePdaSeedNode('bundleHash', fixedSizeTypeNode(bytesTypeNode(), 32)),
      variablePdaSeedNode('bundleVersion', numberTypeNode('u32')),
    ],
  }),
  pdaNode({
    name: 'bundleVerifierPageV2',
    seeds: [
      literal(seeds.BUNDLE_VERIFIER_PAGE_V2_SEED),
      variablePdaSeedNode('bundleEscrow', publicKeyTypeNode()),
      variablePdaSeedNode('pageIndex', numberTypeNode('u16')),
    ],
  }),
  pdaNode({
    name: 'bundleDisputeVerifierPageV2',
    seeds: [
      literal(seeds.BUNDLE_DISPUTE_VERIFIER_PAGE_V2_SEED),
      variablePdaSeedNode('bundleEscrow', publicKeyTypeNode()),
      variablePdaSeedNode('pageIndex', numberTypeNode('u16')),
    ],
  }),
  pdaNode({
    name: 'bundleVerificationDisputeV2',
    seeds: [
      literal(seeds.BUNDLE_VERIFICATION_DISPUTE_V2_SEED),
      variablePdaSeedNode('bundleEscrow', publicKeyTypeNode()),
    ],
  }),
  pdaNode({
    name: 'bundleVerificationDisputeRound',
    seeds: [
      literal(seeds.BUNDLE_VERIFICATION_DISPUTE_V2_SEED),
      variablePdaSeedNode('bundleEscrow', publicKeyTypeNode()),
      variablePdaSeedNode('round', numberTypeNode('u32')),
    ],
  }),
  pdaNode({
    name: 'minerFluxBalance',
    seeds: [literal(seeds.MINER_FLUX_BALANCE_SEED), variablePdaSeedNode('miner', publicKeyTypeNode())],
  }),
  pdaNode({
    name: 'replayAnchorV1',
    seeds: [
      literal(seeds.REPLAY_ANCHOR_V1_SEED),
      variablePdaSeedNode('minerNode', publicKeyTypeNode()),
      variablePdaSeedNode('engine', fixedSizeTypeNode(bytesTypeNode(), 32)),
    ],
  }),
  pdaNode({
    name: 'replayClassRemovalV1',
    seeds: [
      literal(seeds.REPLAY_CLASS_REMOVAL_V1_SEED),
      variablePdaSeedNode('classId', fixedSizeTypeNode(bytesTypeNode(), 32)),
      variablePdaSeedNode('nodePubkey', publicKeyTypeNode()),
    ],
  }),
];
function seedName(seed) {
  if (seed.kind === 'constantPdaSeedNode') return seed.value.string;
  const name = snakeCase(seed.name);
  return seed.type.kind === 'numberTypeNode' ? name + '_' + seed.type.endian : name;
}

shank.metadata = {
  ...shank.metadata,
  dynamicAccounts: 'See idl/V2_INTERFACE.md',
  accountHeaders,
  pdas: pdas.map((pda) => ({
    name: pda.name,
    seeds: pda.seeds.map(seedName),
  })),
};

const nativeConstant = ([name, type, value]) => {
  if (type === 'publicKey') return constantNode(name, publicKeyTypeNode(), publicKeyValueNode(value));
  if (type === 'string') return constantNode(name, stringTypeNode('utf8'), stringValueNode(value));
  return constantNode(name, numberTypeNode(type), numberValueNode(value));
};

const source = createFromRoot(rootNodeFromAnchor(shank)).getRoot();
const accountPdas = Object.fromEntries(Object.entries(accountLayouts).map(([name, { pda }]) => [name, pda]));
const accounts = source.program.accounts.map((account) => {
  const { pda, header = [], size } = accountLayouts[account.name];
  if (account.size !== size) throw new Error(`${account.name}: IDL size ${account.size}, Rust size ${size}`);
  return accountNode({
    ...account,
    pda: pdaLinkNode(pda),
    discriminators: [
      ...header.map((byte, offset) =>
        constantDiscriminatorNode(constantValueNode(numberTypeNode('u8'), numberValueNode(byte)), offset)),
      sizeDiscriminatorNode(size),
    ],
  });
});

const pdaSeeds = (...entries) => entries.map(([name, value]) => pdaSeedValueNode(name, value));
const instructionsWithOmittedOptionals = new Set([
  'openPricedBundleEscrowV4',
  'claimFluxEarnings',
  'claimDisputeBond',
  'commitAuctionSettlementV2',
  'selectBundleVerifiersV2',
  'postBundleResultV2',
  'disputeBundleVerificationV2',
  'setConfigPolicyV2',
]);
// Alternate payloads can nest their ordinary arguments. Keep the ordinary builders flat.
const definedTypesByName = new Map(source.program.definedTypes.map((type) => [type.name, type.type]));
const argumentFields = new Map(source.program.definedTypes
  .map((type) => [type.name, type.type.fields]));
const NUMBER_SIZES = { u8: 1, i8: 1, u16: 2, i16: 2, u32: 4, i32: 4, u64: 8, i64: 8, u128: 16, i128: 16 };
function typeByteSize(node) {
  switch (node.kind) {
    case 'numberTypeNode':
      return NUMBER_SIZES[node.format];
    case 'publicKeyTypeNode':
      return 32;
    case 'fixedSizeTypeNode':
      return node.size;
    case 'arrayTypeNode':
      return node.count.value * typeByteSize(node.item);
    case 'structTypeNode':
      return node.fields.reduce((sum, field) => sum + typeByteSize(field.type), 0);
    case 'definedTypeLinkNode':
      return typeByteSize(definedTypesByName.get(node.name));
    default:
      throw new Error(`Unsupported fixed-size node ${node.kind}`);
  }
}

const fixedAddresses = {
  incinerator: '1nc1nerator11111111111111111111111111111111',
  voteProgram: 'Vote111111111111111111111111111111111111111',
  tokenProgram: 'TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb',
  instructionsSysvar: 'Sysvar1nstructions1111111111111111111111111',
};
const selectionAddresses = {
  auctionVerifiers: 'FhVPJKzKCFcx4miARcLoLc84jPLGxL6e7FaLv2QCFbzh',
  slotHashes: 'SysvarS1otHashes111111111111111111111111111',
};

function accountDefault(instruction, name) {
  if (Object.hasOwn(fixedAddresses, name)) return publicKeyValueNode(fixedAddresses[name]);
  if (instruction === 'selectBundleVerifiersV2' && Object.hasOwn(selectionAddresses, name)) {
    return publicKeyValueNode(selectionAddresses[name]);
  }
  if (name === 'configPolicy') return pdaValueNode('configPolicyV2');
  if (name === 'bundleEscrow' && [
    'openBundleEscrowV2', 'openBundleEscrowV4', 'openPricedBundleEscrowV4', 'openSmallBundleEscrowV4',
  ].includes(instruction)) {
    return pdaValueNode('bundleEscrowV2', pdaSeeds(
      ['payer', accountValueNode('payer')], ['bundleHash', argumentValueNode('bundleHash')],
      ['bundleVersion', argumentValueNode('bundleVersion')],
    ));
  }
  if (name === 'bundleVerifierPage' && ['initBundleVerifierPageV2', 'postBundlePricing'].includes(instruction)) {
    return pdaValueNode('bundleVerifierPageV2', pdaSeeds(
      ['bundleEscrow', accountValueNode('bundleEscrow')], ['pageIndex', argumentValueNode('pageIndex')],
    ));
  }
  if (name === 'bundleVerificationDispute' && [
    'disputeBundleVerificationV2', 'authorizeBundleDisputeEvidenceV4',
  ].includes(instruction)) {
    return pdaValueNode('bundleVerificationDisputeV2', pdaSeeds(['bundleEscrow', accountValueNode('bundleEscrow')]));
  }
  if (name === 'minerBalance' && instruction === 'withdrawFluxEarnings') {
    return pdaValueNode('minerFluxBalance', pdaSeeds(['miner', accountValueNode('miner')]));
  }
}

function instructionVariants(instruction) {
  const alternates = shank.metadata.alternateArguments[pascalCase(instruction.name)] ?? [];
  return [instruction.name, ...alternates.map((type) => camelCase(type.replace(/Args$/, '')))]
    .map((name) => buildInstruction(instruction, name, alternates.length > 0));
}

function buildInstruction(instruction, name, sharedTag) {
  const updated = { ...instruction, name };
  // Codama already inlines payloads that no other type references. For a shared
  // tag, keep only the discriminator and read the selected format's own fields.
  const fields = argumentFields.get(name + 'Args');
  if (name !== instruction.name && !fields) throw new Error(`Missing alternate payload for ${name}`);
  if (fields) {
    updated.arguments = [instruction.arguments[0], ...fields.map((field) => instructionArgumentNode(field))];
  }
  if (sharedTag) {
    const totalBytes = updated.arguments.reduce((sum, arg) => sum + typeByteSize(arg.type), 0);
    updated.discriminators = [...(instruction.discriminators ?? []), sizeDiscriminatorNode(totalBytes)];
  }
  const verifierClaim = name === 'claimVerifierLstakeV2';
  if (verifierClaim || name === 'sealBundlePricing') {
    updated.remainingAccounts = [instructionRemainingAccountsNode(argumentValueNode('bundleVerifierPages'), {
      isWritable: verifierClaim, isSigner: false, isOptional: verifierClaim,
    })];
  }
  if (instructionsWithOmittedOptionals.has(instruction.name)) updated.optionalAccountStrategy = 'omitted';

  updated.accounts = instruction.accounts.map((account) => {
    const resolved = { ...account };
    const defaultValue = accountDefault(name, account.name);
    if (defaultValue) resolved.defaultValue = defaultValue;
    const layout = account.name === 'minerBalance' ? 'minerFluxBalance' : accountPdas[account.name];
    if (layout) resolved.accountLink = accountLinkNode(layout);
    return resolved;
  });
  return updated;
}

const instructions = source.program.instructions.flatMap(instructionVariants);

const codama = {
  ...source,
  program: {
    ...source.program,
    name: 'ambientAuctionV2',
    docs: ['Auction program instructions and account layouts. See idl/V2_INTERFACE.md for program support and conditional accounts.'],
    accounts,
    instructions,
    pdas,
    constants: constants.map(nativeConstant),
  },
};

function adaptRustSource(rustSource) {
  // Codama indexes both required and optional fetch results by the requested address count.
  return rustSource
    .replaceAll(
      'let mut decoded_accounts:',
      'crate::check_account_count(addresses.len(), accounts.len())?;\n    let mut decoded_accounts:',
    )
    .replaceAll(
      'use solana_address::{address, Address};',
      'use solana_pubkey::{pubkey as address, Pubkey as Address};',
    )
    .replaceAll('use solana_address::Address;', 'use solana_pubkey::Pubkey as Address;')
    .replaceAll('solana_address::error::AddressError', 'solana_pubkey::PubkeyError')
    .replaceAll('solana_address::address!', 'solana_pubkey::pubkey!')
    .replaceAll('solana_address::Address', 'solana_pubkey::Pubkey')
    .replaceAll('use solana_address;', 'use solana_pubkey;');
}

function formatRustSource(relPath, rustSource) {
  const formatted = spawnSync('rustfmt', ['--edition', '2024'], {
    input: rustSource,
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
  });
  if (formatted.status !== 0) {
    throw new Error(`rustfmt failed for ${relPath}: ${formatted.stderr ?? ''}`);
  }
  return formatted.stdout;
}

function collectFiles(directory) {
  if (!existsSync(directory)) return [];
  const results = [];
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const full = join(directory, entry.name);
    if (entry.isDirectory()) {
      results.push(...collectFiles(full));
    } else {
      results.push(full);
    }
  }
  return results;
}

const codamaJson = `${JSON.stringify(codama, null, 2)}\n`;
const codamaTmpPath = join(temporary, 'codama.json');
const pythonTmpDir = join(temporary, 'python');
writeFileSync(codamaTmpPath, codamaJson);
const generatedPython = spawnSync(
  'python3',
  [join(root, 'tools', 'idl', 'miner_python.py'), '--idl', codamaTmpPath, '--out-dir', pythonTmpDir],
  { cwd: root, stdio: 'inherit' },
);
if (generatedPython.status !== 0) {
  rmSync(temporary, { recursive: true, force: true });
  process.exit(generatedPython.status ?? 1);
}

const outputs = new Map([
  [join(outputRoot, 'idl', 'ambient_auction_v2.json'), `${JSON.stringify(shank, null, 2)}\n`],
  [join(outputRoot, 'codama', 'ambient_auction_v2.json'), codamaJson],
  [join(outputRoot, 'idl', 'REFERENCE.md'), renderReference(shank, codama)],
  [
    join(outputRoot, 'python', 'src', 'ambient_auction_miner_idl', '__init__.py'),
    readFileSync(join(pythonTmpDir, '__init__.py'), 'utf8'),
  ],
]);

const generatedRustDir = join(outputRoot, 'crates', 'client', 'src', 'generated');
const rustRenderMap = createFromRoot(codama).accept(getRenderMapVisitor({ anchorTraits: false }));
for (const [relPath, fragment] of rustRenderMap.entries()) {
  if (!fragment) continue;
  const rawRust = typeof fragment === 'string' ? fragment : fragment.content;
  const formattedRust = formatRustSource(relPath, adaptRustSource(rawRust));
  outputs.set(join(generatedRustDir, relPath), formattedRust);
}

if (check) {
  for (const existingPath of collectFiles(generatedRustDir)) {
    if (!outputs.has(existingPath)) {
      console.error(`${existingPath} is an unexpected generated file; run pnpm idl`);
      process.exitCode = 1;
    }
  }
} else if (existsSync(generatedRustDir)) {
  rmSync(generatedRustDir, { recursive: true, force: true });
}

for (const [path, contents] of outputs) {
  if (check) {
    if (!existsSync(path) || readFileSync(path, 'utf8') !== contents) {
      console.error(`${path} is stale; run pnpm idl`);
      process.exitCode = 1;
    }
  } else {
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, contents);
  }
}

rmSync(temporary, { recursive: true, force: true });
