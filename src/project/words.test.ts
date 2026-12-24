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

test('a value formed in two places is not told as one chain', () => {
  const step = (within: string, name: string, hops: number) => ({ within, kind: 'value', name, text: '', hops, exact: true }) as unknown as Step;
  const steps = [step('end', 'x', 0), step('middle', 'x', 1), step('one', 'a', 2), step('one', 'a', 3), step('two', 'b', 2)];
  const told = stops({ steps, links: [[1, 0], [2, 1], [3, 2], [4, 1]] }, 'origin');
  assert.deepEqual(told.map(({ within, steps, joined, others }) => [within, steps.map(({ name, hops }) => name + hops).join(), joined, others]), [
    ['one', 'a2', false, ['middle']],
    ['two', 'b2', true, []],
    ['middle', 'x1', true, []],
    ['end', 'x0', false, []],
  ]);
});

test('steps that only happen in between are kept apart', () => {
  const step = (within: string, name: string, hops: number) => ({ within, kind: 'local', name, text: '', hops, exact: true }) as unknown as Step;
  const steps = [step('end', 'x', 0), step('make', 'out', 1), step('make', 'i', 2), step('make', 'size', 3), step('make', 'given', 4), step('start', 'a', 5)];
  const links: [number, number][] = [[1, 0], [2, 1], [3, 2], [4, 3], [5, 4]];
  assert.deepEqual(stops({ steps, links }, 'origin').map(({ main, steps }) => [main.map(({ name }) => name).join(), steps.length]), [['a', 1], ['given,out', 4], ['x', 1]]);
});
