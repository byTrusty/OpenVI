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

test('small near-first responses make progress while another model request remains slow', async () => {
  const { models, pending } = fixture();
  for (let key = 19; key >= 0; key--) models.want(key, key, false);
  models.pump();
  assert.equal(pending.length, 2);
  assert.deepEqual(pending[0]?.keys, [0, 1, 2, 3, 4, 5, 6, 7]);
  assert.deepEqual(pending[1]?.keys, [8, 9, 10, 11, 12, 13, 14, 15]);
  assert.equal(models.counts.waiting, 20);
  pending[0]?.finish();
  await setImmediate();
  assert.equal(models.counts.waiting, 12);
  models.pump();
  assert.deepEqual(pending[2]?.keys, [16, 17, 18, 19]);
  pending[1]?.finish();
  pending[2]?.finish();
  await setImmediate();
  assert.equal(models.counts.waiting, 0);
  models.dispose();
});

test('leaving the world cancels remaining queued work without starting more requests', async () => {
  const { models, pending } = fixture();
  for (let key = 0; key < 30; key++) models.want(key, key, false);
  models.pump();
  assert.equal(pending.length, 2);
  models.dispose();
  for (const request of pending) request.finish();
  await setImmediate();
  models.pump();
  assert.equal(pending.length, 2);
  assert.equal(models.get(0), undefined);
});
