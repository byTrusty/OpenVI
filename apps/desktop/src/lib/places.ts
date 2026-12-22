import type { Vehicle } from './catalog';
import type { Character } from './characters';
import type { Garment } from './clothes';
import type { Entry } from './fs';
import type { Interior } from './map';
import type { FoundModel } from './model';
import type { Weapon } from './weapons';

/** A folder or an archive listed in the explorer. */
export type ListPlace = { kind: 'list'; path: string };

/** Results of a search through the index, shown like a list. */
export type SearchPlace = { kind: 'search'; query: string; entries: Entry[]; truncated: boolean };

/** A file or resource open on its own, in place of the list it was opened from. */
export type ViewerPlace = {
  kind: 'viewer';
  entry: Entry;
  from: ListPlace | SearchPlace;
  member?: string;
  container?: string;
  materials?: boolean;
};

/** A section of game data, or one of its items open on its own. */
export type SectionPlace =
  | { kind: 'section'; section: 'lods'; item: FoundModel | null }
  | { kind: 'section'; section: 'vehicles'; item: Vehicle | null }
  | { kind: 'section'; section: 'characters'; item: Character | null }
  | { kind: 'section'; section: 'clothes'; item: Garment | null }
  | { kind: 'section'; section: 'weapons'; item: Weapon | null }
  | {
      kind: 'section';
      section: 'animations' | 'cutscenes' | 'audio' | 'text' | 'shaders' | 'mining' | 'map' | 'mods';
      item: null;
    }
  | { kind: 'section'; section: 'interiors'; item: Interior | null };

/** Everywhere Back and Forward can lead. */
export type Place = ListPlace | SearchPlace | ViewerPlace | SectionPlace;

export type Section = 'explorer' | SectionPlace['section'];

export function sectionOf(place: Place): Section {
  return place.kind === 'section' ? place.section : 'explorer';
}

/** The section's own page, without an item open. */
export function sectionRoot(section: SectionPlace['section']): SectionPlace {
  return { kind: 'section', section, item: null };
}

/** The list a place of the explorer rests on; null in a section. */
export function listOf(place: Place): ListPlace | SearchPlace | null {
  if (place.kind === 'section') return null;
  return place.kind === 'viewer' ? place.from : place;
}

/** How the item open in a section is called. */
export function itemName(place: SectionPlace): string | null {
  if (!place.item) return null;
  if (place.section === 'vehicles') return place.item.displayName ?? place.item.model ?? place.item.modelHash;
  if (place.section === 'clothes') return place.item.label;
  if (place.section === 'lods') return place.item.entry.name;
  return place.item.name;
}

export type History = { stack: Place[]; index: number };

/** `place` visited from where the history stands; what was ahead is dropped. */
export function visit(history: History, place: Place): History {
  const stack = [...history.stack.slice(0, history.index + 1), place];
  return { stack, index: stack.length - 1 };
}

/** Where Up leads: out of the open item, then of the section, then to the parent folder (null: nowhere). */
export function upFrom(place: Place, parent: string | null, explorer: Place | null): Place | null {
  if (place.kind === 'viewer') return place.from;
  if (place.kind === 'section') return place.item ? sectionRoot(place.section) : explorer;
  return parent === null ? null : { kind: 'list', path: parent };
}
