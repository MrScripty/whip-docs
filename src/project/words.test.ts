import assert from 'node:assert/strict';
import test from 'node:test';

import type { Step } from '../wire/Step.ts';
import { node } from './samples.ts';
import { plain, reached, stops, written } from './words.ts';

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

test('a stop of a value names it, and what it is made from', () => {
  assert.equal(written({ kind: 'parameter', name: 'sku', text: 'sku' }), 'sku');
  assert.equal(written({ kind: 'local', name: 'item', text: 'kind' }), 'item = kind');
  assert.equal(written({ kind: 'call', name: 'totalOf', text: '{ sku: kind,\n  amount: 2 }' }), 'totalOf({ sku: kind, amount: 2 })');
  assert.equal(written({ kind: 'value', name: "'tea'", text: '' }), "'tea'");
});

test('what happens to a value twice in one place is told once', () => {
  const step = (within: string, name: string, hops: number) => ({ id: hops, within, kind: 'value', name, text: '', hops, exact: true, file: 'a.ts', line: 1 }) as unknown as Step;
  const told = stops([step('a', 'x', 3), step('a', 'y', 3), step('a', 'x', 2), step('b', 'x', 1), step('a', 'x', 0)]);
  assert.deepEqual(told.map(({ within, steps }) => [within, ...steps.map(({ name, hops }) => name + hops)]), [['a', 'x2', 'y3'], ['b', 'x1'], ['a', 'x0']]);
});
