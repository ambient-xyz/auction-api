import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const { findReplayClassRemovalV1Pda, getReplayClassRemovalV1Decoder } = createRequire(import.meta.url)(process.argv[2]);

const classId = new Uint8Array(32).fill(0x33);
const nodePubkey = '5bV6jUfhDHCQVA1WfKBUnXUsboJgoKgkzkKcxr3joew5';
const programAddress = '29d2S7vB453rNYFdR5Ycwt7y9haRT5fwVwL9zTmBhfV2';
assert.deepEqual(await findReplayClassRemovalV1Pda({ classId, nodePubkey }, { programAddress }),
  ['G7Md8n8nKmmzi19vqWzWvybNYHGLiWQd41Ra5u4hAYi9', 255]);
assert.deepEqual(await findReplayClassRemovalV1Pda({ classId, nodePubkey }),
  ['5g5cyUUgAXdtKzYGMPETWJQBshJAE5Xu4RbejkNyEtq9', 255]);

const bytes = Uint8Array.of(14, 1, 0, 0, 0, 0, 0, 0, 8, 7, 6, 5, 4, 3, 2, 1);
assert.equal(getReplayClassRemovalV1Decoder().decode(bytes).removalSeq, 0x0102030405060708n);
