import assert from 'node:assert/strict';
import test from 'node:test';

import { edge, node, project } from '../project/samples.ts';
import { Web } from './web.ts';

const sample = project(
  [node(0, null, 'directory', ''), node(1, 0, 'file', 'a.ts'), node(2, 0, 'file', 'b.ts'), node(3, 1, 'function', 'a.ts#one'), node(4, 1, 'function', 'a.ts#two'), node(5, 2, 'type', 'b.ts#T'), node(6, 5, 'data', 'b.ts#T.x'), node(7, 2, 'function', 'b.ts#go')],
  [edge(3, 4), edge(3, 6, 'read'), edge(4, 6, 'write'), edge(7, 3), { ...edge(4, 7), exact: false }],
);
const web = new Web(sample);
const seen = (...ids: number[]) => new Map(ids.map((id) => [id, true]));
const told = (ids: number[], selected: number | null = null, coarse = false) =>
  web.gather(seen(...ids), selected, coarse, 50).map((b) => `${b.from}>${b.to} ${b.kind}x${b.count} ${b.side}${b.exact ? '' : '?'}`).sort();

test('relations are joined at the deepest parts in view, under what tells most', () => {
  assert.deepEqual(told([1, 2]), ['1>2 writex3 rest', '2>1 callx1 rest']);
  assert.deepEqual(told([1, 2, 3, 4]), ['2>3 callx1 rest', '3>2 readx1 rest', '3>4 callx1 rest', '4>2 writex2 rest']);
});

test('a selection keeps the kinds apart and says which way they go', () => {
  assert.deepEqual(told([1, 2, 3, 4, 5, 6, 7], 3), ['3>4 callx1 relies', '3>5 readx1 relies', '7>3 callx1 used']);
  assert.deepEqual(told([1, 2, 3, 4, 5, 6, 7], 1, true), ['1>2 writex3 relies', '2>1 callx1 used', '3>4 callx1 own']);
});

test('what is out of view has no thread', () => {
  assert.deepEqual(told([1, 3, 4]), ['3>4 callx1 rest']);
});

test('what a selection is connected to is known even when it is out of view', () => {
  assert.deepEqual(told([0, 1, 3], 3), ['3>4 callx1 relies', '3>5 readx1 relies', '7>3 callx1 used']);
});
