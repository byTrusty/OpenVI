import { save } from '@tauri-apps/plugin-dialog';
import { ArrowDown, ArrowUp, FolderPlus, ListFilter, Package, Trash2 } from 'lucide-react';
import { useState } from 'react';

import { groupedMods, modTitle, moveMod, withPackGroups } from '../lib/modOrganization';
import { exportModPack } from '../lib/modPacks';
import type { ModEntry } from '../lib/mods';
import { useModOrganization } from '../lib/useModOrganization';
import { ModCard } from './ModCard';

export function ModGroups({
  game,
  runner,
  entries,
  assets,
  filter,
  selected,
  busy,
  editMode,
  onSelect,
  onChange,
}: {
  game: string;
  runner: string;
  entries: ModEntry[];
  assets: Record<string, readonly string[]>;
  filter: string;
  selected: string | null;
  busy: boolean;
  editMode: boolean;
  onSelect: (id: string) => void;
  onChange: (id: string, remove: boolean, enabled?: boolean) => void;
}) {
  const saved = useModOrganization(game, runner);
  const organization = withPackGroups(saved.organization, entries);
  const update = (change: Parameters<typeof saved.update>[0]) =>
    saved.update((value) => change(withPackGroups(value, entries)));
  const error = saved.error;
  const [packBusy, setPackBusy] = useState(false);
  const [packMessage, setPackMessage] = useState<string | null>(null);
  const [packError, setPackError] = useState<string | null>(null);
  const [organizing, setOrganizing] = useState(false);
  const [groupTitle, setGroupTitle] = useState('');
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const control = 'rounded-sm border border-border px-2 py-1 text-xs hover:bg-muted disabled:opacity-40';
  const groups = groupedMods(entries, organization, assets, filter);
  async function exportGroup(id: string, title: string) {
    setPackBusy(true);
    setPackError(null);
    setPackMessage(null);
    try {
      const all = groupedMods(entries, organization, assets, '').find((group) => group.id === id)?.entries ?? [];
      const destination = await save({
        title: `Export ${title}`,
        defaultPath: `${title.replace(/[<>:"/\\|?*]/g, '_')}.ovimod`,
        filters: [{ name: 'OpenVI mod pack', extensions: ['ovimod'] }],
      });
      if (!destination) return;
      await exportModPack(
        game,
        runner,
        destination,
        title,
        all.map((entry) => ({ id: entry.id, title: modTitle(entry, organization, assets[entry.id]) })),
      );
      setPackMessage(`Exported ${all.length} files to ${destination}`);
    } catch (error) {
      setPackError(String(error));
    } finally {
      setPackBusy(false);
    }
  }
  function assign(group: string) {
    update((previous) => {
      const items = { ...previous.items };
      for (const id of checked) items[id] = { ...items[id], group: group || undefined };
      return { ...previous, items };
    });
    setChecked(new Set());
  }
  function createGroup() {
    const title = groupTitle.trim();
    if (!title) return;
    const id = crypto.randomUUID();
    update((previous) => {
      const items = { ...previous.items };
      for (const key of checked) items[key] = { ...items[key], group: id };
      return { ...previous, groups: [...previous.groups, { id, title }], items };
    });
    setGroupTitle('');
    setChecked(new Set());
  }
  function moveGroup(id: string, direction: -1 | 1) {
    update((previous) => {
      const groups = [...previous.groups],
        index = groups.findIndex((group) => group.id === id);
      const next = index + direction;
      if (index < 0 || next < 0 || next >= groups.length) return previous;
      const here = groups[index],
        there = groups[next];
      if (!here || !there) return previous;
      [groups[index], groups[next]] = [there, here];
      return { ...previous, groups };
    });
  }
  return (
    <>
      <div className="flex items-center gap-2 border-b border-border px-2 py-2 text-xs">
        <label htmlFor="mod-sort">Sort</label>
        <select
          id="mod-sort"
          value={organization.sort}
          onChange={(event) => {
            const sort = event.target.value;
            if (sort === 'name' || sort === 'kind' || sort === 'manual') update((value) => ({ ...value, sort }));
          }}
          className="min-w-0 flex-1 rounded-sm border border-border bg-popover px-1 py-1"
        >
          <option value="manual">My order</option>
          <option value="name">Name</option>
          <option value="kind">Type, then name</option>
        </select>
        <button type="button" aria-pressed={organizing} onClick={() => setOrganizing(!organizing)} className={control}>
          <ListFilter className="mr-1 inline size-3" />
          Organize
        </button>
      </div>
      {organizing && (
        <div className="space-y-2 border-b border-border p-2 text-xs">
          <p className="text-muted-foreground">Select mods to group them. Titles and order save automatically.</p>
          <div className="flex gap-1">
            <input
              aria-label="New group name"
              placeholder="e.g. Marina Warehouse"
              value={groupTitle}
              maxLength={80}
              onChange={(event) => setGroupTitle(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter') createGroup();
              }}
              className="min-w-0 flex-1 rounded-sm border border-border bg-input px-2 py-1"
            />
            <button
              type="button"
              title="Create group and move selected mods"
              aria-label="Create group"
              disabled={!groupTitle.trim()}
              onClick={createGroup}
              className={control}
            >
              <FolderPlus className="size-3.5" />
            </button>
          </div>
          <div className="flex items-center gap-2">
            <span>{checked.size} selected</span>
            <button
              type="button"
              title="Select all mods in this filtered list"
              onClick={() => setChecked(new Set(groups.flatMap((group) => group.entries.map((entry) => entry.id))))}
              className="text-primary hover:underline"
            >
              Select all
            </button>
            <button
              type="button"
              disabled={!checked.size}
              onClick={() => setChecked(new Set())}
              className="text-muted-foreground hover:underline disabled:opacity-40"
            >
              Clear
            </button>
            <select
              aria-label="Move selected mods to group"
              value=""
              disabled={!checked.size}
              onChange={(event) => {
                if (event.target.value) assign(event.target.value === '__ungrouped' ? '' : event.target.value);
              }}
              className="min-w-0 flex-1 rounded-sm border border-border bg-popover px-1 py-1 disabled:opacity-40"
            >
              <option value="">Move to…</option>
              <option value="__ungrouped">Ungrouped</option>
              {organization.groups.map((group) => (
                <option key={group.id} value={group.id}>
                  {group.title}
                </option>
              ))}
            </select>
          </div>
        </div>
      )}
      {packMessage && (
        <p role="status" className="p-2 text-xs text-muted-foreground">
          {packMessage}
        </p>
      )}
      {packError && (
        <p role="alert" className="p-2 text-xs text-destructive">
          {packError}
        </p>
      )}
      {error && (
        <p role="alert" className="p-2 text-xs text-destructive">
          {error}
        </p>
      )}
      <div className="min-h-0 flex-1 space-y-2 overflow-y-auto p-2">
        {groups
          .filter((group) => group.entries.length > 0 || (organizing && group.id))
          .map((group) => (
            <section key={group.id} aria-label={group.title} className="space-y-2">
              <div className="flex items-center gap-1 rounded-sm bg-muted/50 p-1.5 text-xs">
                <button
                  type="button"
                  aria-expanded={!collapsed.has(group.id)}
                  onClick={() =>
                    setCollapsed((previous) => {
                      const next = new Set(previous);
                      if (next.has(group.id)) next.delete(group.id);
                      else next.add(group.id);
                      return next;
                    })
                  }
                  className="min-w-0 flex-1 truncate text-left font-semibold"
                >
                  {collapsed.has(group.id) ? '▸' : '▾'} {group.title} ({group.entries.length})
                </button>
                {group.entries.length > 0 && (
                  <button
                    type="button"
                    aria-label={`Export ${group.title} mod pack`}
                    title="Export all files in this group as a native mod pack"
                    disabled={busy || packBusy}
                    onClick={() => void exportGroup(group.id, group.title)}
                    className="p-1 hover:bg-muted disabled:opacity-40"
                  >
                    <Package className="size-3.5" />
                  </button>
                )}
                {organizing && group.id && (
                  <>
                    <button
                      type="button"
                      aria-label={`Move ${group.title} up`}
                      onClick={() => moveGroup(group.id, -1)}
                      className="p-1 hover:bg-muted"
                    >
                      <ArrowUp className="size-3" />
                    </button>
                    <button
                      type="button"
                      aria-label={`Move ${group.title} down`}
                      onClick={() => moveGroup(group.id, 1)}
                      className="p-1 hover:bg-muted"
                    >
                      <ArrowDown className="size-3" />
                    </button>
                    <button
                      type="button"
                      aria-label={`Remove group ${group.title}`}
                      title="Remove group; keep all its mods"
                      onClick={() =>
                        update((previous) => ({
                          ...previous,
                          groups: previous.groups.filter((item) => item.id !== group.id),
                          items: Object.fromEntries(
                            Object.entries(previous.items).map(([id, item]) => [
                              id,
                              item.group === group.id ? { ...item, group: undefined } : item,
                            ]),
                          ),
                        }))
                      }
                      className="p-1 hover:bg-muted"
                    >
                      <Trash2 className="size-3" />
                    </button>
                  </>
                )}
              </div>
              {organizing && group.id && (
                <input
                  key={group.title}
                  aria-label={`Rename group ${group.title}`}
                  defaultValue={group.title}
                  maxLength={80}
                  onBlur={(event) => {
                    const title = event.target.value.trim();
                    if (title && title !== group.title)
                      update((previous) => ({
                        ...previous,
                        groups: previous.groups.map((item) => (item.id === group.id ? { ...item, title } : item)),
                      }));
                  }}
                  onKeyDown={(event) => {
                    if (event.key === 'Enter') event.currentTarget.blur();
                  }}
                  className="w-full rounded-sm border border-border bg-input px-2 py-1 text-xs"
                />
              )}
              {!collapsed.has(group.id) &&
                group.entries.map((entry) => (
                  <div key={entry.id} className="space-y-1">
                    {organizing && (
                      <div className="flex items-center gap-1 text-xs">
                        <input
                          type="checkbox"
                          aria-label={`Select ${entry.name} for grouping`}
                          checked={checked.has(entry.id)}
                          onChange={(event) =>
                            setChecked((previous) => {
                              const next = new Set(previous);
                              if (event.target.checked) next.add(entry.id);
                              else next.delete(entry.id);
                              return next;
                            })
                          }
                          className="accent-primary"
                        />
                        <input
                          key={organization.items[entry.id]?.title ?? ''}
                          aria-label={`Display title for ${entry.name}`}
                          defaultValue={organization.items[entry.id]?.title ?? ''}
                          placeholder={modTitle(entry, organization, assets[entry.id])}
                          maxLength={100}
                          onBlur={(event) => {
                            const title = event.target.value.trim() || undefined;
                            update((previous) => ({
                              ...previous,
                              items: { ...previous.items, [entry.id]: { ...previous.items[entry.id], title } },
                            }));
                          }}
                          onKeyDown={(event) => {
                            if (event.key === 'Enter') event.currentTarget.blur();
                          }}
                          className="min-w-0 flex-1 rounded-sm border border-border bg-input px-1 py-1"
                        />
                        <button
                          type="button"
                          title="Move up"
                          aria-label={`Move ${entry.name} up`}
                          onClick={() => update((previous) => moveMod(previous, group.entries, entry.id, -1))}
                          className="p-1 hover:bg-muted"
                        >
                          <ArrowUp className="size-3" />
                        </button>
                        <button
                          type="button"
                          title="Move down"
                          aria-label={`Move ${entry.name} down`}
                          onClick={() => update((previous) => moveMod(previous, group.entries, entry.id, 1))}
                          className="p-1 hover:bg-muted"
                        >
                          <ArrowDown className="size-3" />
                        </button>
                      </div>
                    )}
                    <ModCard
                      entry={entry}
                      title={modTitle(entry, organization, assets[entry.id])}
                      assets={assets[entry.id]}
                      compact
                      selected={selected === entry.id}
                      busy={busy}
                      canChange={editMode}
                      onOpen={() => onSelect(entry.id)}
                      onChange={(remove, enabled) => onChange(entry.id, remove, enabled)}
                    />
                  </div>
                ))}
            </section>
          ))}
        {groups.every((group) => group.entries.length === 0) && (
          <p className="p-2 text-xs text-muted-foreground">No imports match this filter.</p>
        )}
      </div>
    </>
  );
}
