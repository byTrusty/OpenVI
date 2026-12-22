import { invoke } from '@tauri-apps/api/core';
import { RefreshCw, Settings2 } from 'lucide-react';
import { useEffect, useState } from 'react';

import { type ModEnvironment, type ModSelection, modEnvironment, modRunnerKey, notifyModChanges } from '../lib/mods';
import { useModDescriptions } from '../lib/useModDescriptions';
import { ModGroups } from './ModGroups';
import { ModPackImport } from './ModPackImport';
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
      notifyModChanges();
    } catch (error) {
      setError(String(error));
    } finally {
      setBusy(false);
    }
  }
  const entry = environment?.entries.find((entry) => entry.id === selected);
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
        <div className="border-b border-border p-2">
          <ModPackImport
            game={game}
            runner={runner}
            disabled={busy || !editMode}
            onImported={() => setRevision((value) => value + 1)}
          />
        </div>
        {error && (
          <p role="alert" className="p-3 text-xs text-destructive">
            {error}
          </p>
        )}
        <ModGroups
          game={game}
          runner={runner}
          entries={environment?.entries ?? []}
          assets={assets}
          filter={filter}
          selected={selected}
          busy={busy}
          editMode={editMode}
          onSelect={setSelected}
          onChange={(id, remove, enabled) => void change(id, remove, enabled)}
        />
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
