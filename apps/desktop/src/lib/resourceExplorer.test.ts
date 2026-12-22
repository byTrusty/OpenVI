import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Listing } from './fs';
import { resourceListings, resourceArchive, resourceParent, filterResources } from './resourceExplorer.ts';

const archive = 'C:/Game/packs.rpf';
const source: Listing = {
  path: archive,
  crumbs: [
    { name: 'GTA VI', path: 'C:/Game' },
    { name: 'packs.rpf', path: archive },
  ],
  entries: [
    {
      name: '0x100',
      path: `${archive}#100`,
      offset: 256,
      kind: 'resource',
      size: 100,
      items: null,
      typeName: 'Metadata',
    },
    {
      name: '0x200',
      path: `${archive}#200`,
      offset: 512,
      kind: 'resource',
      size: 200,
      items: null,
      typeName: 'Metadata',
    },
    {
      name: '0x300',
      path: `${archive}#300`,
      offset: 768,
      kind: 'resource',
      size: 300,
      items: null,
      typeName: 'Drawable',
    },
  ],
};
test('content folders have working parents and preserve distinct native paths and export identity', () => {
  const listings = resourceListings(source, {
    labels: [256, 512].map((offset) => ({
      offset,
      name: 'lights.data',
      folders: ['Vehicles', 'buffalo6', 'Data'],
      description: 'Vehicle-specific lights',
    })),
  });
  const parent = resourceParent(listings, `${archive}#100`)!;
  assert.deepEqual(
    listings[parent]!.crumbs.map((c) => c.name),
    ['GTA VI', 'packs.rpf', 'Vehicles', 'buffalo6', 'Data'],
  );
  assert.equal(resourceArchive(parent), archive);
  assert.equal(listings[parent]!.entries.length, 2);
  assert.equal(listings[parent]!.entries[0]!.path, source.entries[0]!.path);
  assert.equal(listings[parent]!.entries[0]!.originalName, '0x100');
  assert.equal(listings[parent]!.entries[0]!.size, 100);
  const up = listings[parent]!.crumbs.at(-2)!.path;
  assert.equal(listings[up]!.entries[0]!.path, parent);
  assert.equal(resourceArchive('openvi-resources://%wrong/'), null);
});
test('unknown resources remain reachable and nested search finds aliases and native offsets without duplicates', () => {
  const listings = resourceListings(source, {
    labels: [{ offset: 256, name: 'handling.data', folders: ['Vehicles', 'Data'], description: 'Physics settings' }],
  });
  assert.ok(resourceParent(listings, `${archive}#300`));
  assert.equal(
    filterResources(listings[archive]!, listings, listings[archive]!.entries, 'handling')[0]!.path,
    `${archive}#100`,
  );
  assert.equal(filterResources(listings[archive]!, listings, listings[archive]!.entries, '0x100').length, 1);
  assert.equal(filterResources(listings[archive]!, listings, listings[archive]!.entries, 'physics').length, 1);
  assert.equal(source.entries[0]!.name, '0x100');
});
