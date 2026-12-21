import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Entry } from './fs.ts';
import { mergeModelMembers } from './memberSearch.ts';
const entry: Entry = {
  name: 'synthetic_group',
  path: 'levels.rpf#1234',
  kind: 'resource',
  size: 10,
  items: null,
  offset: 0x1234,
  typeName: 'Drawable',
};
test('base searches include distinct member rows while preserving physical container paths', () => {
  const rows = mergeModelMembers(
    [entry],
    [
      { entry: { ...entry, name: 'synthetic_building_lod' }, member: 'synthetic_building_lod', container: entry.name },
      { entry: { ...entry, name: 'synthetic_wall_lod' }, member: 'synthetic_wall_lod', container: entry.name },
    ],
  );
  assert.equal(rows.length, 3);
  assert.equal(new Set(rows.map((row) => row.path)).size, 3);
  assert.equal(rows[1]?.resourcePath, entry.path);
  assert.equal(rows[1]?.offset, 0x1234);
  assert.equal(rows[1]?.modelMember, 'synthetic_building_lod');
  assert.equal(entry.resourcePath, undefined);
});
