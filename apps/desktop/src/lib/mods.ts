import { invoke } from '@tauri-apps/api/core';

export type ModEntry = {
  pack?: { id: string; title: string; itemTitle: string };
  id: string;
  name: string;
  relative?: string;
  kind: 'asset' | 'texture' | 'script';
  detail: string;
  enabled: boolean;
  size: number;
};
export type ModEnvironment = {
  runner: string;
  mods: string;
  stream: string;
  scripts: string;
  textures: string;
  log: string;
  logExists: boolean;
  ready: boolean;
  canAutoSetup: boolean;
  conflicts: string[];
  pending: string[];
  entries: ModEntry[];
};
export type ModelImportSource = { path: string; member?: string };
export type ModSelection = { id: string; runner: string };
export type ModPreview = {
  title: string;
  enabled: boolean;
  choices: { key: string; name: string; member: string | null; lod: number }[];
  selected: string | null;
  path: string | null;
  image: string | null;
  width: number | null;
  height: number | null;
  text: string | null;
  warnings: string[];
  fittedModels: string[];
};
export function modPreview(game: string, runner: string, id: string, selection: string | null): Promise<ModPreview> {
  return invoke('mod_preview', { game, runner, id, selection });
}
export const modRunnerKey = 'openvi.modRunner';
declare global {
  interface WindowEventMap {
    'openvi-mods-changed': CustomEvent;
    'openvi-import-texture': CustomEvent<{ key: string; normal: boolean }>;
    'openvi-import-model': CustomEvent<{ model: string; modelSource?: ModelImportSource }>;
  }
}
export function requestTextureImport(key: string, normal: boolean) {
  window.dispatchEvent(new CustomEvent('openvi-import-texture', { detail: { key, normal } }));
}
export function requestModelImport(model: string, modelSource?: ModelImportSource) {
  window.dispatchEvent(new CustomEvent('openvi-import-model', { detail: { model, modelSource } }));
}
export function modEnvironment(game: string, runner: string): Promise<ModEnvironment> {
  return invoke('mod_environment', { game, runner });
}

export type MapModPreview = { changed: number[]; models: number; textures: number; warnings: string[] };
export function mapModPreview(game: string, view: string, enabled: boolean): Promise<MapModPreview> {
  return invoke('mod_map_preview', { game, view, enabled, runner: localStorage.getItem(modRunnerKey) || null });
}
export function notifyModChanges() {
  window.dispatchEvent(new CustomEvent('openvi-mods-changed'));
}
