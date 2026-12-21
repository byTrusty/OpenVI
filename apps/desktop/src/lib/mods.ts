import { invoke } from '@tauri-apps/api/core';

export type ModEntry = {
  id: string;
  name: string;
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
  conflicts: string[];
  pending: string[];
  entries: ModEntry[];
};
export type ModelImportSource = { path: string; member?: string };
export const modRunnerKey = 'openvi.modRunner';
declare global {
  interface WindowEventMap {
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
