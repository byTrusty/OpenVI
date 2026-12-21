import { invoke } from '@tauri-apps/api/core';

import type { Entry } from './fs';

/** The GLB file of the model resource at `path` (`<archive>#<offset>`), exported on first use. */
export function modelPreview(root: string, path: string, member: string | null = null): Promise<string> {
  return invoke<string>('model_preview', { root, path, member });
}

/** The GLB file of vehicle `name` in configuration `config`, wheels fitted (scans levels.rpf first if needed). */
export function vehiclePreview(root: string, name: string, config: number): Promise<string> {
  return invoke<string>('vehicle_preview', { root, name, config });
}

/** The vehicle's original _hi model in levels.rpf, falling back to its base model. Accepts a name or model hash. */
export function vehicleModelPreview(root: string, name: string): Promise<string> {
  return invoke<string>('vehicle_model_preview', { root, name });
}

/** One texture slot of a material, as the exporter resolved it. */
export type TextureSlot = {
  slot: string;
  textureHash: string | null;
  role: string | null;
  /** `ok`, `not in any ttpf store` (its store is missing or incomplete), `embedded in the model`... */
  status: string;
  /** The decoded PNG on disk, when there is one. */
  file: string | null;
  width: number | null;
  height: number | null;
  format: string | null;
};

export type MaterialReport = { index: number; shader: string; class: string | null; textures: TextureSlot[] };

/** The materials of the exported GLB `glb`, each texture with its status. */
export function modelMaterials(glb: string): Promise<MaterialReport[]> {
  return invoke<MaterialReport[]>('model_materials', { glb });
}

export type FoundModel = { entry: Entry; member: string | null; container: string | null };
export function findModel(root: string, name: string): Promise<FoundModel | null> {
  return invoke('model_lookup', { root, name });
}

export type LodList = { models: FoundModel[]; total: number; unavailable: string[] };
export function lodModels(root: string, filter: string): Promise<LodList> {
  return invoke('model_lods', { root, filter });
}

export function modelMembers(root: string, filter: string): Promise<LodList> {
  return invoke('model_members', { root, filter });
}

/** Named members belonging to this exact resource, without exporting a group preview. */
export function modelGroupMembers(root: string, path: string): Promise<string[]> {
  return invoke('model_group_members', { root, path });
}
