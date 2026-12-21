import assert from 'node:assert/strict';
import { test } from 'node:test';

import { readTree, select } from './worldTree.ts';

type Entry = { x: number; near: number; far: number; parent: number; level: number };

function bytesOf(entries: Entry[]): ArrayBuffer {
  const buffer = new ArrayBuffer(entries.length * 64);
  const view = new DataView(buffer);
  entries.forEach(({ x, near, far, parent, level }, index) => {
    const start = index * 64;
    view.setFloat64(start, 1000 + index, true);
    view.setFloat32(start + 8, x, true);
    view.setFloat32(start + 48, near, true);
    view.setFloat32(start + 52, far, true);
    view.setInt32(start + 56, parent, true);
    view.setUint32(start + 60, level, true);
  });
  return buffer;
}

// A coarse node over two finer ones, the first of which stands for entities drawn up close; and a model alone.
const tree = readTree(
  bytesOf([
    { x: 0, near: 500, far: 5000, parent: -1, level: 2 },
    { x: -50, near: 100, far: 500, parent: 0, level: 1 },
    { x: 50, near: 0, far: 500, parent: 0, level: 1 },
    { x: 900, near: 0, far: 300, parent: -1, level: 0 },
  ]),
);

function drawn(x: number, missing: number[] = [], closeUp = true, scale = 1) {
  const shown: number[] = [];
  const wanted: number[] = [];
  const expanded = new Uint8Array(tree.count);
  select(tree, { x, y: 0, z: 0 }, scale, expanded, {
    ready: (node) => !missing.includes(node),
    want: (node) => wanted.push(node),
    closeUpReady: () => closeUp,
    show: (node) => shown.push(node),
  });
  return { shown: shown.sort(), wanted: wanted.sort(), expanded: [...expanded] };
}

test('reads the tree', () => {
  assert.equal(tree.count, 4);
  assert.deepEqual([...tree.roots], [0, 3]);
  assert.equal(tree.offset[2], 1002);
  assert.equal(tree.parent[2], 0);
});

test('from afar the coarse node is drawn, up close its children', () => {
  assert.deepEqual(drawn(-4000).shown, [0]);
  assert.deepEqual(drawn(-400).shown, [1, 2]);
  assert.deepEqual(drawn(-400).expanded, [1, 0, 0, 0]);
  // The first gives way to what is drawn up close.
  assert.deepEqual(drawn(-60).shown, [2]);
  assert.deepEqual(drawn(-60).expanded, [1, 1, 0, 0]);
});

test('a node stays until everything that replaces it is there', () => {
  const waiting = drawn(-400, [2]);
  assert.deepEqual(waiting.shown, [0]);
  assert.deepEqual(waiting.wanted, [2]);
  assert.deepEqual(drawn(-60, [], false).shown, [1, 2]);
  // Not there itself: nothing yet, and it is asked for.
  assert.deepEqual(drawn(-4000, [0]).wanted, [0]);
});

test('models alone are drawn within their distance, and distances stretch', () => {
  assert.deepEqual(drawn(700).shown, [0, 3]);
  assert.deepEqual(drawn(-60, [], true, 4).expanded, [1, 1, 0, 0]);
  assert.deepEqual(drawn(-301, [], true, 4).shown, [2]);
});

test('out-of-range children neither block nearby detail nor enter the request queue', () => {
  const own = readTree(
    bytesOf([
      { x: 0, near: 2000, far: 5000, parent: -1, level: 2 },
      { x: 20, near: 0, far: 100, parent: 0, level: 1 },
      { x: 1000, near: 0, far: 100, parent: 0, level: 1 },
    ]),
  );
  const shown: number[] = [],
    wanted: number[] = [];
  const expanded = new Uint8Array(own.count);
  const run = (ready: number[]) => {
    shown.length = 0;
    wanted.length = 0;
    select(own, { x: 0, y: 0, z: 0 }, 1, expanded, {
      ready: (n) => ready.includes(n),
      want: (n) => wanted.push(n),
      closeUpReady: () => true,
      show: (n) => shown.push(n),
    });
  };
  run([0]);
  assert.deepEqual(shown, [0]);
  assert.deepEqual(wanted, [1]);
  run([0, 1]);
  assert.deepEqual(shown, [1]);
  assert.deepEqual(wanted, []);
  assert.equal(expanded[0], 1);
});

test('a parent remains as fallback when none of its children are in range', () => {
  const own = readTree(
    bytesOf([
      { x: 0, near: 2000, far: 5000, parent: -1, level: 2 },
      { x: 1000, near: 0, far: 100, parent: 0, level: 1 },
    ]),
  );
  const shown: number[] = [],
    wanted: number[] = [];
  const expanded = new Uint8Array(own.count);
  select(own, { x: 0, y: 0, z: 0 }, 1, expanded, {
    ready: (n) => n === 0,
    want: (n) => wanted.push(n),
    closeUpReady: () => true,
    show: (n) => shown.push(n),
  });
  assert.deepEqual(shown, [0]);
  assert.deepEqual(wanted, []);
  assert.equal(expanded[0], 0);
});

test('request priorities use camera distance and respect the draw-distance multiplier', () => {
  const own = readTree(
    bytesOf([
      { x: 20, near: 0, far: 100, parent: -1, level: 0 },
      { x: 1000, near: 0, far: 20000, parent: -1, level: 5 },
      { x: 250, near: 0, far: 100, parent: -1, level: 0 },
    ]),
  );
  const priorities = new Map<number, number>();
  const run = (scale: number) => {
    priorities.clear();
    select(own, { x: 0, y: 0, z: 0 }, scale, new Uint8Array(own.count), {
      ready: () => false,
      want: (n, priority) => priorities.set(n, priority),
      closeUpReady: () => true,
      show: () => {},
    });
  };
  run(1);
  assert.deepEqual(
    [...priorities].sort((a, b) => a[1] - b[1]),
    [
      [0, 20],
      [1, 1000],
    ],
  );
  run(3);
  assert.deepEqual(
    [...priorities].sort((a, b) => a[1] - b[1]),
    [
      [0, 20],
      [2, 250],
      [1, 1000],
    ],
  );
});

test('missing visible stand-ins request a fallback slot while their children request refinement', () => {
  const own = readTree(
    bytesOf([
      { x: 0, near: 500, far: 5000, parent: -1, level: 2 },
      { x: 20, near: 0, far: 100, parent: 0, level: 1 },
      { x: 30, near: 0, far: 100, parent: -1, level: 0 },
    ]),
  );
  const requests = new Map<number, boolean>();
  select(own, { x: 0, y: 0, z: 0 }, 1, new Uint8Array(own.count), {
    ready: () => false,
    closeUpReady: () => false,
    show: () => {},
    want: (node, _priority, fallback) => requests.set(node, fallback),
  });
  assert.equal(requests.get(0), true);
  assert.equal(requests.get(1), false);
  assert.equal(requests.get(2), false);
});
