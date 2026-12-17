const assert = require('node:assert/strict');
const client = require(process.argv[2]);
const { getSelectBundleVerifiersV2Instruction } = client;

for (const [tag, name, length] of [
  [14, 'PostBundleResultV2', 817], [14, 'PostBundleResultV3', 865],
  [19, 'InitConfigPolicyV2', 617], [19, 'InitConfigPolicySmallV3', 585],
  [20, 'SetConfigPolicyV2', 193], [20, 'SetConfigPolicySmallV3', 161],
  [22, 'DisputeBundleVerificationV2', 9], [22, 'DisputeBundleVerificationV2Round', 13],
  [31, 'PostBundlePricing', 297], [31, 'PostFluxBundlePricing', 329],
]) {
  const data = new Uint8Array(length);
  data[0] = tag;
  data[length - 1] = 1;
  assert.equal(client.identifyAmbientAuctionV2Instruction(data), client.AmbientAuctionV2Instruction[name], name);
  const args = client[`get${name}InstructionDataDecoder`]().decode(data);
  if (name === 'DisputeBundleVerificationV2Round') assert.equal(args.round, 1 << 24);
  assert.deepEqual(client[`get${name}InstructionDataEncoder`]().encode(args), data, name);
  assert.throws(() => client.identifyAmbientAuctionV2Instruction(data.slice(0, -1)), name);
}

for (const [name, length] of [['BundleEscrowV4Original', 656], ['BundleEscrowV4', 672]]) {
  const data = new Uint8Array(length);
  data.set([8, 4]);
  data.set([2, 0, 4, 3, 2, 1], 570);
  const { lifecycle } = client[`get${name}Decoder`]().decode(data);
  assert.deepEqual(lifecycle.disputeRoundBytes, data.slice(570, 576));
}

const escrow = '11111111111111111111111111111112';
const dispute = '11111111111111111111111111111113';
const refund = '11111111111111111111111111111114';
const fixed = [escrow, 'FhVPJKzKCFcx4miARcLoLc84jPLGxL6e7FaLv2QCFbzh', 'SysvarS1otHashes111111111111111111111111111'];

for (const [optional, tail] of [
  [{}, []],
  [{ selectionAccount: dispute }, [dispute]],
  [{ selectionAccount: dispute, bondRefundRecipient: refund }, [dispute, refund]],
]) {
  const ix = getSelectBundleVerifiersV2Instruction({ bundleEscrow: escrow, ...optional });
  assert.deepEqual(ix.accounts.map(account => account.address), [...fixed, ...tail]);
  assert.deepEqual(Array.from(ix.data), [23]);
}
