// The models of the world view (three.js), drawn in as few calls as can be: the vertices of many models lie in shared
// buffers, their textures (compressed, as the backend baked them) in arrays, and one call draws every placement of all
// the models that share both.
import * as THREE from 'three';

/** Bytes of a baked vertex: position (3 f32), normal (4 i8), texture coordinates (2 f32), colour (4 u8). */
const VERTEX_BYTES = 28;

/** Sides of the baked textures, and how many mips each has (down to 16 pixels). */
const SIDES = [128, 256, 512] as const;
const mipsOf = (side: number) => Math.log2(side) - 3;

/** Textures of an array: room for this many. */
const LAYERS = 128;

/** Models asked of the backend at once, and how many requests run. */
const BATCH = 1;
const AT_ONCE = 4;
const TEXTURES = 64;

/** Vertices kept; past it, the models unseen the longest go. */
const MOST_VERTICES = 24_000_000;

/** A placement drawn: its number (the same from one time to the next), its matrix (16 numbers). */
export type Instance = { id: number; matrix: ArrayLike<number> };

type Part = { page: Page; geometry: number };

/** A part as the backend baked it, until its texture is there. */
type Baked = {
  kind: number;
  bothSides: boolean;
  texture: string;
  vertices: DataView;
  vertexCount: number;
  indices: Uint32Array;
};

export type Model = {
  key: number;
  name: string;
  state: 'loading' | 'ready' | 'missing';
  parts: Part[];
  /** The sphere around it, in its own space. */
  centre: THREE.Vector3;
  radius: number;
  vertices: number;
  /** What is drawn of it this time; and what is on screen: by placement, its instance in each part's page. */
  next: Instance[];
  drawn: Map<number, number[]>;
  seen: number;
};

/** What the backend gives: baked models (see `readModels`) and baked textures. */
export type ModelSource = {
  models: (keys: number[], far: boolean[]) => Promise<ArrayBuffer>;
  textures: (keys: string[]) => Promise<ArrayBuffer>;
};

/** An array of textures of one form and side, filled layer by layer. */
class Layers {
  readonly texture: THREE.CompressedArrayTexture;
  used = 0;
  private readonly gl: WebGL2RenderingContext;
  private readonly handle: WebGLTexture;
  private readonly format: number;

  private readonly renderer: THREE.WebGLRenderer;
  readonly block: number;
  readonly side: number;

  constructor(renderer: THREE.WebGLRenderer, block: number, side: number) {
    this.renderer = renderer;
    this.block = block;
    this.side = side;
    const gl = renderer.getContext();
    if (!(gl instanceof WebGL2RenderingContext)) throw new Error('This view needs WebGL 2');
    this.gl = gl;
    const s3tc: unknown = gl.getExtension('WEBGL_compressed_texture_s3tc_srgb');
    const bptc: unknown = gl.getExtension('EXT_texture_compression_bptc');
    const named = (extension: unknown, name: string) => {
      const value: unknown = typeof extension === 'object' && extension ? Reflect.get(extension, name) : null;
      if (typeof value !== 'number') throw new Error('This graphics card does not read compressed textures');
      return value;
    };
    // With their alpha, even the first: some are see-through where the game cuts them out.
    if (block === 0) this.format = named(s3tc, 'COMPRESSED_SRGB_ALPHA_S3TC_DXT1_EXT');
    else if (block === 1) this.format = named(s3tc, 'COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT');
    else this.format = named(bptc, 'COMPRESSED_SRGB_ALPHA_BPTC_UNORM_EXT');

    // Made here rather than by three.js, which would keep a copy of every layer in memory.
    const handle = gl.createTexture();
    this.handle = handle;
    this.bind();
    gl.texStorage3D(gl.TEXTURE_2D_ARRAY, mipsOf(side), this.format, side, side, LAYERS);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.REPEAT);
    const sharper = gl.getExtension('EXT_texture_filter_anisotropic');
    if (sharper) gl.texParameterf(gl.TEXTURE_2D_ARRAY, sharper.TEXTURE_MAX_ANISOTROPY_EXT, 8);
    this.texture = new THREE.CompressedArrayTexture([], side, side, LAYERS, THREE.RGBA_S3TC_DXT1_Format);
    const properties: unknown = renderer.properties.get(this.texture);
    if (typeof properties === 'object' && properties) {
      Reflect.set(properties, '__webglTexture', handle);
      Reflect.set(properties, '__webglInit', true);
    }
  }

  private bind() {
    this.renderer.state.bindTexture(this.gl.TEXTURE_2D_ARRAY, this.handle);
  }

  get full(): boolean {
    return this.used >= LAYERS;
  }

  /** Adds a texture (every mip, one after the other); its layer. */
  add(bytes: Uint8Array): number {
    const layer = this.used++;
    this.bind();
    let start = 0;
    for (let mip = 0; mip < mipsOf(this.side); mip++) {
      const side = this.side >> mip;
      const size = (side / 4) ** 2 * (this.block === 0 ? 8 : 16);
      this.gl.compressedTexSubImage3D(
        this.gl.TEXTURE_2D_ARRAY,
        mip,
        0,
        0,
        layer,
        side,
        side,
        1,
        this.format,
        bytes.subarray(start, start + size),
      );
      start += size;
    }
    return layer;
  }

  dispose() {
    this.gl.deleteTexture(this.handle);
  }
}

/** Vertices of many models that share an array of textures and a way of being drawn. */
class Page {
  readonly mesh: THREE.BatchedMesh;
  readonly material: THREE.MeshLambertMaterial;
  /** Placement and model by instance, for picking. */
  readonly owners = new Map<number, { model: Model; instance: Instance }>();
  private vertices = 30_000;
  private indices = 90_000;
  private usedVertices = 0;
  private usedIndices = 0;
  private wasted = 0;
  private instances = 256;

  readonly layers: Layers;
  readonly kind: number;
  readonly bothSides: boolean;

  constructor(layers: Layers, kind: number, bothSides: boolean) {
    this.layers = layers;
    this.kind = kind;
    this.bothSides = bothSides;
    this.material = materialOf(layers.texture, kind, bothSides);
    this.mesh = new THREE.BatchedMesh(this.instances, this.vertices, this.indices, this.material);
    // Placements out of sight are left out before they come here.
    this.mesh.perObjectFrustumCulled = false;
    this.mesh.sortObjects = false;
    this.mesh.frustumCulled = false;
    this.mesh.matrixAutoUpdate = false;
    this.mesh.matrixWorldAutoUpdate = false;
    // What is see-through over what is not.
    this.mesh.renderOrder = kind === 3 ? 1 : 0;
    if (kind === 2) this.mesh.renderOrder = 2;
    this.mesh.userData['page'] = this;
    // Glass and water let the sun through.
    this.mesh.castShadow = kind < 2;
    this.mesh.receiveShadow = true;
    // Leaves cast the shadow of their shape, not of their cards.
    if (kind === 1) this.mesh.customDepthMaterial = depthOf(layers.texture);
  }

  add(geometry: THREE.BufferGeometry): number {
    const vertices = geometry.getAttribute('position').count;
    const indices = geometry.getIndex()?.count ?? 0;
    if (this.usedVertices + vertices > this.vertices || this.usedIndices + indices > this.indices) {
      if (this.wasted > this.vertices * 0.3) {
        this.mesh.optimize();
        this.usedVertices -= this.wasted;
        this.wasted = 0;
        // Indices freed are not counted one by one: what is left is asked of the mesh.
        this.usedIndices = this.indices - this.mesh.unusedIndexCount;
        this.usedVertices = this.vertices - this.mesh.unusedVertexCount;
      }
      this.vertices = Math.max(this.vertices, Math.ceil((this.usedVertices + vertices) * 1.5));
      this.indices = Math.max(this.indices, Math.ceil((this.usedIndices + indices) * 1.5));
      this.mesh.setGeometrySize(this.vertices, this.indices);
    }
    this.usedVertices += vertices;
    this.usedIndices += indices;
    return this.mesh.addGeometry(geometry);
  }

  remove(geometry: number) {
    const { vertexCount } = this.mesh.getGeometryRangeAt(geometry);
    this.wasted += vertexCount;
    this.mesh.deleteGeometry(geometry);
  }

  place(model: Model, geometry: number, instance: Instance): number {
    if (this.mesh.instanceCount >= this.instances) {
      this.instances *= 2;
      this.mesh.setInstanceCount(this.instances);
    }
    const id = this.mesh.addInstance(geometry);
    this.mesh.setMatrixAt(id, SPARE.fromArray(instance.matrix));
    this.owners.set(id, { model, instance });
    return id;
  }

  update(id: number, instance: Instance) {
    const owner = this.owners.get(id);
    if (!owner || owner.instance.matrix === instance.matrix) return;
    this.mesh.setMatrixAt(id, SPARE.fromArray(instance.matrix));
    owner.instance = instance;
  }

  take(id: number) {
    this.mesh.deleteInstance(id);
    this.owners.delete(id);
  }

  dispose() {
    this.mesh.dispose();
    this.material.dispose();
    this.mesh.customDepthMaterial?.dispose();
  }
}

const SPARE = new THREE.Matrix4();

/** The depth of what is cut out of its texture, for the shadow of the sun. */
function depthOf(texture: THREE.Texture): THREE.MeshDepthMaterial {
  const material = new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking, side: THREE.DoubleSide });
  material.onBeforeCompile = (shader) => {
    shader.uniforms['layers'] = { value: texture };
    shader.vertexShader = shader.vertexShader.replace(
      'void main() {',
      ['attribute vec2 layer;', 'varying vec3 vTile;', 'void main() {', '  vTile = vec3(uv, layer.x);'].join('\n'),
    );
    shader.fragmentShader = shader.fragmentShader.replace(
      'void main() {',
      [
        'uniform mediump sampler2DArray layers;',
        'varying vec3 vTile;',
        'void main() {',
        '  if (texture(layers, vTile).a < 0.5) discard;',
      ].join('\n'),
    );
  };
  material.customProgramCacheKey = () => 'world:depth';
  return material;
}

/** Lambert light over a layer of an array, times the colour of the vertex. */
function materialOf(texture: THREE.Texture, kind: number, bothSides: boolean): THREE.MeshLambertMaterial {
  const material = new THREE.MeshLambertMaterial({
    vertexColors: true,
    side: bothSides || kind !== 0 ? THREE.DoubleSide : THREE.FrontSide,
    transparent: kind >= 2,
    depthWrite: kind < 2,
    // Native layers share their base's triangles; keep the overlay in front without flicker.
    polygonOffset: kind === 3,
    polygonOffsetFactor: kind === 3 ? -1 : 0,
    polygonOffsetUnits: kind === 3 ? -1 : 0,
    // Two passes would prepare the material anew for each, every frame.
    forceSinglePass: true,
    // The edges of leaves, smoothed as those of triangles are.
    alphaToCoverage: kind === 1,
  });
  material.onBeforeCompile = (shader) => {
    shader.uniforms['layers'] = { value: texture };
    shader.vertexShader = shader.vertexShader
      .replace(
        'void main() {',
        'attribute vec2 layer;\nvarying vec3 vTile;\nvoid main() {\n  vTile = vec3(uv, layer.x);',
      )
      // Baked as sRGB, lit as light.
      .replace('#include <color_vertex>', '#include <color_vertex>\n  vColor.rgb = pow(vColor.rgb, vec3(2.2));');
    const look = [
      'diffuseColor.rgb *= texel.rgb;',
      // Where the leaf ends, over one pixel however far it is.
      [
        'float seen = (texel.a - 0.4) / max(fwidth(texel.a), 0.0001) + 0.5;',
        'if (seen < 0.1) discard;',
        'diffuseColor.rgb *= texel.rgb;',
        'diffuseColor.a = min(seen, 1.0);',
      ].join('\n'),
      'diffuseColor *= texel;',
    ];
    shader.fragmentShader = shader.fragmentShader
      .replace(
        'void main() {',
        'uniform mediump sampler2DArray layers;\nvarying vec3 vTile;\nvoid main() {\n  vec4 texel = texture(layers, vTile);',
      )
      .replace('#include <map_fragment>', look[kind] ?? 'diffuseColor *= texel;');
  };
  material.customProgramCacheKey = () => `world:${kind}`;
  return material;
}

export class WorldModels {
  readonly group = new THREE.Group();
  private readonly models = new Map<number, Model>();
  /** Models needed, and how soon. */
  private readonly wanted = new Map<number, { priority: number; far: boolean; fallback: boolean }>();
  private readonly arrays: Layers[] = [];
  private readonly pages: Page[] = [];
  /** Where each texture is; a promise while it is on its way. */
  private readonly textures = new Map<string, { layers: Layers; layer: number } | Promise<void> | null>();
  private running = 0;
  private active = true;
  private nextFallback = true;
  private vertices = 0;
  private disposed = false;
  error: string | null = null;
  private readonly gone = () => this.disposed;

  private readonly renderer: THREE.WebGLRenderer;
  private readonly source: ModelSource;

  constructor(renderer: THREE.WebGLRenderer, source: ModelSource) {
    this.renderer = renderer;
    this.source = source;
  }

  get(key: number): Model | undefined {
    return this.models.get(key);
  }

  /** A model is needed; lower `priority` first. Asked anew each round. */
  want(key: number, priority: number, far: boolean, fallback = false) {
    if (this.models.has(key)) return;
    const known = this.wanted.get(key);
    this.wanted.set(key, {
      priority: Math.min(priority, known?.priority ?? Infinity),
      far: far && (known?.far ?? true),
      fallback: fallback || (known?.fallback ?? false),
    });
  }

  setActive(active: boolean) {
    this.active = active;
    if (active) this.pump();
  }

  get counts(): { ready: number; waiting: number; calls: number } {
    let ready = 0;
    let waiting = this.wanted.size;
    for (const { state } of this.models.values()) {
      if (state === 'ready') ready++;
      else if (state === 'loading') waiting++;
    }
    return { ready, waiting, calls: this.pages.filter((page) => page.mesh.visible).length };
  }

  /** Forgets what was asked for: the next round asks again. */
  forget() {
    this.wanted.clear();
  }

  /** Asks the backend for the models needed soonest. */
  pump() {
    while (this.active && this.running < AT_ONCE && this.wanted.size > 0 && !this.disposed) {
      const ordered = [...this.wanted].sort((a, b) => a[1].priority - b[1].priority);
      // Reserve progress for the visible LOD fallback as well as nearby detail/props.
      const lane = ordered.filter(([, request]) => request.fallback === this.nextFallback);
      const soonest = (lane.length ? lane : ordered).slice(0, BATCH);
      this.nextFallback = !this.nextFallback;
      for (const [key] of soonest) {
        this.wanted.delete(key);
        this.models.set(key, {
          key,
          name: '',
          state: 'loading',
          parts: [],
          centre: new THREE.Vector3(),
          radius: 1,
          vertices: 0,
          next: [],
          drawn: new Map(),
          seen: performance.now(),
        });
      }
      this.running++;
      void this.load(soonest).finally(() => {
        this.running--;
        this.pump();
      });
    }
  }

  private async load(list: [number, { far: boolean }][]) {
    const keys = list.map(([key]) => key);
    const requested = new Map(keys.map((key) => [key, this.models.get(key)]));
    try {
      const buffer = await this.source.models(
        keys,
        list.map(([, { far }]) => far),
      );
      if (this.disposed) return;
      const read = readModels(buffer);
      const textures = new Set(read.flatMap(({ parts }) => parts.map((part) => part.texture)));
      await this.loadTextures([...textures]);
      if (this.gone()) return;
      for (const { key, name, centre, radius, parts } of read) {
        const model = this.models.get(key);
        if (!model || model !== requested.get(key)) continue;
        model.name = name;
        if (parts.length === 0) {
          model.state = 'missing';
          continue;
        }
        model.centre.fromArray(centre);
        model.radius = Math.max(radius, 0.05);
        for (const part of parts) this.add(model, part);
        model.state = 'ready';
      }
      this.error = null;
    } catch (failure) {
      this.error = String(failure);
      for (const key of keys) {
        const model = this.models.get(key);
        if (model?.state === 'loading' && model === requested.get(key)) model.state = 'missing';
      }
    }
  }

  private async loadTextures(keys: string[]) {
    const missing = keys.filter((key) => key !== NONE && !this.textures.has(key));
    const waiting: Promise<void>[] = [];
    for (let start = 0; start < missing.length; start += TEXTURES) {
      const some = missing.slice(start, start + TEXTURES);
      const job = this.source.textures(some).then((buffer) => {
        if (this.disposed) return;
        const view = new DataView(buffer);
        let at = 0;
        for (const key of some) {
          const size = view.getUint32(at, true);
          at += 4;
          this.textures.set(key, size > 4 ? this.upload(new Uint8Array(buffer, at, size)) : null);
          at += (size + 3) & ~3;
        }
      });
      for (const key of some) this.textures.set(key, job);
      waiting.push(job);
    }
    for (const key of keys) {
      const known = this.textures.get(key);
      if (known instanceof Promise) waiting.push(known);
    }
    await Promise.all(waiting);
  }

  private upload(bytes: Uint8Array): { layers: Layers; layer: number } {
    const block = bytes[0] ?? 0;
    const side = SIDES[bytes[1] ?? 0] ?? 128;
    let layers = this.arrays.find((item) => item.block === block && item.side === side && !item.full);
    if (!layers) {
      layers = new Layers(this.renderer, block, side);
      this.arrays.push(layers);
    }
    return { layers, layer: layers.add(bytes.subarray(4)) };
  }

  /** The white texture of what has none. */
  private white(): { layers: Layers; layer: number } {
    const known = this.textures.get(NONE);
    if (known && !(known instanceof Promise)) return known;
    // Every block white, from the largest mip to the smallest.
    const size = [128, 64, 32, 16].reduce((sum, side) => sum + (side / 4) ** 2 * 8, 0);
    const bytes = new Uint8Array(4 + size);
    for (let at = 4; at < bytes.length; at += 8) bytes.set([255, 255, 255, 255], at);
    const made = this.upload(bytes);
    this.textures.set(NONE, made);
    return made;
  }

  private add(model: Model, part: Baked) {
    const found = this.textures.get(part.texture);
    const { layers, layer } = found && !(found instanceof Promise) ? found : this.white();
    const geometry = geometryOf(part, layer);
    let page = this.pages.find(
      (item) => item.layers === layers && item.kind === part.kind && item.bothSides === part.bothSides,
    );
    if (!page) {
      page = new Page(layers, part.kind, part.bothSides);
      this.pages.push(page);
      this.group.add(page.mesh);
    }
    model.parts.push({ page, geometry: page.add(geometry) });
    model.vertices += part.vertexCount;
    this.vertices += part.vertexCount;
    geometry.dispose();
  }

  /** Puts on screen what each model's `next` lists; `now` in milliseconds. */
  flush(now: number) {
    for (const model of this.models.values()) {
      const { next, drawn } = model;
      if (next.length > 0) model.seen = now;
      if (next.length === 0 && drawn.size === 0) continue;
      const keep = new Set(next.map(({ id }) => id));
      for (const [id, instances] of drawn) {
        if (keep.has(id)) continue;
        model.parts.forEach(({ page }, index) => {
          const instance = instances[index];
          if (instance !== undefined) page.take(instance);
        });
        drawn.delete(id);
      }
      for (const instance of next) {
        const existing = drawn.get(instance.id);
        if (existing) {
          model.parts.forEach(({ page }, index) => {
            const id = existing[index];
            if (id !== undefined) page.update(id, instance);
          });
          continue;
        }
        drawn.set(
          instance.id,
          model.parts.map(({ page, geometry }) => page.place(model, geometry, instance)),
        );
      }
      model.next = [];
    }
    for (const page of this.pages) page.mesh.visible = page.owners.size > 0;
    if (this.vertices > MOST_VERTICES) this.evict(now);
  }

  private evict(now: number) {
    const idle = [...this.models.values()]
      .filter((model) => model.state === 'ready' && model.drawn.size === 0 && now - model.seen > 20_000)
      .sort((a, b) => a.seen - b.seen);
    for (const model of idle) {
      if (this.vertices < MOST_VERTICES * 0.85) return;
      for (const { page, geometry } of model.parts) page.remove(geometry);
      this.vertices -= model.vertices;
      this.models.delete(model.key);
    }
  }

  /** The placement under a ray: the nearest. */
  pick(
    raycaster: THREE.Raycaster,
  ): { model: Model; instance: Instance; distance: number; object: THREE.Object3D } | null {
    for (const { object, batchId, distance } of raycaster.intersectObject(this.group, true)) {
      const page: unknown = object.userData['page'];
      const owner = page instanceof Page && batchId !== undefined ? page.owners.get(batchId) : undefined;
      if (owner) return { ...owner, distance, object };
    }
    return null;
  }

  /** Refresh changed assets without losing cells, camera, or unrelated loaded models. */
  invalidate(keys: readonly number[]) {
    for (const key of keys) {
      const model = this.models.get(key);
      if (!model) continue;
      for (const instances of model.drawn.values()) {
        model.parts.forEach(({ page }, index) => {
          const instance = instances[index];
          if (instance !== undefined) page.take(instance);
        });
      }
      for (const { page, geometry } of model.parts) page.remove(geometry);
      this.vertices -= model.vertices;
      this.models.delete(key);
    }
  }

  dispose() {
    this.disposed = true;
    for (const page of this.pages) page.dispose();
    for (const layers of this.arrays) layers.dispose();
    this.models.clear();
  }
}

/** Key of no texture. */
const NONE = '0000000000000000';

type Read = { key: number; name: string; centre: [number, number, number]; radius: number; parts: Baked[] };

/** Reads what the backend baked: each model's key, name and parts. */
function readModels(buffer: ArrayBuffer): Read[] {
  const view = new DataView(buffer);
  const models: Read[] = [];
  let at = 0;
  while (at + 16 <= buffer.byteLength) {
    const key = view.getFloat64(at, true);
    const nameSize = view.getUint32(at + 8, true);
    const size = view.getUint32(at + 12, true);
    at += 16;
    const name = new TextDecoder().decode(new Uint8Array(buffer, at, nameSize));
    at += (nameSize + 3) & ~3;
    const end = at + ((size + 3) & ~3);
    const parts: Baked[] = [];
    let centre: [number, number, number] = [0, 0, 0];
    let radius = 1;
    if (size > 0) {
      const float = (index: number) => view.getFloat32(at + index * 4, true);
      centre = [float(0), float(1), float(2)];
      radius = float(3);
      let count = view.getUint32(at + 16, true);
      at += 20;
      for (; count > 0; count--) {
        const low = view
          .getUint32(at + 4, true)
          .toString(16)
          .padStart(8, '0');
        const high = view
          .getUint32(at + 8, true)
          .toString(16)
          .padStart(8, '0');
        const vertexCount = view.getUint32(at + 12, true);
        const indexCount = view.getUint32(at + 16, true);
        const vertices = new DataView(buffer, at + 20, vertexCount * VERTEX_BYTES);
        const from = at + 20 + vertexCount * VERTEX_BYTES;
        parts.push({
          kind: view.getUint8(at),
          bothSides: view.getUint8(at + 1) === 1,
          texture: high + low,
          vertices,
          vertexCount,
          // Aligned: everything before it comes by fours.
          indices: new Uint32Array(buffer, from, indexCount),
        });
        at = from + indexCount * 4;
      }
    }
    models.push({ key, name, centre, radius, parts });
    at = end;
  }
  return models;
}

function geometryOf(part: Baked, layer: number): THREE.BufferGeometry {
  const { vertices, vertexCount } = part;
  const start = vertices.byteOffset;
  const floats = new Float32Array(vertices.buffer, start, (vertexCount * VERTEX_BYTES) / 4);
  const signed = new Int8Array(vertices.buffer, start, vertexCount * VERTEX_BYTES);
  const bytes = new Uint8Array(vertices.buffer, start, vertexCount * VERTEX_BYTES);
  const positions = new Float32Array(vertexCount * 3);
  const normals = new Int8Array(vertexCount * 4);
  const uvs = new Float32Array(vertexCount * 2);
  const colours = new Uint8Array(vertexCount * 4);
  const layers = new Uint16Array(vertexCount * 2);
  for (let vertex = 0; vertex < vertexCount; vertex++) {
    const float = vertex * 7;
    const byte = vertex * VERTEX_BYTES;
    positions.set(floats.subarray(float, float + 3), vertex * 3);
    normals.set(signed.subarray(byte + 12, byte + 16), vertex * 4);
    uvs.set(floats.subarray(float + 4, float + 6), vertex * 2);
    colours.set(bytes.subarray(byte + 24, byte + 28), vertex * 4);
    layers[vertex * 2] = layer;
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute('normal', new THREE.BufferAttribute(normals, 4, true));
  geometry.setAttribute('uv', new THREE.BufferAttribute(uvs, 2));
  geometry.setAttribute('color', new THREE.BufferAttribute(colours, 4, true));
  geometry.setAttribute('layer', new THREE.BufferAttribute(layers, 2));
  geometry.setIndex(new THREE.BufferAttribute(part.indices.slice(), 1));
  return geometry;
}
