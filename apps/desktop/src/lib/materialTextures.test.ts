import assert from 'node:assert/strict';
import { test } from 'node:test';

import { uniqueMaterialTextures } from './materialTextures.ts';
import type { TextureSlot } from './model.ts';
const slot: TextureSlot = {
  slot: 'diffusetex',
  textureHash: 'ABC',
  role: 'colour',
  status: 'not in any ttpf store',
  file: null,
  width: 64,
  height: 64,
  format: 'BC1_UNORM_SRGB',
};
test('sidebar deduplicates shared hashes and retains a resolved thumbnail', () => {
  const images = uniqueMaterialTextures([
    {
      index: 0,
      shader: 'test',
      class: null,
      textures: [slot, { ...slot, slot: 'diffusetex2', textureHash: 'abc', file: 'image.png', status: 'ok' }],
    },
  ]);
  assert.equal(images.length, 1);
  assert.equal(images[0]?.references, 2);
  assert.equal(images[0]?.file, 'image.png');
  assert.equal(slot.file, null);
});
test('unknown slots are not collapsed into an invented shared texture', () => {
  assert.equal(
    uniqueMaterialTextures([{ index: 0, shader: 'test', class: null, textures: [{ ...slot, textureHash: null }] }])
      .length,
    0,
  );
});
