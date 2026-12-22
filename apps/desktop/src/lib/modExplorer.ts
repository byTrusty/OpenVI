import type { Entry, Listing } from './fs';
import { groupedMods, type ModOrganization } from './modOrganization.ts';
import type { ModEntry } from './mods';

export const modsPath = 'openvi-mods://';
export const isModsPath = (path: string) => path.startsWith(modsPath);
const folder = (name: string, path: string, items: number): Entry => ({ name, path, kind: 'folder', size: 0, items });
export const modsRoot = (count: number): Entry => folder('Mods', modsPath, count);
export const modFileId = (path: string): string | null => {
  if (!path.startsWith(`${modsPath}asset/`)) return null;
  try {
    return decodeURIComponent(path.slice(`${modsPath}asset/`.length));
  } catch {
    return null;
  }
};
export function modsListings(
  game: string,
  gameName: string,
  entries: ModEntry[],
  organization: ModOrganization,
): Record<string, Listing> {
  const crumbs = [
    { name: gameName, path: game },
    { name: 'Mods', path: modsPath },
  ];
  const listings: Record<string, Listing> = {};
  const groups = groupedMods(entries, organization, {}, '');
  const folders: Entry[] = [];
  const files = (mods: ModEntry[]): Entry[] =>
    mods.map((entry) => ({
      name: entry.relative?.split(/[\\/]/).at(-1) ?? entry.name,
      path: `${modsPath}asset/${encodeURIComponent(entry.id)}`,
      kind: 'file',
      size: entry.size,
      items: null,
      typeName: `${entry.kind === 'texture' ? 'Texture override' : 'Native asset'} · ${entry.enabled ? 'Enabled' : 'Disabled'}`,
    }));
  for (const group of groups) {
    if (group.id && group.entries.length) {
      const path = `${modsPath}group/${encodeURIComponent(group.id)}`;
      folders.push(folder(group.title, path, group.entries.length));
      listings[path] = { path, crumbs: [...crumbs, { name: group.title, path }], entries: files(group.entries) };
    } else if (!group.id) {
      for (const entry of group.entries) {
        const path = `${modsPath}item/${encodeURIComponent(entry.id)}`;
        folders.push(folder(organization.items[entry.id]?.title || entry.pack?.itemTitle || entry.name, path, 1));
        listings[path] = { path, crumbs: [...crumbs, { name: entry.name, path }], entries: files([entry]) };
      }
    }
  }
  listings[modsPath] = { path: modsPath, crumbs, entries: folders };
  return listings;
}
