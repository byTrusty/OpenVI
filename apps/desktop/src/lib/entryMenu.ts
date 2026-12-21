import { copyText, reveal } from './actions';
import { formatOffset } from './format';
import type { Entry } from './fs';
import { formatHash, joaat } from './hash';
import { archiveOf } from './index';

export type MenuItem = { label: string; hint?: string; run: () => void } | { separator: string };

/** Where a menu opens, and what it offers. */
export type MenuAt = { x: number; y: number; items: MenuItem[] };

/** What a right click on an entry of the list or the tree offers. */
export function entryMenu(
  entry: Entry,
  {
    open,
    search,
    exportAll,
  }: { open: (() => void) | null; search: (query: string) => void; exportAll: (() => void) | null },
): MenuItem[] {
  // An unnamed resource goes by its offset: it has no name to hash or search.
  const named = !(entry.kind === 'resource' && entry.name.startsWith('0x'));
  const items: MenuItem[] = [];
  if (open) items.push({ label: 'Open', hint: 'Enter', run: open }, { separator: 'open' });
  if (named) items.push({ label: 'Copy name', run: () => void copyText(entry.name) });
  if (entry.kind === 'resource' && named) {
    const hash = formatHash(joaat(entry.name));
    items.push({ label: 'Copy name hash', hint: hash, run: () => void copyText(hash) });
  }
  if (entry.offset !== undefined) {
    const offset = formatOffset(entry.offset);
    items.push({ label: 'Copy offset', hint: offset, run: () => void copyText(offset) });
  }
  items.push({ label: 'Copy path', run: () => void copyText(entry.resourcePath ?? entry.path) }, { separator: 'copy' });
  if (entry.kind === 'resource' && named) {
    items.push({ label: 'Search this name everywhere', run: () => search(entry.name) });
  }
  if (exportAll) items.push({ label: 'Export the resources listed…', run: exportAll });
  items.push({
    label: entry.kind === 'resource' ? 'Show the archive in the file manager' : 'Show in the file manager',
    run: () => void reveal(entry.kind === 'resource' ? archiveOf(entry.path) : entry.path),
  });
  return items;
}
