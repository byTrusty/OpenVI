import assert from 'node:assert/strict';
import { test } from 'node:test';

import { metadataDisplay } from './metadataDisplay.ts';

test('named field filter preserves physical values and identifiers without fabricating labels', () => {
  const source = JSON.stringify({
    HandlingData: [
      {
        fMass: 1880,
        'bIsBoot ~': false,
        'Unresolved field [1234abcd]': 7,
        movingPartId: { unresolvedIdentifier: '0x12345678' },
      },
    ],
  });
  assert.deepEqual(JSON.parse(metadataDisplay(source, true)), {
    HandlingData: [{ fMass: 1880, 'bIsBoot ~': false, movingPartId: { unresolvedIdentifier: '0x12345678' } }],
  });
  assert.equal(metadataDisplay(source, false), source);
  assert.equal(metadataDisplay('not JSON', true), 'not JSON');
});
