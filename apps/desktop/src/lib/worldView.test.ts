import assert from 'node:assert/strict';
import { test } from 'node:test';

import { createWorldViews } from './worldView.ts';

test('camera resumes position and orientation within one session, separated by game folder', () => {
  const memory = createWorldViews();
  const start = memory.lastView('game');
  const view = { x: 100, y: 200, z: 30, yaw: 1.2, pitch: -0.4 };
  memory.keepLastView('game', view);
  view.x = 900;
  assert.equal(memory.lastView('game').x, 100);
  assert.equal(memory.lastView('game').yaw, 1.2);
  assert.deepEqual(memory.lastView('another-game'), start);
  assert.deepEqual(createWorldViews().lastView('game'), start);
  const read = memory.lastView('game');
  read.x = 777;
  assert.equal(memory.lastView('game').x, 100);
});
test('invalid camera coordinates do not replace a saved view', () => {
  const memory = createWorldViews();
  const start = memory.lastView('game');
  memory.keepLastView('game', { x: NaN, y: 2 });
  assert.deepEqual(memory.lastView('game'), start);
});
