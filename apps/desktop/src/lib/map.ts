import { invoke } from '@tauri-apps/api/core';

import { modRunnerKey } from './mods';
import type { Weather } from './weather';

export type MapSummary = {
  entities: number;
  models: number;
  files: number;
  /** `[min x, min y, max x, max y]`, metres. */
  bounds: [number, number, number, number];
};

/** An interior (a building's inside) placed in the world. */
export type Interior = {
  name: string;
  /** RAGE world space, metres. */
  position: [number, number, number];
  /** Hash of its archetype, and the map file that defines it (an offset in levels.rpf). */
  archetype: number;
  definition: number | null;
  rooms: number;
  entities: number;
  /** Entity sets: optional states (a shop open or closed…). */
  sets: number;
  /** Whether its definition was found. */
  defined: boolean;
};

export type MapInfo = { summary: MapSummary; models: string[]; interiors: Interior[] };

/** The map is large (tens of MB): fetched once per game folder per session. */
const infos = new Map<string, Promise<MapInfo>>();
const buffers = new Map<string, Promise<ArrayBuffer>>();

function cached<T>(memory: Map<string, Promise<T>>, root: string, load: () => Promise<T>): Promise<T> {
  let pending = memory.get(root);
  if (!pending) {
    pending = load();
    pending.catch(() => memory.delete(root));
    memory.set(root, pending);
  }
  return pending;
}

/** The map of `root` (the first call reads every map file of levels.rpf: a few minutes). */
export function mapInfo(root: string): Promise<MapInfo> {
  return cached(infos, root, () => invoke<MapInfo>('map_info', { root }));
}

/** The map's entities: 16 bytes each (x, y, z as f32, model index as u32). */
export function mapPoints(root: string): Promise<ArrayBuffer> {
  return cached(buffers, root, () => invoke<ArrayBuffer>('map_points', { root }));
}

/** An area of the map put together in 3D. */
export type MapArea = { manifest: string; entities: number; models: number; missing: number };

/** The area within `radius` metres of `(x, y)` in 3D (its models are exported the first time: a minute or more). */
export function mapArea(root: string, x: number, y: number, radius: number): Promise<MapArea> {
  return invoke<MapArea>('map_area_preview', {
    root,
    x,
    y,
    radius,
    runner: localStorage.getItem(modRunnerKey) || null,
  });
}

/** How detailed a cell is: up close, from a few hundred metres, from kilometres. */
export type Detail = 'high' | 'low' | 'far';

/** The world's tree of stand-ins (see `readTree`); the first time links the whole map: several minutes. */
export function worldTree(root: string, view: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>('world_tree', { root, view });
}

/** Models of the world baked for the GPU, by key; `far` ones with smaller textures (read by `worldModels.ts`). */
export function worldModels(root: string, view: string, keys: number[], far: boolean[]): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>('world_models', { root, view, keys, far });
}

/** Baked textures, by key: each its size, then its bytes. */
export function worldTextures(root: string, view: string, keys: string[]): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>('world_textures', { root, view, keys });
}

/** Fresh placements for a world cell, returned directly without a disk manifest. */
export async function mapCell(
  root: string,
  column: number,
  row: number,
  size: number,
  detail: Detail,
): Promise<unknown> {
  return invoke<unknown>('world_cell', { root, column, row, size, detail });
}

export function releaseWorld(view: string): Promise<void> {
  return invoke('release_world', { view });
}

const roadBuffers = new Map<string, Promise<ArrayBuffer>>();
const lightBuffers = new Map<string, Promise<ArrayBuffer>>();

/** The map's roads: 28 bytes a segment (both ends as f32 x, y, z, then the kind as u32; see {@link roadKind}). */
export function mapRoads(root: string): Promise<ArrayBuffer> {
  return cached(roadBuffers, root, () => invoke<ArrayBuffer>('map_roads', { root }));
}

/** The map's lights: 16 bytes each (x, y, z as f32, then the colour: 0xRRGGBB, bit 24 for night only). */
export function mapLights(root: string): Promise<ArrayBuffer> {
  return cached(lightBuffers, root, () => invoke<ArrayBuffer>('map_lights', { root }));
}

/** Where the world's height map lies: `[min x, min y, max x, max y]`, and its lowest and highest, metres. */
export type Ground = {
  bounds: [number, number, number, number];
  heights: [number, number];
  width: number;
  height: number;
};

/** The height map, and its picture (lit from the side, north up) as an object URL; revoke it when done. */
export async function mapGround(root: string): Promise<{ ground: Ground; url: string }> {
  const [ground, bytes] = await Promise.all([
    invoke<Ground>('map_ground', { root }),
    invoke<ArrayBuffer>('map_ground_image', { root }),
  ]);
  return { ground, url: URL.createObjectURL(new Blob([bytes], { type: 'image/png' })) };
}

/** A grid the game streams the world by: the side of a cell (metres) and south-west corners (in cells). */
export type Grid = { cell: number; cells: [number, number][] };

export function mapGrids(root: string): Promise<Grid[]> {
  return invoke<Grid[]>('map_grids', { root });
}

export type ShapeKind = 'collision' | 'navigation';

/** A piece of the world's collision or navigation mesh, and the box it covers (RAGE space, metres). */
export type Shape = { offset: number; min: [number, number, number]; max: [number, number, number] };

const shapeLists = new Map<string, Promise<Shape[]>>();

/** Every piece of `kind` (the first call reads the head of each: a minute or so). */
export function mapShapes(root: string, kind: ShapeKind): Promise<Shape[]> {
  return cached(shapeLists, `${kind}:${root}`, async () => {
    const view = new DataView(await invoke<ArrayBuffer>('map_shapes', { root, kind }));
    return Array.from({ length: Math.floor(view.byteLength / 32) }, (_, index) => {
      const start = index * 32;
      const three = (from: number): [number, number, number] => [
        view.getFloat32(start + from, true),
        view.getFloat32(start + from + 4, true),
        view.getFloat32(start + from + 8, true),
      ];
      return { offset: view.getFloat64(start, true), min: three(8), max: three(20) };
    });
  });
}

/** The mesh of a piece, as a GLB in world space; null when it has none. */
export async function mapShape(root: string, kind: ShapeKind, offset: number): Promise<string | null> {
  const separator = root.includes('\\') ? '\\' : '/';
  const archive = kind === 'collision' ? 'levels.rpf' : 'navmeshes.rpf';
  const path = `${root.replace(/[\\/]$/, '')}${separator}${archive}#${offset.toString(16)}`;
  const found = await invoke<{ glb: string } | null>('object_preview', { root, path });
  return found?.glb ?? null;
}

const weatherLists = new Map<string, Promise<Weather[]>>();

/** The game's weathers, in its order. */
export function mapWeathers(root: string): Promise<Weather[]> {
  return cached(weatherLists, root, () => invoke<Weather[]>('map_weathers', { root }));
}

/** A room or an entity set of an interior. */
export type InteriorPart = { name: string; entities: number };

/** An interior put together in 3D, in its own space. */
export type InteriorScene = {
  manifest: string;
  entities: number;
  models: number;
  missing: number;
  rooms: InteriorPart[];
  /** Its optional states; the ones asked for are in the scene. */
  sets: InteriorPart[];
};

/** The interior `archetype`, with the entity sets `sets` (indices); its models are exported the first time. */
export function interiorScene(
  root: string,
  definition: number,
  archetype: number,
  sets: number[],
): Promise<InteriorScene> {
  return invoke<InteriorScene>('interior_preview', { root, definition, archetype, sets });
}

/** Entry `index` of a typed array (0 past its end). */
export function at(array: Float32Array | Uint32Array, index: number): number {
  return array[index] ?? 0;
}
