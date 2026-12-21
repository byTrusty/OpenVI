import assert from 'node:assert/strict';
import { test } from 'node:test';

import * as THREE from 'three';

import { applyNativeNormalConvention } from './nativeMaterials.ts';

function material(): THREE.MeshStandardMaterial {
  const result = new THREE.MeshStandardMaterial({ normalMap: new THREE.Texture() });
  result.userData = { shader_name_hash: '379efcef', textures: [] };
  return result;
}

test('native tangent normals invert only Y and shared materials are corrected once', () => {
  const own = material();
  own.normalScale.set(0.6, 0.4);
  const texture = own.normalMap;
  const root = new THREE.Group();
  root.add(new THREE.Mesh(undefined, own), new THREE.Mesh(undefined, [own, own]));
  applyNativeNormalConvention(root, 'sixng-extractor');
  applyNativeNormalConvention(root, 'sixng-extractor');
  assert.deepEqual(own.normalScale.toArray(), [0.6, -0.4]);
  assert.equal(own.normalMap, texture);
  assert.equal(texture?.colorSpace, THREE.NoColorSpace);
  own.dispose();
  texture?.dispose();
});

test('normal convention composes with the loader adjustment for absent tangents', () => {
  const withTangents = material();
  const withoutTangents = material();
  withoutTangents.normalScale.y = -1;
  const root = new THREE.Group();
  root.add(new THREE.Mesh(undefined, [withTangents, withoutTangents]));
  applyNativeNormalConvention(root, 'sixng-extractor');
  assert.equal(withTangents.normalScale.y, -1);
  assert.equal(withoutTangents.normalScale.y, 1);
  // A native +Y sample becomes glTF -Y; flat samples and vector length are unchanged.
  const sample = new THREE.Vector3(0.2, 0.4, Math.sqrt(0.8));
  const converted = sample.clone().multiply(new THREE.Vector3(1, withTangents.normalScale.y, 1));
  assert.equal(converted.y, -sample.y);
  assert.equal(converted.x, sample.x);
  assert.equal(converted.z, sample.z);
  assert.equal(converted.lengthSq(), sample.lengthSq());
  withTangents.normalMap?.dispose();
  withoutTangents.normalMap?.dispose();
  withTangents.dispose();
  withoutTangents.dispose();
});

test('regular GLBs and materials without native metadata keep their normal convention', () => {
  for (const generator of [undefined, 'Blender 5.2.3', 'other']) {
    const own = material();
    applyNativeNormalConvention(new THREE.Mesh(undefined, own), generator);
    assert.deepEqual(own.normalScale.toArray(), [1, 1]);
    own.normalMap?.dispose();
    own.dispose();
  }
  const own = material();
  own.userData = {};
  applyNativeNormalConvention(new THREE.Mesh(undefined, own), 'sixng-extractor');
  assert.deepEqual(own.normalScale.toArray(), [1, 1]);
  own.normalMap?.dispose();
  own.dispose();
});

test('object-space normals and missing normal maps are not changed', () => {
  const objectSpace = material();
  objectSpace.normalMapType = THREE.ObjectSpaceNormalMap;
  const absent = material();
  absent.normalMap?.dispose();
  absent.normalMap = null;
  const root = new THREE.Group();
  root.add(new THREE.Mesh(undefined, [objectSpace, absent]));
  applyNativeNormalConvention(root, 'sixng-extractor');
  assert.deepEqual(objectSpace.normalScale.toArray(), [1, 1]);
  assert.deepEqual(absent.normalScale.toArray(), [1, 1]);
  objectSpace.normalMap?.dispose();
  objectSpace.dispose();
  absent.dispose();
});
