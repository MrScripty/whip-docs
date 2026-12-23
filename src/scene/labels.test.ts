import assert from 'node:assert/strict';
import test from 'node:test';

import { wrap } from './labels.ts';

const measure = (text: string) => text.length;

test('words are broken between words and end openly when they do not fit', () => {
  assert.deepEqual(wrap('never round a price up', 11, 4, measure), ['never round', 'a price up']);
  assert.deepEqual(wrap('one two three four', 5, 2, measure), ['one', 'two …']);
  assert.deepEqual(wrap('unbreakable', 4, 2, measure), ['unbreakable']);
});
