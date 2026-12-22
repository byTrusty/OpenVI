import assert from 'node:assert/strict';
import { test } from 'node:test';
import { setImmediate } from 'node:timers/promises';

import * as THREE from 'three';

import { WorldModels } from './worldModels.ts';

function emptyModels(keys: number[]): ArrayBuffer {
  const buffer = new ArrayBuffer(keys.length * 16);
  const view = new DataView(buffer);
  keys.forEach((key, i) => view.setFloat64(i * 16, key, true));
  return buffer;
}

function fixture() {
  const pending: { keys: number[]; finish: () => void }[] = [];
  const models = new WorldModels({} as THREE.WebGLRenderer, {
    models(keys) {
      return new Promise((resolve) => pending.push({ keys, finish: () => resolve(emptyModels(keys)) }));
    },
    textures: async () => new ArrayBuffer(0),
  });
  return { models, pending };
}

test('each model is delivered independently and completed requests immediately refill a free slot', async () => {
  const { models, pending } = fixture();
  for (let key = 19; key >= 0; key--) models.want(key, key, false);
  models.pump();
  assert.equal(pending.length, 4);
  assert.deepEqual(
    pending.map((p) => p.keys),
    [[0], [1], [2], [3]],
  );
  pending[0]?.finish();
  await setImmediate();
  assert.equal(models.counts.waiting, 19);
  assert.deepEqual(pending[4]?.keys, [4]);
  models.dispose();
  for (const request of pending) request.finish();
  await setImmediate();
});

test('ground/LOD fallback and local detail both progress while a large prop queue is pending', async () => {
  const { models, pending } = fixture();
  for (let key = 0; key < 100; key++) models.want(key, key, false);
  models.want(1000, 500, true, true);
  models.want(1001, 600, true, true);
  models.pump();
  assert.deepEqual(
    pending.map((p) => p.keys),
    [[1000], [0], [1001], [1]],
  );
  models.dispose();
  for (const request of pending) request.finish();
  await setImmediate();
});

test('hidden and disposed worlds do not start more requests when in-flight work completes', async () => {
  const { models, pending } = fixture();
  for (let key = 0; key < 30; key++) models.want(key, key, false);
  models.pump();
  models.setActive(false);
  for (const request of pending) request.finish();
  await setImmediate();
  models.pump();
  assert.equal(pending.length, 4);
  models.setActive(true);
  assert.equal(pending.length, 8);
  models.dispose();
  for (const request of pending) request.finish();
  await setImmediate();
  models.pump();
  assert.equal(pending.length, 8);
  assert.equal(models.get(0), undefined);
});

test('repeated placements of the same asset require only one decode request', async () => {
  const { models, pending } = fixture();
  for (let placement = 0; placement < 2000; placement++) models.want(42, placement, false);
  models.pump();
  assert.deepEqual(
    pending.map((p) => p.keys),
    [[42]],
  );
  pending[0]?.finish();
  await setImmediate();
  models.want(42, 0, false);
  models.pump();
  assert.equal(pending.length, 1);
  models.dispose();
});

test('mod refresh keeps unrelated models and late original responses cannot overwrite a new request', async () => {
  const { models, pending } = fixture();
  models.want(42, 0, false);
  models.want(43, 1, false);
  models.pump();
  const untouched = models.get(43);
  models.invalidate([42]);
  models.want(42, 0, false);
  models.pump();
  const replacement = models.get(42);
  assert.equal(pending.length, 3);
  pending[0]?.finish();
  await setImmediate();
  assert.equal(models.get(42), replacement);
  assert.equal(replacement?.state, 'loading');
  assert.equal(models.get(43), untouched);
  pending[2]?.finish();
  await setImmediate();
  assert.equal(replacement?.state, 'missing');
  pending[1]?.finish();
  await setImmediate();
  models.dispose();
});
