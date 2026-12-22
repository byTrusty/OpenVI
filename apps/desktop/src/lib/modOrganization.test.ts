import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  emptyOrganization,
  groupedMods,
  modTitle,
  moveMod,
  organizationKey,
  readOrganization,
} from './modOrganization.ts';
import type { ModEntry } from './mods';
const entry = (id: string, name = `${id}.zdr`): ModEntry => ({
  id,
  name,
  kind: 'asset',
  detail: '',
  enabled: true,
  size: 10,
});
test('saved organization survives reload while keeping native import identity intact', () => {
  const native = entry('warehouse', 'ky_41_str_slod_children.zdd');
  const original = JSON.stringify(native);
  const saved = readOrganization(
    JSON.stringify({
      groups: [{ id: 'marina', title: 'Marina Warehouse' }],
      items: { warehouse: { group: 'marina', title: 'Distant warehouse' } },
      order: ['warehouse'],
      sort: 'manual',
    }),
  );
  const groups = groupedMods([native, entry('buffalo')], saved, {}, 'Marina');
  assert.equal(groups[0]?.entries[0], native);
  assert.equal(modTitle(native, saved), 'Distant warehouse');
  assert.equal(JSON.stringify(native), original);
  assert.equal(groupedMods([native], readOrganization(JSON.stringify(saved)), {}, '')[0]?.entries.length, 1);
});
test('malformed saved data and removed groups leave imports visible in Ungrouped', () => {
  assert.deepEqual(readOrganization('{broken'), emptyOrganization());
  const value = readOrganization(
    JSON.stringify({
      groups: [null, { id: 'one', title: 'One' }, { id: 'one', title: 'Duplicate' }],
      items: { a: { group: 'missing' } },
      order: ['a', 'a', 2],
    }),
  );
  assert.equal(value.groups.length, 1);
  assert.deepEqual(value.order, ['a']);
  assert.deepEqual(
    groupedMods([entry('a'), entry('new')], value, {}, '')
      .at(-1)
      ?.entries.map((e) => e.id),
    ['a', 'new'],
  );
});
test('manual movement stays within the group and natural sorting can be restored', () => {
  const entries = [entry('model10'), entry('model2')];
  let value = emptyOrganization();
  const sorted = groupedMods(entries, value, {}, '')[0]!.entries;
  assert.deepEqual(
    sorted.map((e) => e.id),
    ['model2', 'model10'],
  );
  value = moveMod(value, sorted, 'model10', -1);
  assert.deepEqual(
    groupedMods(entries, value, {}, '')[0]!.entries.map((e) => e.id),
    ['model10', 'model2'],
  );
  assert.equal(moveMod(value, entries, 'model10', -1), value);
  assert.deepEqual(
    groupedMods(entries, { ...value, sort: 'name' }, {}, '')[0]!.entries.map((e) => e.id),
    ['model2', 'model10'],
  );
});
test('organization is scoped to the game and runtime without depending on path case', () => {
  assert.equal(organizationKey('C:/Game', 'C:/Runner'), organizationKey('c:/game', 'c:/runner'));
  assert.notEqual(organizationKey('C:/Game', 'C:/Runner'), organizationKey('D:/Game', 'C:/Runner'));
});
