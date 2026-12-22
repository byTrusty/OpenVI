import { invoke } from '@tauri-apps/api/core';

export type ModPackInfo = {
  title: string;
  entries: { name: string; title: string; kind: string; enabled: boolean; size: number }[];
  conflicts: string[];
  bytes: number;
};
export function inspectModPack(game: string, runner: string, source: string): Promise<ModPackInfo> {
  return invoke('mod_pack_inspect', { game, runner, source });
}
export function exportModPack(
  game: string,
  runner: string,
  destination: string,
  title: string,
  items: { id: string; title: string }[],
): Promise<void> {
  return invoke('mod_pack_export', { game, runner, destination, title, items });
}
