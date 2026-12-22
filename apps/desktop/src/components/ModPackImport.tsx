import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { PackageOpen, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { formatSize } from '../lib/format';
import { inspectModPack, type ModPackInfo } from '../lib/modPacks';
import { notifyModChanges } from '../lib/mods';

export function ModPackImport({
  game,
  runner,
  disabled,
  onImported,
}: {
  game: string;
  runner: string;
  disabled: boolean;
  onImported: () => void;
}) {
  const [source, setSource] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  async function choose() {
    try {
      const path = await open({
        title: 'Import OpenVI mod pack',
        filters: [{ name: 'OpenVI mod pack', extensions: ['ovimod'] }],
      });
      if (typeof path === 'string') {
        setError(null);
        setSource(path);
      }
    } catch (error) {
      setError(String(error));
    }
  }
  return (
    <>
      <button
        type="button"
        disabled={disabled || !runner}
        onClick={() => void choose()}
        className="rounded-sm border border-border px-2 py-1 text-xs hover:bg-muted disabled:opacity-40"
      >
        <PackageOpen className="mr-1 inline size-3.5" />
        Import pack
      </button>
      {error && (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}
      {source && (
        <PackDialog
          game={game}
          runner={runner}
          source={source}
          onClose={() => setSource(null)}
          onImported={onImported}
        />
      )}
    </>
  );
}
function PackDialog({
  game,
  runner,
  source,
  onClose,
  onImported,
}: {
  game: string;
  runner: string;
  source: string;
  onClose: () => void;
  onImported: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [pack, setPack] = useState<ModPackInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [activate, setActivate] = useState(true);
  useEffect(() => {
    dialog.current?.showModal();
    let current = true;
    inspectModPack(game, runner, source).then(
      (value) => {
        if (current) setPack(value);
      },
      (error: unknown) => {
        if (current) setError(String(error));
      },
    );
    return () => {
      current = false;
    };
  }, [game, runner, source]);
  async function install() {
    setBusy(true);
    setError(null);
    try {
      await invoke('mod_pack_import', { game, runner, source, activate });
      notifyModChanges();
      onImported();
      onClose();
    } catch (error) {
      setError(String(error));
      setBusy(false);
    }
  }
  return (
    <dialog
      ref={dialog}
      aria-labelledby="pack-title"
      onCancel={(event) => {
        event.preventDefault();
        if (!busy) onClose();
      }}
      className="m-auto w-[40rem] max-w-[90vw] space-y-4 rounded-lg border border-border bg-popover p-5 text-sm text-foreground backdrop:bg-background/80"
    >
      <header className="flex items-center justify-between gap-3">
        <h2 id="pack-title" className="font-title text-lg">
          {pack?.title ?? 'Checking mod pack…'}
        </h2>
        <button type="button" aria-label="Close pack import" disabled={busy} onClick={onClose}>
          <X className="size-4" />
        </button>
      </header>
      {pack && (
        <>
          <p>
            {pack.entries.length} native files · {formatSize(pack.bytes)}. Installs as one group with individual revert
            controls.
          </p>
          <div className="max-h-64 overflow-y-auto rounded-sm border border-border">
            {pack.entries.map((entry, index) => (
              <div
                key={`${entry.kind}:${entry.name}:${index}`}
                className="border-b border-border p-2 text-xs last:border-b-0"
              >
                <p className="font-medium">{entry.title}</p>
                <p className="text-muted-foreground">
                  {entry.name} · {formatSize(entry.size)}
                  {entry.enabled ? '' : ' · Disabled in pack'}
                </p>
              </div>
            ))}
          </div>
          {pack.conflicts.length > 0 && (
            <div role="alert" className="max-h-32 overflow-y-auto text-xs text-destructive">
              {pack.conflicts.map((message) => (
                <p key={message}>{message}</p>
              ))}
            </div>
          )}
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={activate}
              disabled={busy}
              onChange={(event) => setActivate(event.target.checked)}
            />
            Enable the pack’s enabled imports after installation
          </label>
          <p className="text-xs text-muted-foreground">
            Close the game before installing. Restart it to test changes. Packs contain native assets and texture
            overrides; recipients need their own compatible game and configured mod runtime.
          </p>
        </>
      )}
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      <footer className="flex justify-end gap-2">
        <button type="button" disabled={busy} onClick={onClose} className="rounded-sm border border-border px-3 py-2">
          Cancel
        </button>
        <button
          type="button"
          disabled={busy || !pack || pack.conflicts.length > 0}
          onClick={() => void install()}
          className="text-primary-foreground rounded-sm bg-primary px-3 py-2 disabled:opacity-40"
        >
          {busy ? 'Installing…' : 'Import group'}
        </button>
      </footer>
    </dialog>
  );
}
