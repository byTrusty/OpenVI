import { invoke } from '@tauri-apps/api/core';
import { RefreshCw, Settings2 } from 'lucide-react';
import { useEffect, useState } from 'react';

import { modDescription } from '../lib/modDescription';
import { type ModEnvironment, type ModSelection, modEnvironment, modRunnerKey } from '../lib/mods';
import { useModDescriptions } from '../lib/useModDescriptions';
import { ModCard } from './ModCard';
import { ModPreview } from './ModPreview';

export function ModsView({
  game,
  filter,
  requested,
  revision: externalRevision,
  editMode,
  onManage,
}: {
  game: string;
  filter: string;
  requested: ModSelection | null;
  revision: number;
  editMode: boolean;
  onManage: () => void;
}) {
  const [runner, setRunner] = useState(requested?.runner ?? localStorage.getItem(modRunnerKey) ?? '');
  const [environment, setEnvironment] = useState<ModEnvironment | null>(null);
  const [selected, setSelected] = useState<string | null>(requested?.id ?? null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const assets = useModDescriptions(game, runner, environment?.entries);
  useEffect(() => {
    if (requested) {
      setSelected(requested.id);
      setRunner(requested.runner);
    }
  }, [requested]);
  useEffect(() => {
    let current = true;
    if (!runner)
      invoke<string[]>('mod_runners').then(
        (runners) => {
          if (current && runners[0]) {
            setRunner(runners[0]);
            localStorage.setItem(modRunnerKey, runners[0]);
          }
        },
        (error: unknown) => {
          if (current) setError(String(error));
        },
      );
    return () => {
      current = false;
    };
  }, [runner]);
  useEffect(() => {
    let current = true;
    setError(null);
    if (!runner) {
      setEnvironment(null);
      return;
    }
    modEnvironment(game, runner).then(
      (value) => {
        if (current) setEnvironment(value);
      },
      (error: unknown) => {
        if (current) setError(String(error));
      },
    );
    return () => {
      current = false;
    };
  }, [game, runner, externalRevision, revision]);
  async function change(id: string, remove: boolean, enabled?: boolean) {
    setBusy(true);
    setError(null);
    try {
      setEnvironment(
        await invoke<ModEnvironment>('mod_change', { game, runner, id, remove, enabled: enabled ?? null }),
      );
      if (remove && selected === id) setSelected(null);
      setRevision((value) => value + 1);
    } catch (error) {
      setError(String(error));
    } finally {
      setBusy(false);
    }
  }
  const entry = environment?.entries.find((entry) => entry.id === selected);
  const entries =
    environment?.entries.filter((entry) =>
      `${entry.name} ${entry.detail} ${modDescription(entry, assets[entry.id])}`
        .toLowerCase()
        .includes(filter.toLowerCase()),
    ) ?? [];
  return (
    <div className="flex min-h-0 min-w-0 flex-1" aria-label="Mod Viewer">
      <aside aria-label="Imported mods" className="flex w-80 shrink-0 flex-col border-r border-border bg-card">
        <header className="flex items-center gap-2 border-b border-border p-3 text-xs">
          <span className="flex-1 font-title">Mods ({environment?.entries.length ?? 0})</span>
          <button
            type="button"
            title="Refresh mods"
            aria-label="Refresh mods"
            disabled={busy}
            onClick={() => setRevision((value) => value + 1)}
            className="rounded-sm p-1 hover:bg-muted"
          >
            <RefreshCw className="size-3.5" />
          </button>
          <button
            type="button"
            title="Manage imports"
            aria-label="Manage imports"
            onClick={onManage}
            className="rounded-sm p-1 hover:bg-muted"
          >
            <Settings2 className="size-3.5" />
          </button>
        </header>
        {error && (
          <p role="alert" className="p-3 text-xs text-destructive">
            {error}
          </p>
        )}
        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto p-2">
          {entries.map((entry) => (
            <ModCard
              key={entry.id}
              entry={entry}
              assets={assets[entry.id]}
              compact
              selected={selected === entry.id}
              busy={busy}
              canChange={editMode}
              onOpen={() => {
                setSelected(entry.id);
              }}
              onChange={(remove, enabled) => void change(entry.id, remove, enabled)}
            />
          ))}
          {environment && entries.length === 0 && (
            <p className="p-2 text-xs text-muted-foreground">No imports match this filter.</p>
          )}
        </div>
      </aside>
      {entry ? (
        <ModPreview
          key={`${game}:${entry.id}`}
          game={game}
          runner={runner}
          entry={entry}
          revision={revision + externalRevision}
        />
      ) : (
        <div className="flex flex-1 items-center justify-center p-8 text-sm text-muted-foreground">
          {runner
            ? 'Select a mod to view its imported asset.'
            : 'Choose a runtime in Manage imports to view your mods.'}
        </div>
      )}
    </div>
  );
}
