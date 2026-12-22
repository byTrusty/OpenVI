import type { ModEntry } from './mods';

export type ModOrganization = {
  groups: { id: string; title: string }[];
  items: Record<string, { title?: string; group?: string }>;
  order: string[];
  sort: 'manual' | 'name' | 'kind';
};
export const emptyOrganization = (): ModOrganization => ({ groups: [], items: {}, order: [], sort: 'manual' });
export const organizationKey = (game: string, runner: string) =>
  `openvi.modOrganization.v1:${game.toLowerCase()}:${runner.toLowerCase()}`;

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}
export function readOrganization(text: string | null): ModOrganization {
  try {
    const source: unknown = JSON.parse(text ?? 'null');
    if (!record(source)) return emptyOrganization();
    const groups = Array.isArray(source.groups)
      ? source.groups
          .filter(
            (g: unknown): g is { id: string; title: string } =>
              record(g) && typeof g.id === 'string' && typeof g.title === 'string',
          )
          .map((g) => ({ id: g.id, title: g.title.trim().slice(0, 80) }))
          .filter((g) => g.id && g.title)
      : [];
    const ids = new Set(groups.map((g) => g.id));
    const items: ModOrganization['items'] = {};
    for (const [id, item] of Object.entries(record(source.items) ? source.items : {})) {
      if (!record(item)) continue;
      items[id] = {
        title: typeof item.title === 'string' ? item.title.trim().slice(0, 100) : undefined,
        group: typeof item.group === 'string' && ids.has(item.group) ? item.group : undefined,
      };
    }
    return {
      groups: groups.filter((g, i) => groups.findIndex((other) => other.id === g.id) === i),
      items,
      order: Array.isArray(source.order)
        ? [...new Set(source.order.filter((id: unknown): id is string => typeof id === 'string'))]
        : [],
      sort: source.sort === 'name' || source.sort === 'kind' ? source.sort : 'manual',
    };
  } catch {
    return emptyOrganization();
  }
}
export function modTitle(entry: ModEntry, organization: ModOrganization, assets?: readonly string[]): string {
  const custom = organization.items[entry.id]?.title;
  if (custom) return custom;
  if (entry.kind === 'texture' && assets?.length) return `${assets[0]} · Texture`;
  return entry.name
    .replace(/\.[^.]+$/, '')
    .replace(/^openvi_/, '')
    .replaceAll('_', ' ');
}
export function groupedMods(
  entries: ModEntry[],
  organization: ModOrganization,
  assets: Record<string, readonly string[]>,
  filter: string,
) {
  const needle = filter.trim().toLowerCase();
  const rank = new Map(organization.order.map((id, i) => [id, i]));
  return [...organization.groups, { id: '', title: 'Ungrouped' }].map((group) => ({
    ...group,
    entries: entries
      .filter((entry) => {
        const assigned = organization.items[entry.id]?.group ?? '';
        const known = organization.groups.some((g) => g.id === assigned) ? assigned : '';
        return (
          known === group.id &&
          `${group.title} ${modTitle(entry, organization, assets[entry.id])} ${entry.name} ${entry.detail} ${(assets[entry.id] ?? []).join(' ')}`
            .toLowerCase()
            .includes(needle)
        );
      })
      .sort((a, b) => {
        if (organization.sort === 'manual') {
          const delta = (rank.get(a.id) ?? Infinity) - (rank.get(b.id) ?? Infinity);
          if (Number.isFinite(delta) && delta) return delta;
          if (rank.has(a.id) !== rank.has(b.id)) return rank.has(a.id) ? -1 : 1;
        }
        if (organization.sort === 'kind' && a.kind !== b.kind) return a.kind.localeCompare(b.kind);
        return modTitle(a, organization, assets[a.id]).localeCompare(
          modTitle(b, organization, assets[b.id]),
          undefined,
          { numeric: true },
        );
      }),
  }));
}
export function moveMod(
  organization: ModOrganization,
  visible: readonly ModEntry[],
  id: string,
  direction: -1 | 1,
): ModOrganization {
  const ids = visible.map((e) => e.id);
  const index = ids.indexOf(id),
    next = index + direction;
  if (index < 0 || next < 0 || next >= ids.length) return organization;
  const here = ids[index],
    there = ids[next];
  if (here === undefined || there === undefined) return organization;
  [ids[index], ids[next]] = [there, here];
  return {
    ...organization,
    sort: 'manual',
    order: [...ids, ...organization.order.filter((old) => !ids.includes(old))],
  };
}

/** Catalog pack membership survives reinstalls; explicit local organization takes precedence. */
export function withPackGroups(organization: ModOrganization, entries: readonly ModEntry[]): ModOrganization {
  const groups = [...organization.groups];
  const items = { ...organization.items };
  const order = [...organization.order];
  for (const entry of entries) {
    const pack = entry.pack;
    if (!pack || entry.id in items) continue;
    if (!groups.some((group) => group.id === pack.id)) groups.push({ id: pack.id, title: pack.title });
    items[entry.id] = { title: pack.itemTitle, group: pack.id };
    if (!order.includes(entry.id)) order.push(entry.id);
  }
  return { ...organization, groups, items, order };
}
