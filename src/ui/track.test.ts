import assert from 'node:assert/strict';
import test from 'node:test';

import type { Moment } from '../wire/Moment.ts';
import { indexOf, track } from './track.ts';

const moments = (count: number): Moment[] =>
  Array.from({ length: count }, (_, n) => ({ commit: `c${count - n}`, at: (count - n) * 86_400_000, subject: '', files: n % 7 }));

test('a short history stands beside the present, a long one fills the space', () => {
  const short = track(moments(4), 800);
  assert.deepEqual(short.ticks.map(({ x }) => x), [736, 752, 768, 784]);
  assert.equal(short.at(4), 800);
  const long = track(moments(3000), 800);
  assert.ok(long.ticks.length <= 268);
  assert.equal(long.ticks.flatMap(({ commits }) => commits).length, 3000);
  assert.equal(long.ticks[0]?.commits[0], 'c1');
});

test('dates never run into each other', () => {
  const { dates } = track(moments(2500), 700);
  assert.ok(dates.length > 1);
  for (const [at, date] of dates.entries()) assert.ok(date.x - (dates[at - 1]?.x ?? -Infinity) > 40);
});

test('a time is found between the commits around it', () => {
  const some = moments(5);
  assert.equal(indexOf(some, 0), 0);
  assert.equal(indexOf(some, 2.5 * 86_400_000), 2);
  assert.equal(indexOf(some, 99 * 86_400_000), 5);
});
