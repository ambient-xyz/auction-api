import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const { findReplayAnchorV1Pda, getReplayAnchorV1Decoder } = createRequire(import.meta.url)(process.argv[2]);
const minerNode = '5bV6jUfhDHCQVA1WfKBUnXUsboJgoKgkzkKcxr3joew5';
const engine = new Uint8Array(32).fill(0x33);
const programAddress = '29d2S7vB453rNYFdR5Ycwt7y9haRT5fwVwL9zTmBhfV2';

assert.deepEqual(await findReplayAnchorV1Pda({ minerNode, engine }),
  ['EZgUZ9UmHJo1MzABTrL3DSPvXiJ1HSbD7eNF6MP5kKYK', 255]);
assert.deepEqual(await findReplayAnchorV1Pda({ minerNode, engine }, { programAddress }),
  ['4g1qE7oEPdvy5aJAiRCn7nCztj3dhevw8QKdmP5RD8DA', 255]);

const data = new Uint8Array(480);
data.set([11, 1]);
data.fill(0x44, 8, 40);
data.set(engine, 40);
data[80] = 1;
data[96] = 5;
data[104] = 105;
const anchor = getReplayAnchorV1Decoder().decode(data);
assert.equal(anchor.minerNode, minerNode);
assert.equal(anchor.anchorCount, 1n);
assert.equal(anchor.recent[0].spanId, 5n);
assert.equal(anchor.recent[0].slot, 105n);
