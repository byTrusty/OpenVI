import assert from 'node:assert/strict';
import { test } from 'node:test';

import { frameLoop } from './frameLoop.ts';

function scheduler() {
  let next = 0;
  const queued = new Map<number, FrameRequestCallback>();
  return {
    queued,
    request(callback: FrameRequestCallback) {
      queued.set(++next, callback);
      return next;
    },
    cancel(id: number) {
      queued.delete(id);
    },
    fire(now: number) {
      const entry = [...queued][0];
      assert.ok(entry);
      const [id, callback] = entry;
      queued.delete(id);
      callback(now);
    },
  };
}

test('hidden scenes stop drawing and resume with one loop and the same loaded state', () => {
  const frames = scheduler();
  const loaded = { meshes: ['warehouse'], textures: ['sign'], camera: [100, 200, 30] };
  const rendered: object[] = [];
  const loop = frameLoop(() => rendered.push(loaded), frames.request, frames.cancel);
  assert.equal(frames.queued.size, 0);
  loop.setActive(true);
  loop.setActive(true);
  assert.equal(frames.queued.size, 1);
  frames.fire(10);
  assert.equal(frames.queued.size, 1);
  loop.setActive(false);
  assert.equal(frames.queued.size, 0);
  assert.equal(rendered.length, 1);
  loop.setActive(true);
  frames.fire(10000);
  assert.equal(rendered.length, 2);
  assert.equal(rendered[0], rendered[1]);
  assert.deepEqual(loaded.camera, [100, 200, 30]);
  loop.dispose();
  assert.equal(frames.queued.size, 0);
});

test('a cancelled frame cannot restart a hidden or disposed scene', () => {
  const frames = scheduler();
  let draws = 0;
  const loop = frameLoop(() => draws++, frames.request, frames.cancel);
  loop.setActive(true);
  const late = [...frames.queued.values()][0];
  assert.ok(late);
  loop.setActive(false);
  late(20);
  assert.equal(draws, 0);
  assert.equal(frames.queued.size, 0);
  loop.setActive(true);
  // A callback from before suspension must not interfere with the resumed loop.
  late(30);
  assert.equal(draws, 0);
  assert.equal(frames.queued.size, 1);
  frames.fire(40);
  assert.equal(draws, 1);
  const pending = [...frames.queued.values()][0];
  assert.ok(pending);
  loop.dispose();
  loop.setActive(true);
  pending(50);
  assert.equal(draws, 1);
  assert.equal(frames.queued.size, 0);
});

test('pausing during drawing leaves no background animation scheduled', () => {
  const frames = scheduler();
  const loop = frameLoop(() => loop.setActive(false), frames.request, frames.cancel);
  loop.setActive(true);
  frames.fire(10);
  assert.equal(frames.queued.size, 0);
  loop.dispose();
});
