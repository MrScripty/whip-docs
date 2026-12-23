import assert from 'node:assert/strict';
import test from 'node:test';

import { node } from './samples.ts';
import { plain, reached } from './words.ts';

test('an agent is quoted without the marks of its markup', () => {
  assert.equal(plain('## Done\nChanged `priceOf` so it costs **5**, not 2 * 3 * 4:\n\n```ts\nreturn 5;\n```'), 'Done\nChanged priceOf so it costs 5, not 2 * 3 * 4.');
  assert.equal(plain('Cut off here:\n```ts\nreturn'), 'Cut off here.');
  assert.equal(plain('See:\n```\na\n```\nand run it.'), 'See:\n\nand run it.');
});

test('arriving at a part can be said in one sentence', () => {
  const total = node(3, 1, 'function', 'src/a.ts#Cart.total');
  assert.equal(reached(total, { inside: '', used: 1, relies: 3, notes: 0 }), 'total, function in src/a.ts in Cart, used by 1 part, 3 parts it relies on');
  assert.equal(reached({ ...node(1, 0, 'file', 'src/a.ts'), change: 'modified' }, { inside: '2 functions', used: 2, relies: 0, notes: 1 }), 'a.ts, file in src, changed, has 2 functions, 2 parts use it, 1 note');
});
