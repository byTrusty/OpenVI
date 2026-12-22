// The free-flying world view (three.js), loaded on first use: import this module with `import()`.
//
// The world is drawn as the game draws it: a tree of stand-ins (`worldTree`) from a few hundred models for the whole
// map down to one for each block, and up close the entities themselves, streamed by cells. What is far is loaded first,
// so the whole world is there at once and sharpens around the camera. Coordinates: glTF / three.js Y-up; RAGE world
// (x, y, z) is (x, z, -y) here.
import * as THREE from 'three';
import { TransformControls, type TransformControlsMode } from 'three/addons/controls/TransformControls.js';
import { Sky } from 'three/addons/objects/Sky.js';

import { type Capturable, pictureOf } from './capture';
import { frameLoop } from './frameLoop';
import { at, type Detail, type Shape, type ShapeKind } from './map';
import { readLights, readRoads } from './mapScene';
import { nextShare } from './resolution';
import { loadGlb } from './scene';
import { Sea } from './sea';
import { type Cast, walk, type Walker } from './walk';
import { type Weather, weatherAt } from './weather';
import { InspectionEdits } from './worldEdits';
import { type Instance, type Model, type ModelSource, WorldModels } from './worldModels';
import { select, type Tree } from './worldTree';

export type WorldStatus = {
  /** RAGE world position of the camera, metres. */
  x: number;
  y: number;
  z: number;
  /** Compass heading, degrees (0 north, 90 east). */
  heading: number;
  fps: number;
  /** Models on screen, their placements, and models on their way. */
  models: number;
  placed: number;
  /** Draw calls of the world. */
  calls: number;
  waiting: number;
  /** What the backend is preparing (null when idle). */
  fetching: string | null;
  inspectionChanges: number;
  error: string | null;
};

export type WorldHandle = {
  invalidateModels: (keys: readonly number[]) => void;
  /** Pause drawing, input and new streaming work without discarding the loaded world. */
  setActive: (active: boolean) => void;
  /** Hour of the day, 0 to 24: the sun, the sky, the light. */
  setTime: (hour: number) => void;
  setWater: (shown: boolean) => void;
  /** The sun's shadows. */
  setShadows: (shown: boolean) => void;
  /** Walks on the ground, stopped by walls: the collision pieces near are read by `load`. Null flies again. */
  setWalking: (shapes: Shape[] | null, load: (shape: Shape) => Promise<string | null>) => void;
  /** Flies a fixed route and measures the frame times of each view (a few seconds each). */
  bench: () => Promise<{ view: string; fps: number; slow: number }[]>;
  /** Flying speed, metres a second. */
  setSpeed: (speed: number) => void;
  /** How far details are seen: 1 is the game's own distances. */
  setDetail: (scale: number) => void;
  /** The world to draw. */
  setTree: (tree: Tree) => void;
  /** Moves the camera above RAGE `(x, y)`, looking north; or exactly where `view` says. */
  teleport: (x: number, y: number, view?: { z?: number; yaw?: number; pitch?: number }) => void;
  /** Where the camera is and looks. */
  view: () => { x: number; y: number; z: number; yaw: number; pitch: number };
  setMode: (mode: WorldMode) => void;
  /** One of the game's weathers; null is a plain clear sky. */
  setWeather: (weather: Weather | null) => void;
  /** Roads and paths (28 bytes a segment), lights (16 bytes each); null takes them away. */
  setRoads: (buffer: ArrayBuffer | null) => void;
  setLights: (buffer: ArrayBuffer | null) => void;
  /** The pieces of a kind, read around the camera by `load` (their GLB); null takes them away. */
  setShapes: (kind: ShapeKind, shapes: Shape[] | null, load: (shape: Shape) => Promise<string | null>) => void;
  /** Takes the mark off what was picked. */
  unpick: () => void;
  setTransformMode: (mode: TransformControlsMode | null) => void;
  resetSelected: () => void;
  resetInspection: () => void;
  hideSelected: () => void;
  capturable: Capturable;
  dispose: () => void;
};

/** An entity under a click: its model and where it stands (RAGE space, metres). */
export type Picked = { name: string; x: number; y: number; z: number; distance: number; detail: Detail };

/** What the backend makes of the world: models and textures by key, and cells (manifests) by place. */
export type WorldSource = ModelSource & {
  cell: (column: number, row: number, size: number, detail: Detail) => Promise<unknown>;
  /** The height of the ground near RAGE `(x, y)`, metres. */
  groundAt: (x: number, y: number) => number;
};

/** How the world is drawn: as it is, plain grey, or its triangles. */
export type WorldMode = 'lit' | 'clay' | 'wireframe';

/** How far from the camera pieces of collision and navigation mesh are read, and dropped, metres. */
const SHAPES_NEAR = 120;
const SHAPES_FAR = 260;

/** How far the box of `shape` is from RAGE `(x, y)`, on the ground. */
function awayFrom(shape: Shape, x: number, y: number): number {
  const dx = Math.max(shape.min[0] - x, 0, x - shape.max[0]);
  const dy = Math.max(shape.min[1] - y, 0, y - shape.max[1]);
  return Math.hypot(dx, dy);
}

/** A soft round spot, what a light looks like from afar. */
function softDisc(): THREE.Texture {
  const canvas = document.createElement('canvas');
  canvas.width = 64;
  canvas.height = 64;
  const context = canvas.getContext('2d');
  if (context) {
    const fade = context.createRadialGradient(32, 32, 0, 32, 32, 32);
    fade.addColorStop(0, 'rgba(255, 255, 255, 1)');
    fade.addColorStop(0.2, 'rgba(255, 255, 255, 0.7)');
    fade.addColorStop(1, 'rgba(255, 255, 255, 0)');
    context.fillStyle = fade;
    context.fillRect(0, 0, 64, 64);
  }
  return new THREE.CanvasTexture(canvas);
}

/** The sun's shadow: its map's side, how far around the camera it reaches, and how deep, metres. */
const SHADOW_MAP = 4096;
const SHADOW_REACH = 220;
const SHADOW_DEPTH = 1600;
const UP = new THREE.Vector3(0, 1, 0);

/** What a node of this level is, in the words of the view. */
function detailOf(level: number): Detail {
  if (level === 0) return 'high';
  return level <= 2 ? 'low' : 'far';
}

/** Smaller than this against its distance (some two pixels), a model is not drawn. */
const SEEN = 0.004;

/** RAGE points (x, y, z each) as three.js ones. */
function turned(positions: Float32Array, lift = 0): Float32Array {
  const out = new Float32Array(positions.length);
  for (let start = 0; start + 2 < positions.length; start += 3) {
    out[start] = at(positions, start);
    out[start + 1] = at(positions, start + 2) + lift;
    out[start + 2] = -at(positions, start + 1);
  }
  return out;
}

/** A model of a cell: placed, when it is drawn, and the node of the tree that stands for it. */
type CellPart = { model: number; matrix: number[]; near: number; far: number; parent: number | null };

function isCellPart(value: unknown): value is CellPart {
  if (typeof value !== 'object' || value === null) return false;
  const matrix: unknown = Reflect.get(value, 'matrix');
  const parent: unknown = Reflect.get(value, 'parent');
  return (
    typeof Reflect.get(value, 'model') === 'number' &&
    Array.isArray(matrix) &&
    matrix.length === 16 &&
    typeof Reflect.get(value, 'near') === 'number' &&
    typeof Reflect.get(value, 'far') === 'number' &&
    (parent === null || typeof parent === 'number')
  );
}

/** Cells by detail: their side, how far from the camera they are read, and how far they are dropped, metres. */
const CELLS: { detail: Detail; size: number; within: number; drop: number }[] = [
  { detail: 'high', size: 128, within: 170, drop: 420 },
  { detail: 'low', size: 512, within: 900, drop: 1900 },
  { detail: 'far', size: 2048, within: 2600, drop: 6000 },
];

type CellState = {
  column: number;
  row: number;
  size: number;
  detail: Detail;
  /** Null while it is being read. */
  parts: { part: CellPart; instance: Instance; x: number; y: number; z: number; away: number }[] | null;
};

/**
 * Flies over the world in `host`. `source` gives the models and the cells; `onStatus` gets the HUD's data a few times
 * a second.
 */
export function mountWorld(
  host: HTMLElement,
  source: WorldSource,
  onStatus: (status: WorldStatus) => void,
  onPick: (picked: Picked | null) => void,
  start: { x: number; y: number; z?: number; yaw?: number; pitch?: number },
): WorldHandle {
  const renderer = new THREE.WebGLRenderer({
    antialias: true,
    reversedDepthBuffer: true,
    powerPreference: 'high-performance',
  });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.5));
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  host.appendChild(renderer.domElement);
  renderer.domElement.tabIndex = 0;
  // It takes the whole view: a ring around it says nothing.
  renderer.domElement.style.outline = 'none';

  let active = true;
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(70, 1, 0.5, 30000);
  camera.rotation.order = 'YXZ';

  // Sky, sun and fog follow the hour.
  const sky = new Sky();
  sky.scale.setScalar(25000);
  scene.add(sky);
  const sun = new THREE.DirectionalLight(0xffffff, 2.5);
  scene.add(sun, sun.target);
  // The sun's shadow over what is near the camera.
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;
  sun.castShadow = true;
  sun.shadow.autoUpdate = false;
  sun.shadow.needsUpdate = true;
  sun.shadow.mapSize.set(SHADOW_MAP, SHADOW_MAP);
  const reach = sun.shadow.camera;
  reach.left = -SHADOW_REACH;
  reach.right = SHADOW_REACH;
  reach.top = SHADOW_REACH;
  reach.bottom = -SHADOW_REACH;
  reach.near = 1;
  reach.far = SHADOW_DEPTH;
  reach.updateProjectionMatrix();
  sun.shadow.bias = -0.0004;
  sun.shadow.normalBias = 0.6;
  const ambient = new THREE.HemisphereLight(0xbfd8ff, 0x8a8172, 1.2);
  scene.add(ambient);
  const fog = new THREE.FogExp2(0xb8c8d8, 0.0003);
  scene.fog = fog;

  // The sea, which mirrors the sky.
  const sea = new Sea();
  scene.add(sea.mesh);
  sky.layers.enable(1);
  let skyDrawnAt = -Infinity;

  const models = new WorldModels(renderer, source);
  scene.add(models.group);

  // Render modes: one material for everything, with the sky, the sea and the points put away.
  const clay = new THREE.MeshStandardMaterial({ color: 0xb0b0b0, roughness: 0.9 });
  const wire = new THREE.MeshBasicMaterial({ color: 0x38d6ff, wireframe: true });
  let waterShown = true;
  function setMode(mode: WorldMode) {
    scene.overrideMaterial = null;
    if (mode === 'clay') scene.overrideMaterial = clay;
    else if (mode === 'wireframe') scene.overrideMaterial = wire;
    const plain = mode === 'lit';
    plainMode = plain;
    sea.mesh.visible = plain && waterShown;
    light();
  }
  let plainMode = true;
  let weather: Weather | null = null;
  function setWeather(next: Weather | null) {
    weather = next;
    light();
  }

  let hour = 10.5;
  function setTime(next: number) {
    hour = next;
    light();
  }

  /**
   * Lights the world for the hour and the weather. Where the sun stands is ours; the colours, the haze and the fog are
   * the game's. How it exposes its pictures is not known: strengths are read as more or less than the usual.
   */
  function light() {
    sun.shadow.needsUpdate = true;
    const key = weather ? weatherAt(weather, hour) : null;
    const cover = weather?.clouds ?? 0;
    // The game's own colours turn to dawn at six and to dusk before eight.
    const [rise, fall] = [6, 20];
    const daytime = hour >= rise && hour <= fall;
    const sinceSet = (hour - fall + 24) % 24;
    const angle = daytime
      ? ((hour - rise) / (fall - rise)) * Math.PI
      : Math.PI + (sinceSet / (24 - (fall - rise))) * Math.PI;
    const elevation = Math.sin(angle);
    const direction = new THREE.Vector3(Math.cos(angle) * 0.9, elevation, -0.35).normalize();
    const uniforms = sky.material.uniforms;
    const set = (name: string, value: unknown) => {
      const uniform = uniforms[name];
      if (uniform) uniform.value = value;
    };
    set('sunPosition', direction.clone());
    set('rayleigh', (elevation > 0 ? 1.6 : 0.4) * (1 - 0.75 * cover));
    set('turbidity', key ? 2 + Math.min(key.haze, 6) * 2 : 4);
    set('mieCoefficient', 0.005);
    set('mieDirectionalG', 0.8);
    set('cloudCoverage', weather ? Math.min(Math.max(cover, 0), 0.95) : 0.25);
    set('cloudDensity', 0.35 + cover * 0.4);
    const day = Math.min(Math.max(elevation * 3, 0), 1);
    // Nights are lit enough to see where one flies.
    sun.intensity = 0.9 + day * 3;
    sun.color.setHSL(0.09 + day * 0.04, 0.6 - day * 0.4, 0.55 + day * 0.35);
    ambient.intensity = 0.9 + day * 0.9;
    ambient.color.setHex(0xbfd8ff);
    renderer.toneMappingExposure = 0.5;
    fog.color.setHSL(0.6, 0.25 * (1 - cover), 0.12 + day * 0.62 * (1 - 0.35 * cover));
    fog.density = key ? key.fog : 0.00018;
    if (key) {
      sun.color.multiply(new THREE.Color(...key.light));
      sun.intensity *= Math.min(key.lightStrength, 3) * (1 - 0.8 * cover);
      // Clouds take the light of the sun and give some back from everywhere.
      ambient.color.multiply(new THREE.Color(...key.ambient));
      ambient.intensity *= Math.sqrt(Math.min(key.ambientStrength, 3) / 0.3) * (1 + 0.25 * cover);
      ambient.intensity = Math.min(ambient.intensity, 2.6);
      fog.color.multiply(new THREE.Color(...key.sky));
    }
    sea.light(direction, sun.color, day);
    skyDrawnAt = -Infinity;
    // Only the sun or the moon high enough casts one.
    sun.shadow.intensity = Math.min(Math.max(elevation * 6, 0), 1) * (1 - 0.7 * cover);
    // In a thick fog one sees no sky, only the fog; the sky of the night is a plain dark one.
    const thick = fog.density > 0.002;
    const night = elevation < -0.1;
    sky.visible = plainMode && !thick && !night;
    if (!plainMode) scene.background = new THREE.Color(0x121212);
    else if (thick) scene.background = fog.color;
    else scene.background = night ? new THREE.Color(0x0b1424) : null;
    sunDirection.copy(direction);
    lightGlow.visible = elevation < 0.25;
  }
  const sunDirection = new THREE.Vector3(0, 1, 0);

  // Layers: what the game moves by and lights with.
  const roadMaterial = new THREE.LineBasicMaterial({ vertexColors: true, fog: false });
  const roadLines = new THREE.LineSegments(new THREE.BufferGeometry(), roadMaterial);
  roadLines.frustumCulled = false;
  roadLines.visible = false;
  scene.add(roadLines);
  const glowMaterial = new THREE.PointsMaterial({
    size: 2.4,
    map: softDisc(),
    vertexColors: true,
    transparent: true,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    fog: false,
  });
  /** Lights show at dusk and by night. */
  const lightGlow = new THREE.Group();
  const lightPoints = new THREE.Points(new THREE.BufferGeometry(), glowMaterial);
  lightPoints.frustumCulled = false;
  lightPoints.visible = false;
  lightGlow.add(lightPoints);
  scene.add(lightGlow);
  function fill(
    object: THREE.LineSegments | THREE.Points,
    read: { positions: Float32Array; colours: Float32Array } | null,
    lift: number,
  ) {
    object.geometry.dispose();
    object.geometry = new THREE.BufferGeometry();
    object.visible = read !== null;
    if (!read) return;
    object.geometry.setAttribute('position', new THREE.BufferAttribute(turned(read.positions, lift), 3));
    object.geometry.setAttribute('color', new THREE.BufferAttribute(read.colours, 3));
  }

  type ShapeLayer = {
    shapes: Shape[];
    load: (shape: Shape) => Promise<string | null>;
    /** By offset; null: being read, or nothing to show. */
    shown: Map<number, THREE.Object3D | null>;
    busy: boolean;
    /** Cast against, never drawn. */
    hidden?: boolean;
  };
  const shapeLayers = new Map<ShapeKind, ShapeLayer>();
  function dropShape(piece: THREE.Object3D | null) {
    if (!piece) return;
    scene.remove(piece);
    piece.traverse((object) => {
      if (!(object instanceof THREE.Mesh)) return;
      const geometry: unknown = object.geometry;
      if (geometry instanceof THREE.BufferGeometry) geometry.dispose();
      const material: unknown = object.material;
      if (material instanceof THREE.Material) material.dispose();
    });
  }
  function setShapes(kind: ShapeKind, shapes: Shape[] | null, load: ShapeLayer['load']) {
    for (const piece of shapeLayers.get(kind)?.shown.values() ?? []) dropShape(piece);
    if (shapes) shapeLayers.set(kind, { shapes, load, shown: new Map(), busy: false });
    else shapeLayers.delete(kind);
  }
  /** Reads the nearest piece missing of each layer; drops the far ones. */
  async function streamShapes(layer: ShapeLayer) {
    const x = camera.position.x;
    const y = -camera.position.z;
    for (const shape of layer.shapes) {
      if (!layer.shown.has(shape.offset) || awayFrom(shape, x, y) < SHAPES_FAR) continue;
      dropShape(layer.shown.get(shape.offset) ?? null);
      layer.shown.delete(shape.offset);
    }
    if (layer.busy) return;
    let next: Shape | null = null;
    let nearest = SHAPES_NEAR;
    for (const shape of layer.shapes) {
      const away = awayFrom(shape, x, y);
      if (away < nearest && !layer.shown.has(shape.offset)) {
        next = shape;
        nearest = away;
      }
    }
    if (!next) return;
    layer.busy = true;
    layer.shown.set(next.offset, null);
    try {
      const glb = await layer.load(next);
      const loaded = glb ? await loadGlb(glb, []) : null;
      const live = (layer === ground || [...shapeLayers.values()].includes(layer)) && layer.shown.has(next.offset);
      if (!loaded || gone() || !live) return;
      if (layer.hidden) {
        loaded.scene.updateMatrixWorld(true);
        loaded.scene.traverse((object) => {
          if (object instanceof THREE.Mesh) object.material = new THREE.MeshBasicMaterial({ side: THREE.DoubleSide });
        });
        layer.shown.set(next.offset, loaded.scene);
        return;
      }
      loaded.scene.traverse((object) => {
        if (!(object instanceof THREE.Mesh)) return;
        const own: unknown = object.material;
        const colour = own instanceof THREE.MeshStandardMaterial ? own.color : new THREE.Color(0xff4fa3);
        // Over what is drawn, see-through: it lies on the very same ground.
        object.material = new THREE.MeshBasicMaterial({
          color: colour,
          transparent: true,
          opacity: 0.45,
          depthWrite: false,
          side: THREE.DoubleSide,
          // Two passes would prepare the material anew for each, every frame.
          forceSinglePass: true,
          polygonOffset: true,
          polygonOffsetFactor: -4,
          polygonOffsetUnits: -4,
        });
        object.renderOrder = 2;
      });
      layer.shown.set(next.offset, loaded.scene);
      scene.add(loaded.scene);
    } catch {
      // A piece that does not read stays out: its neighbours come.
    } finally {
      layer.busy = false;
    }
  }
  light();

  /** The collision near, to walk on: not drawn. */
  let ground: ShapeLayer | null = null;
  let walker: Walker | null = null;
  const caster = new THREE.Raycaster();
  const castGround: Cast = (from, direction, far) => {
    if (!ground) return null;
    caster.set(new THREE.Vector3(...from), new THREE.Vector3(...direction));
    caster.far = far;
    const pieces = [...ground.shown.values()].filter((piece) => piece !== null);
    return caster.intersectObjects(pieces, true)[0]?.distance ?? null;
  };

  let share = 1;
  function resize() {
    const { clientWidth, clientHeight } = host;
    if (clientWidth === 0 || clientHeight === 0) return;
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.5) * share);
    renderer.setSize(clientWidth, clientHeight);
    camera.aspect = clientWidth / clientHeight;
    camera.updateProjectionMatrix();
  }
  const observer = new ResizeObserver(resize);
  observer.observe(host);
  resize();

  type Selected = { model: Model; instance: Instance; info: Picked };
  let selected: Selected | null = null;
  const inspection = new InspectionEdits<Selected>();
  const proxy = new THREE.Object3D();
  scene.add(proxy);
  const transform = new TransformControls(camera, renderer.domElement);
  transform.enabled = false;
  scene.add(transform.getHelper());
  let transformMode: TransformControlsMode | null = null;
  let editingPointer = false;
  function updateMarker() {
    if (!selected) return;
    const matrix = new THREE.Matrix4().fromArray(
      inspection.get(selected.instance.id)?.matrix ?? Array.from(selected.instance.matrix),
    );
    marker.box
      .setFromCenterAndSize(selected.model.centre, new THREE.Vector3().setScalar(selected.model.radius * 1.2))
      .applyMatrix4(matrix);
    marker.visible = !inspection.get(selected.instance.id)?.hidden;
  }
  function attachTransform() {
    transform.detach();
    if (!selected || !transformMode || inspection.get(selected.instance.id)?.hidden) return;
    const matrix = inspection.get(selected.instance.id)?.matrix ?? Array.from(selected.instance.matrix);
    new THREE.Matrix4().fromArray(matrix).decompose(proxy.position, proxy.quaternion, proxy.scale);
    proxy.updateMatrixWorld(true);
    transform.setMode(transformMode);
    transform.attach(proxy);
  }
  transform.addEventListener('objectChange', () => {
    if (!selected) return;
    proxy.updateMatrix();
    if (!inspection.set(selected.instance.id, selected.instance.matrix, proxy.matrix.elements, selected)) return;
    updateMarker();
    onPick({ ...selected.info, x: proxy.position.x, y: -proxy.position.z, z: proxy.position.y });
    update();
  });
  transform.addEventListener('mouseDown', () => {
    editingPointer = true;
    pressed.clear();
  });
  // Keep this flag until our pointerup handler has run: mouseUp precedes that handler.
  // Flying: WASD / ZQSD / arrows to move, Space and C to rise and sink, Shift for speed; drag to look.
  let speed = 25;
  const pressed = new Set<string>();
  const onKeyDown = (event: KeyboardEvent) => {
    if (!active) return;
    if (
      event.target instanceof HTMLElement &&
      event.target.closest('input, textarea, select, [contenteditable="true"]')
    )
      return;
    if (transform.dragging) return;
    pressed.add(event.code);
    if (['Space', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(event.code)) event.preventDefault();
  };
  const onKeyUp = (event: KeyboardEvent) => pressed.delete(event.code);
  window.addEventListener('keydown', onKeyDown);
  window.addEventListener('keyup', onKeyUp);
  let dragging: { x: number; y: number } | null = null;
  /** Where a press began: a release there is a click. */
  let pressedAt: { x: number; y: number } | null = null;
  const onDown = (event: PointerEvent) => {
    if (transform.enabled && (transform.dragging || transform.axis !== null)) {
      editingPointer = true;
      return;
    }
    dragging = { x: event.clientX, y: event.clientY };
    pressedAt = dragging;
    renderer.domElement.setPointerCapture(event.pointerId);
    renderer.domElement.focus();
  };
  const onMove = (event: PointerEvent) => {
    if (editingPointer || transform.dragging || !dragging) return;
    camera.rotation.y -= (event.clientX - dragging.x) * 0.0035;
    camera.rotation.x = Math.min(Math.max(camera.rotation.x - (event.clientY - dragging.y) * 0.0035, -1.5), 1.5);
    dragging = { x: event.clientX, y: event.clientY };
  };
  const onUp = (event: PointerEvent) => {
    dragging = null;
    if (editingPointer) {
      editingPointer = false;
      pressedAt = null;
      return;
    }
    if (pressedAt && Math.hypot(event.clientX - pressedAt.x, event.clientY - pressedAt.y) < 4) pick(event);
    pressedAt = null;
  };
  const raycaster = new THREE.Raycaster();
  const marker = new THREE.Box3Helper(new THREE.Box3(), new THREE.Color('#ff4fa3'));
  marker.visible = false;
  scene.add(marker);
  function pick(event: PointerEvent) {
    const rect = renderer.domElement.getBoundingClientRect();
    raycaster.setFromCamera(
      new THREE.Vector2(
        ((event.clientX - rect.left) / rect.width) * 2 - 1,
        -((event.clientY - rect.top) / rect.height) * 2 + 1,
      ),
      camera,
    );
    const hit = models.pick(raycaster);
    const info = hit ? infos.get(hit.instance.id) : undefined;
    if (hit && info) {
      const matrix = new THREE.Matrix4().fromArray(Array.from(hit.instance.matrix));
      const { centre, radius } = hit.model;
      marker.box
        .setFromCenterAndSize(centre, new THREE.Vector3(1, 1, 1).multiplyScalar(radius * 1.2))
        .applyMatrix4(matrix);
      marker.visible = true;
      const picked = { ...info(), distance: hit.distance };
      selected = { model: hit.model, instance: hit.instance, info: picked };
      attachTransform();
      onPick(picked);
      return;
    }
    marker.visible = false;
    selected = null;
    transform.detach();
    onPick(null);
  }
  const onWheel = (event: WheelEvent) => {
    event.preventDefault();
    speed = Math.min(Math.max(speed * (event.deltaY < 0 ? 1.15 : 1 / 1.15), 2), 400);
  };
  renderer.domElement.addEventListener('pointerdown', onDown);
  renderer.domElement.addEventListener('pointermove', onMove);
  renderer.domElement.addEventListener('pointerup', onUp);
  renderer.domElement.addEventListener('wheel', onWheel, { passive: false });

  function teleport(x: number, y: number, view: { z?: number; yaw?: number; pitch?: number } = {}) {
    camera.position.set(x, view.z ?? source.groundAt(x, y) + 35, -y);
    camera.rotation.set(view.pitch ?? -0.25, view.yaw ?? 0, 0);
    // What was asked for elsewhere can wait.
    models.forget();
  }
  // Streaming.
  let scale = 1;
  let tree: Tree | null = null;
  let expanded = new Uint8Array(0);
  /** Matrices of the nodes drawn so far. */
  const matrices = new Map<number, Float32Array>();
  const cells = new Map<string, CellState>();
  /** When a cell that failed may be asked for again. */
  const retryAt = new Map<string, number>();
  /** What a placement drawn is, by its number, for picking. */
  const infos = new Map<unknown, () => Omit<Picked, 'distance'>>();
  let placements = 0;
  let nextId = 0;
  let fetching: string | null = null;
  let error: string | null = null;
  /** Set when the view goes: work still in flight stops there. */
  const life = { disposed: false };
  const gone = () => life.disposed;
  teleport(start.x, start.y, start);

  function setTree(next: Tree) {
    tree = next;
    expanded = new Uint8Array(next.count);
    // Cells number their placements after the nodes.
    nextId = next.count;
  }

  /** The model of a node: ready to draw, on its way (null), or none ('missing'). */
  function modelOf(node: number): Model | 'missing' | null {
    const model = models.get(tree?.offset[node] ?? -1);
    if (!model || model.state === 'loading') return null;
    return model.state === 'ready' ? model : 'missing';
  }

  function matrixOf(node: number): Float32Array {
    let matrix = matrices.get(node);
    if (!matrix && tree) {
      const { place } = tree;
      const part = (index: number) => place[node * 10 + index] ?? 0;
      matrix = new Float32Array(16);
      new THREE.Matrix4()
        .compose(
          new THREE.Vector3(part(0), part(1), part(2)),
          new THREE.Quaternion(part(3), part(4), part(5), part(6)),
          new THREE.Vector3(part(7), part(8), part(9)),
        )
        .toArray(matrix);
      matrices.set(node, matrix);
    }
    return matrix ?? new Float32Array(16);
  }

  const cellKey = (detail: Detail, column: number, row: number) => `${detail}:${column},${row}`;

  /** Cells drawn up close that are whole, worked out once a round. */
  const whole = new Map<string, boolean>();
  function closeUpReady(node: number): boolean {
    if (!tree) return false;
    const x = tree.place[node * 10] ?? 0;
    const z = tree.place[node * 10 + 2] ?? 0;
    const key = cellKey('high', Math.floor(x / 128), Math.floor(-z / 128));
    let known = whole.get(key);
    if (known === undefined) {
      known = false;
      whole.set(key, known);
    }
    return known;
  }

  // Placements out of sight are left out one by one: through a wider view than the camera's, which turns meanwhile.
  const wide = new THREE.PerspectiveCamera();
  const frustum = new THREE.Frustum();
  const sphere = new THREE.Sphere();
  const spot = new THREE.Vector3();
  function inSight(model: Model, matrix: ArrayLike<number>, distance: number): boolean {
    // The scale, from the first column: near enough for a sphere.
    const size = Math.max(
      Math.hypot(matrix[0] ?? 1, matrix[1] ?? 0, matrix[2] ?? 0),
      Math.hypot(matrix[4] ?? 0, matrix[5] ?? 1, matrix[6] ?? 0),
      Math.hypot(matrix[8] ?? 0, matrix[9] ?? 0, matrix[10] ?? 1),
    );
    const radius = model.radius * size;
    if (radius / Math.max(distance - radius, 0.01) < SEEN) return false;
    const [cx, cy, cz] = [model.centre.x, model.centre.y, model.centre.z];
    sphere.center.set(
      (matrix[0] ?? 0) * cx + (matrix[4] ?? 0) * cy + (matrix[8] ?? 0) * cz + (matrix[12] ?? 0),
      (matrix[1] ?? 0) * cx + (matrix[5] ?? 0) * cy + (matrix[9] ?? 0) * cz + (matrix[13] ?? 0),
      (matrix[2] ?? 0) * cx + (matrix[6] ?? 0) * cy + (matrix[10] ?? 0) * cz + (matrix[14] ?? 0),
    );
    sphere.radius = radius;
    return frustum.intersectsSphere(sphere);
  }

  /** Works out what is drawn from here, and what is missing. */
  function update() {
    if (!active || !tree) return;
    sun.shadow.needsUpdate = true;
    wide.copy(camera);
    wide.fov = Math.min(camera.fov + 30, 130);
    wide.far = camera.far;
    wide.updateProjectionMatrix();
    wide.updateMatrixWorld(true);
    frustum.setFromProjectionMatrix(
      new THREE.Matrix4().multiplyMatrices(wide.projectionMatrix, wide.matrixWorldInverse),
    );
    whole.clear();
    models.forget();
    infos.clear();
    const { offset, level } = tree;
    // Cells first: whether everything seen from here of each is there.
    for (const [key, { parts }] of cells) {
      if (!parts) continue;
      let all = true;
      for (const item of parts) {
        item.away = spot.set(item.x, item.y, item.z).distanceTo(camera.position);
        const { part, away } = item;
        if (away > part.far * scale || away < part.near * scale) continue;
        const state = models.get(part.model)?.state;
        if (state === 'ready' || state === 'missing') continue;
        all = false;
        models.want(part.model, away, false);
      }
      whole.set(key, all);
    }
    const draw = (model: Model, instance: Instance, info: () => Omit<Picked, 'distance'>) => {
      if (inspection.get(instance.id)) return;
      model.next.push(instance);
      infos.set(instance.id, info);
    };
    select(tree, camera.position, scale, expanded, {
      ready: (node) => modelOf(node) !== null,
      want: (node, priority, fallback) => {
        // Load near the camera first; distant skyline models must not hold up local detail.
        models.want(offset[node] ?? -1, priority, (level[node] ?? 0) >= 2, fallback);
      },
      closeUpReady,
      show: (node, distance) => {
        const model = modelOf(node);
        if (!model || model === 'missing') return;
        const matrix = matrixOf(node);
        if (!inSight(model, matrix, distance)) return;
        draw(model, { id: node, matrix }, () => ({
          name: model.name,
          x: matrix[12] ?? 0,
          y: -(matrix[14] ?? 0),
          z: matrix[13] ?? 0,
          detail: detailOf(level[node] ?? 0),
        }));
      },
    });
    for (const { parts, detail } of cells.values()) {
      for (const { part, instance, x, y, z, away } of parts ?? []) {
        if (away > part.far * scale || away < part.near * scale) continue;
        // Its stand-in is still drawn.
        if (part.parent !== null && expanded[part.parent] !== 1) continue;
        const model = models.get(part.model);
        if (model?.state !== 'ready' || !inSight(model, instance.matrix, away)) continue;
        draw(model, instance, () => ({ name: model.name, x, y: -z, z: y, detail }));
      }
    }
    for (const [id, change] of inspection.entries()) {
      const { info } = change.context;
      const model = models.get(change.context.model.key);
      if (!model || model.state !== 'ready') continue;
      change.context.model = model;
      model.seen = performance.now();
      if (change.hidden || !inSight(model, change.matrix, 0)) continue;
      model.next.push({ id, matrix: change.matrix });
      infos.set(id, () => ({
        ...info,
        x: change.matrix[12] ?? 0,
        y: -(change.matrix[14] ?? 0),
        z: change.matrix[13] ?? 0,
      }));
    }
    models.flush(performance.now());
    placements = infos.size;
  }

  const awayFromCell = (cell: { column: number; row: number; size: number }) => {
    const x = camera.position.x;
    const y = -camera.position.z;
    const dx = Math.max(cell.column * cell.size - x, 0, x - (cell.column + 1) * cell.size);
    const dy = Math.max(cell.row * cell.size - y, 0, y - (cell.row + 1) * cell.size);
    return Math.hypot(dx, dy);
  };

  /** Reads the nearest cell missing, one at a time; drops the far ones. */
  async function askCell() {
    for (const [key, cell] of cells) {
      const kind = CELLS.find((item) => item.detail === cell.detail);
      const pinned = cell.parts?.some(
        ({ instance }) => inspection.get(instance.id) || selected?.instance.id === instance.id,
      );
      if (cell.parts && kind && !pinned && awayFromCell(cell) > kind.drop * Math.max(scale, 1)) cells.delete(key);
    }
    if (fetching || !tree || gone()) return;
    const now = performance.now();
    for (const { detail, size, within } of CELLS) {
      const reach = within * (detail === 'high' ? scale : 1);
      const [column, row] = [Math.floor(camera.position.x / size), Math.floor(-camera.position.z / size)];
      const rings = Math.ceil(reach / size);
      let nearest: { column: number; row: number; size: number } | null = null;
      for (let dx = -rings; dx <= rings; dx++) {
        for (let dy = -rings; dy <= rings; dy++) {
          const cell = { column: column + dx, row: row + dy, size };
          const key = cellKey(detail, cell.column, cell.row);
          if (cells.has(key) || (retryAt.get(key) ?? 0) > now || awayFromCell(cell) > reach) continue;
          if (!nearest || awayFromCell(cell) < awayFromCell(nearest)) nearest = cell;
        }
      }
      if (nearest) {
        await readCell(nearest.column, nearest.row, size, detail);
        return;
      }
    }
  }

  async function readCell(column: number, row: number, size: number, detail: Detail) {
    const key = cellKey(detail, column, row);
    const state: CellState = { column, row, size, detail, parts: null };
    cells.set(key, state);
    fetching = { high: 'close up', low: 'the district', far: 'the skyline' }[detail];
    try {
      const json: unknown = await source.cell(column, row, size, detail);
      const list: unknown = typeof json === 'object' && json !== null ? Reflect.get(json, 'models') : null;
      if (gone()) return;
      state.parts = (Array.isArray(list) ? list : []).filter(isCellPart).map((part) => ({
        part,
        instance: { id: nextId++, matrix: part.matrix },
        x: part.matrix[12] ?? 0,
        y: part.matrix[13] ?? 0,
        z: part.matrix[14] ?? 0,
        away: Infinity,
      }));
      error = null;
    } catch (failure) {
      error = String(failure);
      cells.delete(key);
      // Not again at once: the cells after it get their turn.
      retryAt.set(key, performance.now() + 30_000);
    } finally {
      fetching = null;
    }
  }

  const streamer = window.setInterval(() => {
    if (!active) return;
    update();
    models.pump();
    void askCell();
    for (const layer of shapeLayers.values()) void streamShapes(layer);
    if (ground) void streamShapes(ground);
  }, 160);

  let last = performance.now();
  let frames = 0;
  let fps = 0;
  let fpsAt = last;
  let statusAt = 0;
  let moving = false;
  const forward = new THREE.Vector3();
  const right = new THREE.Vector3();
  const shadowAt = new THREE.Vector3();
  const towardsSun = new THREE.Quaternion();
  function render(now: number) {
    const delta = Math.min((now - last) / 1000, 0.1);
    last = now;
    const step = speed * delta * (pressed.has('ShiftLeft') || pressed.has('ShiftRight') ? 4 : 1);
    camera.getWorldDirection(forward);
    right.crossVectors(forward, camera.up).normalize();
    const move = (keys: string[]) => keys.some((key) => pressed.has(key));
    const along = Number(move(['KeyW', 'KeyZ', 'ArrowUp'])) - Number(move(['KeyS', 'ArrowDown']));
    const aside = Number(move(['KeyD', 'ArrowRight'])) - Number(move(['KeyA', 'KeyQ', 'ArrowLeft']));
    if (walker) {
      // A brisk walk, a run with Shift; on the flat, whatever the camera looks at.
      const pace = (pressed.has('ShiftLeft') || pressed.has('ShiftRight') ? 7 : 2.5) * delta;
      const flat = new THREE.Vector2(forward.x, forward.z).normalize();
      const side = new THREE.Vector2(right.x, right.z).normalize();
      const going = flat.multiplyScalar(along).addScaledVector(side, aside);
      if (going.lengthSq() > 0) going.normalize().multiplyScalar(pace);
      walker = walk(walker, going.x, going.y, delta, castGround);
      camera.position.set(walker.x, walker.y, walker.z);
    } else {
      camera.position.addScaledVector(forward, step * along);
      camera.position.addScaledVector(right, step * aside);
      if (move(['Space', 'KeyE'])) camera.position.y += step;
      if (move(['KeyC', 'ControlLeft'])) camera.position.y -= step;
    }
    moving ||= along !== 0 || aside !== 0 || dragging !== null;
    // Moved by whole texels of its map, or the edges of shadows would crawl as one flies.
    const texel = (SHADOW_REACH * 2) / SHADOW_MAP;
    shadowAt.copy(camera.position).applyQuaternion(towardsSun.setFromUnitVectors(sunDirection, UP).invert());
    shadowAt.set(Math.round(shadowAt.x / texel) * texel, shadowAt.y, Math.round(shadowAt.z / texel) * texel);
    shadowAt.applyQuaternion(towardsSun.invert());
    if (!sun.target.position.equals(shadowAt)) sun.shadow.needsUpdate = true;
    sun.target.position.copy(shadowAt);
    sun.position.copy(shadowAt).addScaledVector(sunDirection, SHADOW_DEPTH / 2);
    sun.target.updateMatrixWorld();
    sky.position.copy(camera.position);
    const clouds = sky.material.uniforms['time'];
    if (clouds) clouds.value = now / 1000;
    sea.follow(camera, now / 1000);
    // The clouds drift: the mirrored sky is drawn again now and then.
    if (now - skyDrawnAt > 4000) {
      skyDrawnAt = now;
      sea.mirrorSky(renderer, scene, camera.position);
    }
    renderer.render(scene, camera);
    frames++;
    if (now - fpsAt > 1000) {
      fps = Math.round((frames * 1000) / (now - fpsAt));
      frames = 0;
      fpsAt = now;
      const next = nextShare(share, fps, moving);
      moving = false;
      if (next !== share) {
        share = next;
        resize();
      }
    }
    if (now - statusAt > 250) {
      statusAt = now;
      const heading = ((((-camera.rotation.y * 180) / Math.PI) % 360) + 360) % 360;
      const counts = models.counts;
      onStatus({
        x: camera.position.x,
        y: -camera.position.z,
        z: camera.position.y,
        heading,
        fps,
        models: counts.ready,
        placed: placements,
        waiting: counts.waiting,
        calls: counts.calls,
        fetching,
        inspectionChanges: inspection.size,
        error: error ?? models.error,
      });
    }
  }
  const framesLoop = frameLoop(render);
  framesLoop.setActive(true);

  const handle: WorldHandle = {
    invalidateModels(keys) {
      if (selected && keys.includes(selected.model.key)) {
        handle.unpick();
        onPick(null);
      }
      models.invalidate(keys);
    },
    setActive(shown) {
      if (life.disposed || active === shown) return;
      active = shown;
      models.setActive(shown);
      pressed.clear();
      dragging = null;
      pressedAt = null;
      editingPointer = false;
      transform.enabled = shown && transformMode !== null;
      framesLoop.setActive(shown);
      if (shown) {
        last = performance.now();
        fpsAt = last;
        frames = 0;
        resize();
      }
    },
    setTime,
    setWater(shown) {
      waterShown = shown;
      sea.mesh.visible = shown && scene.overrideMaterial === null;
    },
    setMode,
    setWeather,
    setShadows(shown) {
      renderer.shadowMap.enabled = shown;
      sun.castShadow = shown;
      sun.shadow.needsUpdate = true;
    },
    setWalking(shapes, load) {
      for (const piece of ground?.shown.values() ?? []) dropShape(piece);
      ground = shapes ? { shapes, load, shown: new Map(), busy: false, hidden: true } : null;
      walker = shapes ? { x: camera.position.x, y: camera.position.y, z: camera.position.z, vy: 0 } : null;
      camera.fov = shapes ? 65 : 70;
      camera.updateProjectionMatrix();
    },
    async bench() {
      const views: [string, number, number, number, number, number][] = [
        ['street', 1890, 1600, 8, 0.3, 0.02],
        ['roofs', 1960, 1500, 140, 0.5, -0.2],
        ['beach', 2330, 1480, 46, 1.25, -0.12],
        ['high', 2000, 1000, 600, 0.5, -0.5],
      ];
      const out: { view: string; fps: number; slow: number }[] = [];
      for (const [view, x, y, z, yaw, pitch] of views) {
        teleport(x, y, { z, yaw, pitch });
        // What the view needs, at most half a minute.
        for (let wait = 0; wait < 60 && (models.counts.waiting > 0 || fetching); wait++) {
          await new Promise((resolve) => setTimeout(resolve, 500));
        }
        const times: number[] = [];
        let before = performance.now();
        await new Promise<void>((resolve) => {
          const sample = (at: number) => {
            times.push(at - before);
            before = at;
            camera.rotation.y += 0.004;
            if (times.length < 240) requestAnimationFrame(sample);
            else resolve();
          };
          requestAnimationFrame(sample);
        });
        const sorted = [...times].sort((a, b) => a - b);
        const mean = times.reduce((sum, time) => sum + time, 0) / times.length;
        out.push({
          view,
          fps: Math.round(1000 / mean),
          slow: Math.round(sorted[Math.floor(sorted.length * 0.95)] ?? 0),
        });
      }
      return out;
    },
    setRoads: (buffer) => fill(roadLines, buffer ? readRoads(buffer, true) : null, 0.6),
    setLights: (buffer) => fill(lightPoints, buffer ? readLights(buffer, true) : null, 0),
    setShapes,
    setTree,
    unpick() {
      marker.visible = false;
      selected = null;
      transform.detach();
    },
    setTransformMode(mode) {
      transformMode = mode;
      transform.enabled = active && mode !== null;
      attachTransform();
    },
    resetSelected() {
      if (!selected) return;
      const change = inspection.get(selected.instance.id);
      const original = inspection.reset(selected.instance.id);
      if (original) selected.instance = { id: selected.instance.id, matrix: original };
      if (change) selected.info = change.context.info;
      attachTransform();
      updateMarker();
      update();
      onPick(selected.info);
    },
    resetInspection() {
      inspection.clear();
      selected = null;
      transform.detach();
      marker.visible = false;
      update();
      onPick(null);
    },
    hideSelected() {
      if (!selected) return;
      const id = selected.instance.id;
      const matrix = inspection.get(id)?.matrix ?? selected.instance.matrix;
      inspection.set(id, selected.instance.matrix, matrix, selected);
      inspection.hide(id);
      transform.detach();
      marker.visible = false;
      update();
    },
    view: () => ({
      x: camera.position.x,
      y: -camera.position.z,
      z: camera.position.y,
      yaw: camera.rotation.y,
      pitch: camera.rotation.x,
    }),
    capturable: {
      canvas: renderer.domElement,
      picture: () => pictureOf(renderer.domElement, () => renderer.render(scene, camera)),
    },
    setSpeed(next) {
      speed = next;
    },
    setDetail(next) {
      scale = Math.min(Math.max(next, 0.25), 4);
    },
    teleport,
    dispose() {
      life.disposed = true;
      framesLoop.dispose();
      window.clearInterval(streamer);
      observer.disconnect();
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      transform.dispose();
      inspection.clear();
      models.dispose();
      sea.dispose();
      for (const piece of ground?.shown.values() ?? []) dropShape(piece);
      for (const layer of shapeLayers.values()) for (const piece of layer.shown.values()) dropShape(piece);
      roadLines.geometry.dispose();
      roadMaterial.dispose();
      lightPoints.geometry.dispose();
      glowMaterial.map?.dispose();
      glowMaterial.dispose();
      clay.dispose();
      wire.dispose();
      marker.dispose();
      renderer.dispose();
      renderer.domElement.remove();
    },
  };
  if (import.meta.env.DEV) Reflect.set(window, '__world', { renderer, scene, sun, handle });
  return handle;
}
