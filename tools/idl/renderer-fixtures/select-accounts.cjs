const assert = require('node:assert/strict');
const { getSelectBundleVerifiersV2Instruction } = require(process.argv[2]);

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
