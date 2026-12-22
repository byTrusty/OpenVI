import type { Entry, Listing } from './fs';

export type ResourceLabel = { offset: number; name: string; folders: string[]; description: string };
export type ResourceGuide = { labels: ResourceLabel[] };
const PREFIX = 'openvi-resources://';

export function resourceArchive(path: string): string | null {
  if (!path.startsWith(PREFIX)) return null;
  try {
    return decodeURIComponent(path.slice(PREFIX.length).split('/')[0] ?? '');
  } catch {
    return null;
  }
}

function folderPath(archive: string, parts: string[]): string {
  return `${PREFIX}${encodeURIComponent(archive)}/${parts.map(encodeURIComponent).join('/')}`;
}

function category(entry: Entry): string {
  const type = entry.typeName ?? '';
  if (/Drawable|Fragment|Object/.test(type)) return 'Models';
  if (/Texture|Image/.test(type)) return 'Textures';
  if (/Audio|Wave/.test(type)) return 'Audio';
  if (/Metadata|XML|Text/.test(type)) return 'Data';
  return 'Other resources';
}

/** Browsing folders derived from content. Each leaf keeps its original native resource path. */
export function resourceListings(source: Listing, guide: ResourceGuide): Record<string, Listing> {
  const labels = new Map(guide.labels.map((label) => [label.offset, label]));
  const root: Listing = { ...source, entries: [] };
  const listings: Record<string, Listing> = { [source.path]: root };
  function ensure(parts: string[]): Listing {
    if (!parts.length) return root;
    const path = folderPath(source.path, parts);
    if (listings[path]) return listings[path];
    const parent = ensure(parts.slice(0, -1));
    const name = parts.at(-1) ?? 'Resources';
    const next = { path, crumbs: [...parent.crumbs, { name, path }], entries: [] };
    listings[path] = next;
    parent.entries.push({ name, path, kind: 'folder', size: 0, items: 0 });
    return next;
  }
  const all: Entry[] = [];
  const unnamedCounts = new Map<string, number>();
  for (const entry of source.entries) {
    const label = entry.offset === undefined ? undefined : labels.get(entry.offset);
    const type = entry.typeName ?? 'Resource';
    const unidentified = /^0x[0-9a-f]+$/i.test(entry.name);
    const sequence = (unnamedCounts.get(type) ?? 0) + 1;
    if (unidentified) unnamedCounts.set(type, sequence);
    let shown = entry;
    if (label) shown = { ...entry, name: label.name, originalName: entry.name, description: label.description };
    else if (unidentified)
      shown = {
        ...entry,
        name: `${type} resource ${sequence}`,
        originalName: entry.name,
        description: 'Original name has not been recovered. Native type and source identifier are retained in details.',
      };
    ensure(label?.folders.length ? label.folders : [category(entry)]).entries.push(shown);
    all.push(shown);
  }
  ensure(['All resources']).entries = all;
  for (const listing of Object.values(listings)) {
    listing.entries.sort(
      (a, b) =>
        Number(b.kind === 'folder') - Number(a.kind === 'folder') ||
        a.name.localeCompare(b.name, undefined, { numeric: true }) ||
        a.path.localeCompare(b.path),
    );
    for (const entry of listing.entries)
      if (entry.kind === 'folder') entry.items = listings[entry.path]?.entries.length ?? 0;
  }
  return listings;
}

export function resourceParent(listings: Record<string, Listing>, path: string): string | null {
  return (
    Object.values(listings).find(
      (listing) =>
        listing.crumbs.at(-1)?.name !== 'All resources' && listing.entries.some((entry) => entry.path === path),
    )?.path ?? null
  );
}

export function filterResources(
  listing: Listing | null,
  listings: Record<string, Listing>,
  entries: Entry[],
  query: string,
): Entry[] {
  const q = query.trim().toLowerCase();
  if (!q) return entries;
  const found = new Map<string, Entry>();
  const matches = (entry: Entry) =>
    [entry.name, entry.originalName, entry.description, entry.offset?.toString(16)].some((value) =>
      value?.toLowerCase().includes(q),
    );
  function visit(all: Entry[]) {
    for (const entry of all) {
      const child = listings[entry.path];
      if (entry.kind === 'folder' && child) visit(child.entries);
      else if (matches(entry)) found.set(entry.path, entry);
    }
  }
  if (listing && listings[listing.path]) visit(entries);
  else for (const entry of entries) if (matches(entry)) found.set(entry.path, entry);
  return [...found.values()];
}
