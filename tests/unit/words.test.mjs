import assert from 'node:assert/strict';
import { test } from 'node:test';
import { localDay } from '../../src/words.js';

test('the date in a new name is the one on the calendar of the person', () => {
  assert.equal(localDay(new Date(2026, 11, 24, 23, 30)), '2026-12-24');
  assert.equal(localDay(new Date(2027, 0, 5, 0, 5)), '2027-01-05');
});
