import {
  Blend,
  Car,
  Clapperboard,
  Crosshair,
  DoorOpen,
  Film,
  FolderTree,
  Languages,
  Layers,
  type LucideIcon,
  Map as MapIcon,
  Music,
  Pickaxe,
  Package,
  Shirt,
  Users,
} from 'lucide-react';
import { Fragment, type KeyboardEvent } from 'react';

import type { Section } from '../lib/places';
import { sectionGroups, sectionKey, sections } from '../lib/sections';

const icons: Record<Section, LucideIcon> = {
  explorer: FolderTree,
  vehicles: Car,
  characters: Users,
  clothes: Shirt,
  weapons: Crosshair,
  animations: Clapperboard,
  cutscenes: Film,
  audio: Music,
  text: Languages,
  shaders: Blend,
  map: MapIcon,
  interiors: DoorOpen,
  mining: Pickaxe,
  lods: Layers,
  mods: Package,
};

/** The explorer, then the sections built from the game data, by family; arrows move between the tabs. */
export function SectionTabs({
  current,
  onSelect,
  editMode = false,
}: {
  current: Section;
  onSelect: (section: Section) => void;
  editMode?: boolean;
}) {
  const visible = sections.filter((section) => section.id !== 'mods' || editMode);
  function onKeyDown(event: KeyboardEvent<HTMLElement>) {
    const index = visible.findIndex((section) => section.id === current);
    let next: number;
    if (event.key === 'ArrowRight') next = (index + 1) % visible.length;
    else if (event.key === 'ArrowLeft') next = (index - 1 + visible.length) % visible.length;
    else if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = visible.length - 1;
    else return;
    event.preventDefault();
    const target = visible[next];
    if (!target) return;
    onSelect(target.id);
    event.currentTarget.querySelector<HTMLElement>(`[data-section="${target.id}"]`)?.focus();
  }

  return (
    <div
      role="tablist"
      aria-label="Sections"
      tabIndex={-1}
      onKeyDown={onKeyDown}
      className="flex h-8 shrink-0 [scrollbar-width:none] items-end gap-1 overflow-x-auto overflow-y-hidden border-b border-border px-2"
    >
      {sectionGroups
        .map((group) => group.filter((section) => section.id !== 'mods' || editMode))
        .filter((group) => group.length > 0)
        .map((group, position) => (
          <Fragment key={group[0]?.id}>
            {position > 0 && <span aria-hidden="true" className="mx-0.5 mb-2 h-3.5 w-px shrink-0 bg-input" />}
            {group.map(({ id, label, hint }) => {
              const Icon = icons[id];
              const selected = current === id;
              const key = sectionKey(sections.findIndex((section) => section.id === id));
              return (
                <button
                  key={id}
                  type="button"
                  role="tab"
                  data-section={id}
                  aria-selected={selected}
                  tabIndex={selected ? 0 : -1}
                  title={key ? `${hint} (${key})` : hint}
                  onClick={() => onSelect(id)}
                  className={`relative inline-flex h-7 shrink-0 items-center gap-1.5 rounded-t-md px-2 text-xs transition-colors focus-visible:-outline-offset-2 ${
                    selected ? 'bg-card text-foreground' : 'text-muted-foreground hover:text-foreground'
                  }`}
                >
                  <Icon className="size-3.5" />
                  {label}
                  {selected && <span className="absolute inset-x-2 bottom-0 h-0.5 rounded-full bg-accent-gradient" />}
                </button>
              );
            })}
          </Fragment>
        ))}
    </div>
  );
}
