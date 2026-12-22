import assert from 'node:assert/strict';
import { test } from 'node:test';

import { modsListings, modsPath, modFileId, isModsPath } from './modExplorer.ts';
import { emptyOrganization, withPackGroups, groupedMods } from './modOrganization.ts';
import type { ModEntry } from './mods';
const entry = (id: string): ModEntry => ({
  id,
  name: `${id}.zdr`,
  relative: `mods/stream/openvi/${id}.zdr`,
  kind: 'asset',
  enabled: true,
  detail: '',
  size: 32,
});
test('Mods directory exposes groups and ungrouped imports with native filenames, independent of edit state', () => {
  const entries = [entry('hd'), entry('lod'), entry('car')];
  const organization = emptyOrganization();
  organization.groups.push({ id: 'marina', title: 'Marina Warehouse' });
  organization.items.hd = { group: 'marina', title: 'HD Warehouse' };
  organization.items.lod = { group: 'marina' };
  const listings = modsListings('C:/Game', 'GTA VI', entries, organization);
  assert.equal(listings[modsPath]?.entries.length, 2);
  const group = listings[modsPath]!.entries[0]!;
  const files = listings[group.path]!.entries;
  assert.equal(group.name, 'Marina Warehouse');
  assert.equal(files.length, 2);
  assert.equal(files[0]?.name, 'hd.zdr');
  assert.equal(modFileId(files[0]!.path), 'hd');
  assert.equal(listings[group.path]?.crumbs[0]?.path, 'C:/Game');
  assert.equal(isModsPath(group.path), true);
  assert.equal(modFileId('C:/Game/data'), null);
  assert.equal(modFileId(`${modsPath}asset/%wrong`), null);
});
test('pack groups and titles survive local organization reset but manual changes take precedence', () => {
  const native = { ...entry('imported'), pack: { id: 'pack-1', title: 'Shared Marina', itemTitle: 'Blue warehouse' } };
  let organization = withPackGroups(emptyOrganization(), [native]);
  assert.equal(organization.groups[0]?.title, 'Shared Marina');
  assert.equal(organization.items.imported?.title, 'Blue warehouse');
  organization.items.imported = { title: 'My title', group: undefined };
  organization.groups = [];
  organization = withPackGroups(organization, [native]);
  assert.equal(organization.items.imported?.title, 'My title');
  assert.equal(organization.groups.length, 0);
});

test('imported pack order is retained ahead of filename sorting', () => {
  const entries = [
    { ...entry('z-first'), pack: { id: 'pack', title: 'Car edit', itemTitle: 'Body' } },
    { ...entry('a-second'), pack: { id: 'pack', title: 'Car edit', itemTitle: 'Lights' } },
  ];
  const organization = withPackGroups(emptyOrganization(), entries);
  assert.deepEqual(
    groupedMods(entries, organization, {}, '')[0]?.entries.map((item) => item.id),
    ['z-first', 'a-second'],
  );
});
