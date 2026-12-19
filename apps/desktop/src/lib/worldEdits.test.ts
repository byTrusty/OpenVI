import assert from 'node:assert/strict';
import test from 'node:test';

import { InspectionEdits } from './worldEdits.ts';

const original = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 10, 20, 30, 1];

test('inspection changes keep the original placement across repeated moves and reset independently', () => {
  const edits = new InspectionEdits<string>();
  const moved = [...original];
  moved[12] = 100;
  assert.equal(edits.set(1, original, moved, 'building'), true);
  const rotatedAndScaled = [0, 2, 0, 0, -3, 0, 0, 0, 0, 0, 4, 0, 50, 60, 70, 1];
  edits.set(1, moved, rotatedAndScaled, 'building');
  edits.set(2, original, moved, 'prop');
  moved[12] = 999;
  assert.deepEqual(edits.get(1)?.matrix, rotatedAndScaled);
  assert.deepEqual(edits.reset(1), original);
  assert.equal(edits.size, 1);
  assert.equal(edits.get(2)?.matrix[12], 100);
});

test('hidden objects can be restored and a new world session has no overrides', () => {
  const edits = new InspectionEdits<string>();
  edits.set(1, original, original, 'building');
  edits.hide(1);
  assert.equal(edits.get(1)?.hidden, true);
  assert.deepEqual(edits.reset(1), original);
  edits.set(2, original, original, 'prop');
  edits.clear();
  assert.equal(edits.size, 0);
  assert.equal(new InspectionEdits<string>().size, 0);
  assert.equal(edits.set(3, original, [NaN], 'bad'), false);
});
