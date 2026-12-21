/**
 * The world as a tree of stand-ins, coarsest first: each node is a model placed in the world (three.js space), which
 * gives way to its children as one comes closer. Pure: what is on screen is told through {@link Hooks}.
 */
export type Tree = {
  count: number;
  /** Offsets of the models in levels.rpf. */
  offset: Float64Array;
  /** Translation (3), rotation (4) and scale (3) of each. */
  place: Float32Array;
  /** Closer than this its children are drawn instead, metres; 0: never. */
  near: Float32Array;
  /** Farther than this it is not drawn, metres. */
  far: Float32Array;
  /** -1: none. */
  parent: Int32Array;
  /** 5 the coarsest, 1 the finest stand-in, 0 a model drawn up close that nothing stands for. */
  level: Uint8Array;
  firstChild: Int32Array;
  nextSibling: Int32Array;
  roots: Int32Array;
};

const NODE_BYTES = 64;

/** Reads the backend's tree: 64 bytes a node. */
export function readTree(buffer: ArrayBuffer): Tree {
  const count = Math.floor(buffer.byteLength / NODE_BYTES);
  const view = new DataView(buffer);
  const tree: Tree = {
    count,
    offset: new Float64Array(count),
    place: new Float32Array(count * 10),
    near: new Float32Array(count),
    far: new Float32Array(count),
    parent: new Int32Array(count),
    level: new Uint8Array(count),
    firstChild: new Int32Array(count).fill(-1),
    nextSibling: new Int32Array(count).fill(-1),
    roots: new Int32Array(0),
  };
  const roots: number[] = [];
  for (let node = 0; node < count; node++) {
    const start = node * NODE_BYTES;
    tree.offset[node] = view.getFloat64(start, true);
    for (let part = 0; part < 10; part++) tree.place[node * 10 + part] = view.getFloat32(start + 8 + part * 4, true);
    tree.near[node] = view.getFloat32(start + 48, true);
    tree.far[node] = view.getFloat32(start + 52, true);
    const parent = view.getInt32(start + 56, true);
    tree.parent[node] = parent;
    tree.level[node] = view.getUint32(start + 60, true);
    // A parent comes before its children.
    if (parent < 0 || parent >= node) roots.push(node);
    else {
      tree.nextSibling[node] = tree.firstChild[parent] ?? -1;
      tree.firstChild[parent] = node;
    }
  }
  tree.roots = Int32Array.from(roots);
  return tree;
}

export type Hooks = {
  /** Whether a node's model can be drawn (or never will: then it is nothing, and waits for nobody). */
  ready: (node: number) => boolean;
  /** A model is needed; lower `priority` first. */
  want: (node: number, priority: number, fallback: boolean) => void;
  /** Whether everything drawn up close around a node is there. */
  closeUpReady: (node: number) => boolean;
  show: (node: number, distance: number) => void;
};

/**
 * Decides which nodes are drawn from `eye`: a node until its children are near enough and all there, so that the
 * world never has a hole. `scale` stretches every distance. `expanded` (one byte a node) tells afterwards which gave
 * way.
 */
export function select(
  tree: Tree,
  eye: { x: number; y: number; z: number },
  scale: number,
  expanded: Uint8Array,
  hooks: Hooks,
) {
  expanded.fill(0);
  const { place, near, far, firstChild, nextSibling } = tree;
  const distance = (node: number) =>
    Math.hypot(
      (place[node * 10] ?? 0) - eye.x,
      (place[node * 10 + 1] ?? 0) - eye.y,
      (place[node * 10 + 2] ?? 0) - eye.z,
    );
  const stack: number[] = [];
  const inRange = (node: number) => distance(node) <= (far[node] ?? 0) * scale;
  const want = (node: number, away: number, fallback = false) => hooks.want(node, away, fallback);
  const visit = (node: number) => {
    const away = distance(node);
    const gives = near[node] ?? 0;
    if (gives > 0 && away < gives * scale) {
      const first = firstChild[node] ?? -1;
      let all = true;
      let relevant = 0;
      for (let child = first; child !== -1; child = nextSibling[child] ?? -1) {
        if (!inRange(child)) continue;
        relevant++;
        if (hooks.ready(child)) continue;
        all = false;
        want(child, distance(child));
      }
      // Only what is drawn up close is under it: that is streamed by cells.
      if (first === -1) all = hooks.closeUpReady(node);
      else if (relevant === 0) all = false;
      if (all) {
        expanded[node] = 1;
        for (let child = first; child !== -1; child = nextSibling[child] ?? -1) {
          if (inRange(child)) stack.push(child);
        }
        return;
      }
    }
    if (hooks.ready(node)) hooks.show(node, away);
    else want(node, away, (tree.level[node] ?? 0) > 0);
  };
  for (const root of tree.roots) {
    if (distance(root) > (far[root] ?? 0) * scale) continue;
    visit(root);
    for (let node = stack.pop(); node !== undefined; node = stack.pop()) visit(node);
  }
}
