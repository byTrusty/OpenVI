import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { FolderOpen, RefreshCw, Upload, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import {
  type ModEnvironment,
  type ModelImportSource,
  type ModSelection,
  modEnvironment,
  modRunnerKey,
  notifyModChanges,
} from '../lib/mods';
import { useModDescriptions } from '../lib/useModDescriptions';
import { ModCard } from './ModCard';
import { ModPackImport } from './ModPackImport';

export function ModsDialog({
  game,
  editMode,
  onEditMode,
  initialKey = '',
  initialNormal = false,
  initialModel = '',
  modelSource,
  onPreview,
  onClose,
}: {
  game: string;
  editMode: boolean;
  onEditMode: (enabled: boolean) => Promise<void>;
  initialKey?: string;
  initialNormal?: boolean;
  initialModel?: string;
  modelSource?: ModelImportSource;
  onPreview: (selection: ModSelection) => void;
  onClose: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [runner, setRunner] = useState(localStorage.getItem(modRunnerKey) ?? '');
  const [environment, setEnvironment] = useState<ModEnvironment | null>(null);
  const [key, setKey] = useState(initialKey);
  const [normal, setNormal] = useState(initialNormal);
  const [keepShading, setKeepShading] = useState(true);
  const [add, setAdd] = useState(false);
  const [model, setModel] = useState(initialModel);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const assets = useModDescriptions(game, runner, environment?.entries);

  async function changeMode(enabled: boolean) {
    setBusy(true);
    setError(null);
    try {
      await onEditMode(enabled);
      onClose();
    } catch (error) {
      setError(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function run(action: () => Promise<ModEnvironment>, success?: string) {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      setEnvironment(await action());
      notifyModChanges();
      if (success) setMessage(success);
    } catch (error) {
      setError(String(error));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    dialog.current?.showModal();
    const controller = new AbortController();
    const cancelled = () => controller.signal.aborted;
    async function discover() {
      try {
        let selected = localStorage.getItem(modRunnerKey) ?? '';
        if (!selected) selected = (await invoke<string[]>('mod_runners'))[0] ?? '';
        if (cancelled() || !selected) return;
        setRunner(selected);
        const info = await modEnvironment(game, selected);
        if (!cancelled()) {
          setEnvironment(info);
          localStorage.setItem(modRunnerKey, selected);
        }
      } catch (error) {
        if (!cancelled()) setError(String(error));
      }
    }
    void discover();
    return () => {
      controller.abort();
    };
  }, [game]);

  async function chooseRunner() {
    const selected = await open({
      title: 'Choose Vodka runtime (vodka.exe or larp.exe)',
      filters: [{ name: 'Runtime', extensions: ['exe'] }],
    });
    if (typeof selected !== 'string') return;
    setRunner(selected);
    setEnvironment(null);
    await run(async () => {
      const info = await modEnvironment(game, selected);
      localStorage.setItem(modRunnerKey, selected);
      return info;
    });
  }
  async function importAsset() {
    const source = await open({
      title: model ? `Import replacement for ${model}` : 'Import native asset',
      filters: [
        {
          name: 'Native assets and scripts',
          extensions: model
            ? ['glb', 'gltf', 'zdr', 'zft', 'ztd', 'zdd', 'zbn', 'zmap', 'ztyp', 'zmt']
            : ['zdr', 'zft', 'ztd', 'zdd', 'zbn', 'zmap', 'ztyp', 'zmt'],
        },
      ],
    });
    if (typeof source !== 'string') return;
    await run(
      () =>
        invoke('mod_import', {
          game,
          runner,
          source,
          target: model || null,
          targetPath: model ? modelSource?.path : null,
          member: model ? modelSource?.member : null,
          keepShading,
        }),
      model
        ? 'Replacement installed in Mods. Restart the game to test it. Disable or remove this asset below to restore the original.'
        : 'Imported. Restart the game to test native assets. VISE may reload Luau scripts live.',
    );
  }
  async function importTexture() {
    const source = await open({
      title: 'Import edited texture',
      filters: [{ name: 'Texture', extensions: ['png', 'dds'] }],
    });
    if (typeof source !== 'string') return;
    await run(
      () =>
        invoke('mod_import_texture', {
          game,
          runner,
          source,
          key: key.trim().replace(/^0x/i, ''),
          name: add ? name.trim() : null,
          normal,
        }),
      'Texture imported with the original properties. Restart the game and check vise.log for applied texture changes.',
    );
  }
  let setupMessage = 'VISE setup needs attention.';
  if (environment?.ready) {
    setupMessage = 'VISE files and game-folder connection match this build. Test each imported asset in-game.';
  } else if (environment?.canAutoSetup) {
    setupMessage = 'A compatible loader update will be applied automatically when you import a model.';
  }
  const button =
    'inline-flex items-center gap-1.5 rounded-sm border border-border px-2 py-1.5 hover:bg-muted disabled:opacity-40';
  return (
    <dialog
      ref={dialog}
      onClose={onClose}
      aria-label="Mods and imports"
      className="m-auto max-h-[90vh] w-[56rem] max-w-[94vw] overflow-auto rounded-lg border border-border bg-popover p-0 text-xs text-foreground backdrop:bg-background/70"
    >
      <header className="sticky top-0 z-10 flex items-center justify-between border-b border-border bg-popover px-4 py-3">
        <h2 className="font-title text-base">Mods and imports · Development preview</h2>
        <button type="button" aria-label="Close mods" className={button} onClick={() => dialog.current?.close()}>
          <X className="size-4" />
        </button>
      </header>
      <div className="space-y-4 p-4" aria-busy={busy}>
        <p className="text-muted-foreground">
          Edit Mode is on. Changes save automatically to your separate mods folder.
        </p>
        <p>
          Imported files stay in the runner’s mod folders. Original game archives stay unchanged. Close the game before
          setup or changing native assets.
        </p>
        <div className="flex items-center gap-2">
          <span className="min-w-0 flex-1 truncate font-mono" title={runner}>
            {runner || 'Choose the Vodka runtime used by your launcher.'}
          </span>
          <button type="button" className={button} disabled={busy} onClick={() => void chooseRunner()}>
            <FolderOpen className="size-3.5" /> Choose runtime
          </button>
          <button
            type="button"
            className={button}
            disabled={busy || !runner}
            onClick={() => void run(() => modEnvironment(game, runner))}
          >
            <RefreshCw className="size-3.5" /> Check
          </button>
        </div>
        {environment && (
          <>
            <div className="space-y-1 rounded-sm border border-border p-3">
              <p className={environment.ready ? 'text-foreground' : 'text-warning'}>{setupMessage}</p>
              <p className="break-all text-muted-foreground">Mods: {environment.mods}</p>
              <p className="break-all text-muted-foreground">Native assets: {environment.stream}\openvi</p>
              <p className="break-all text-muted-foreground">Textures: {environment.textures}\openvi</p>
              <p className="break-all text-muted-foreground">Scripts: {environment.scripts}</p>
              {environment.conflicts.map((item) => (
                <p key={item} className="break-all text-warning">
                  {item}
                </p>
              ))}
              {!environment.ready && (
                <>
                  <p>
                    {environment.pending.length} loader or game-path changes needed. Setup connects the selected game
                    folder and adds missing VISE files. Only verified older runtime plugins are upgraded, with their
                    original retained. Unrelated mods are retained.
                  </p>
                  <details>
                    <summary className="cursor-pointer text-muted-foreground">Setup changes</summary>
                    <ul>
                      {environment.pending.map((path) => (
                        <li key={path} className="font-mono break-all">
                          {path}
                        </li>
                      ))}
                    </ul>
                  </details>
                  <button
                    type="button"
                    className={button}
                    disabled={busy || !editMode || environment.conflicts.length > 0}
                    onClick={() =>
                      void run(
                        () => invoke('mod_setup', { game, runner }),
                        'VISE connected to the selected game folder. Launch through your usual launcher; supported game build: 1.0.2.1.',
                      )
                    }
                  >
                    Set up / connect VISE
                  </button>
                </>
              )}
            </div>
            <section className="space-y-2 border-b border-border pb-4">
              <h3 className="font-title text-sm">Mod packs</h3>
              <p className="text-muted-foreground">
                Import a shared group of native models and textures. Export groups from Mod Viewer.
              </p>
              <ModPackImport
                game={game}
                runner={runner}
                disabled={busy || !editMode}
                onImported={() => void run(() => modEnvironment(game, runner), 'Mod pack imported.')}
              />
            </section>
            {model && (
              <section className="space-y-2 rounded-sm border border-border p-3">
                <h3 className="font-title text-sm">Replace {model}</h3>
                <p>
                  The viewer supplied this asset name. GLB/glTF geometry is rebuilt using the original model as its
                  template, checked, and installed in Mods. Your source stays unchanged.
                  {modelSource?.member &&
                    ' This replaces the selected member inside its original grouped resource; the other members are retained. Disable/remove reverts this resource together.'}
                </p>
                <p className="text-muted-foreground">
                  Retain the exported geometry and shader names. Original materials and collision stay in use. Edited
                  PNG/DDS images are imported separately from Materials.
                </p>
                <button type="button" className={button} onClick={() => setModel('')}>
                  Clear model target
                </button>
              </section>
            )}
            <section className="space-y-2 border-b border-border pb-4">
              <h3 className="font-title text-sm">Textures</h3>
              <p className="text-muted-foreground">
                Use the texture hash shown in Materials. PNG matches the original compression and regenerates its mip
                chain; DDS retains matching compressed mip data. Dimensions must match. Shared hashes affect every asset
                using that texture.
              </p>
              <div className="flex flex-wrap items-center gap-2">
                <label>
                  Original hash{' '}
                  <input
                    className="ml-2 w-40 rounded-sm border border-border bg-background px-2 py-1 font-mono"
                    value={key}
                    maxLength={18}
                    onChange={(e) => setKey(e.target.value)}
                    placeholder="16 hex digits"
                  />
                </label>
                <label className="flex items-center gap-1">
                  <input type="checkbox" checked={normal} onChange={(e) => setNormal(e.target.checked)} /> Normal map
                </label>
                <label className="flex items-center gap-1">
                  <input type="checkbox" checked={add} onChange={(e) => setAdd(e.target.checked)} /> Add a new texture
                  using this original as a template
                </label>
                {add && (
                  <label>
                    New name{' '}
                    <input
                      className="ml-2 rounded-sm border border-border bg-background px-2 py-1"
                      value={name}
                      onChange={(e) => setName(e.target.value)}
                    />
                  </label>
                )}
                <button
                  type="button"
                  className={button}
                  disabled={
                    busy ||
                    !editMode ||
                    !environment.ready ||
                    !/^(0x)?[0-9a-f]{16}$/i.test(key.trim()) ||
                    (add && !name.trim())
                  }
                  onClick={() => void importTexture()}
                >
                  <Upload className="size-3.5" /> Import PNG / DDS
                </button>
              </div>
              {add && (
                <p className="text-warning">
                  The loader may adjust the new name to fit its texture pool. The final key/name appears below. A model
                  must reference it before it appears in game.
                </p>
              )}
            </section>
            <section className="space-y-2">
              <h3 className="font-title text-sm">Native assets and scripts</h3>
              <p className="text-muted-foreground">
                Replace a static model, selected grouped LOD, or original-rig vehicle from GLB/glTF. Retain original
                geometry, shader and joint names, with every vehicle LOD in the same file. Native materials, lamp data
                and collision are retained; edited textures are imported separately. Vehicle joint-origin edits are
                supported; new joints, joint rotations, whole-group imports and GLB add-on registration are not.
                Game-ready RSC8 assets and trusted .luau scripts can also be imported.
              </p>
              {model && (
                <label className="flex items-start gap-2">
                  <input
                    type="checkbox"
                    checked={keepShading}
                    onChange={(event) => setKeepShading(event.target.checked)}
                  />
                  <span>
                    Keep original shading and colours on unchanged geometry. Clear this for deliberate normal or
                    vertex-colour edits.
                  </span>
                </label>
              )}
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  className={button}
                  disabled={busy || !editMode || !(environment.ready || environment.canAutoSetup)}
                  onClick={() => void importAsset()}
                >
                  <Upload className="size-3.5" /> {model ? `Import replacement for ${model}` : 'Import asset'}
                </button>
                <button
                  type="button"
                  className={button}
                  disabled
                  title="Scripting is unavailable while the quarantined third-party Lua plugin is reviewed"
                  onClick={() =>
                    void run(
                      () => invoke('mod_smoke_test', { game, runner }),
                      'Test script imported. On the next game launch, look for OpenVI import test in vise.log.',
                    )
                  }
                >
                  Script support unavailable
                </button>
                <button
                  type="button"
                  className={button}
                  disabled={busy}
                  onClick={() => {
                    void invoke('mod_open_location', { game, runner, log: false }).catch((e: unknown) =>
                      setError(String(e)),
                    );
                  }}
                >
                  Open mods folder
                </button>
                <button
                  type="button"
                  className={button}
                  disabled={busy || !environment.logExists}
                  title={environment.log}
                  onClick={() => {
                    void invoke('mod_open_location', { game, runner, log: true }).catch((e: unknown) =>
                      setError(String(e)),
                    );
                  }}
                >
                  Open VISE log
                </button>
              </div>
            </section>
            <p className="break-all text-muted-foreground">
              VISE log: {environment.log}.{' '}
              {environment.logExists
                ? 'Use Open VISE log to inspect loader messages.'
                : 'Not created yet. Launch the game, then click Check. Americas Launcher’s live log is separate; VISE loading is not confirmed until its log appears.'}
            </p>
            <section className="space-y-2">
              <h3 className="font-title text-sm">OpenVI imports ({environment.entries.length})</h3>
              <p className="text-muted-foreground">
                Disable or remove an import to revert it, then restart the game. These controls affect only files
                imported by OpenVI.
              </p>
              {environment.entries.map((entry) => (
                <ModCard
                  key={entry.id}
                  entry={entry}
                  assets={assets[entry.id]}
                  busy={busy}
                  canChange={editMode}
                  onOpen={() => onPreview({ id: entry.id, runner })}
                  onChange={(remove, enabled) =>
                    void run(() =>
                      invoke('mod_change', {
                        game,
                        runner,
                        id: entry.id,
                        remove,
                        enabled: enabled ?? null,
                      }),
                    )
                  }
                />
              ))}
            </section>
          </>
        )}
        {busy && <p role="status">Working… Texture conversion reads store directories and may take a moment.</p>}
        {error && (
          <p role="alert" className="break-all whitespace-pre-wrap text-destructive">
            {error}
          </p>
        )}
        {message && (
          <p role="status" className="text-foreground">
            {message}
          </p>
        )}
        <div className="flex justify-end">
          <button type="button" className={button} disabled={busy} onClick={() => void changeMode(false)}>
            Exit Edit Mode
          </button>
        </div>
        <p className="text-muted-foreground">
          Loader: VISE by letilav0 (MIT). Runtime asset loading is experimental and build-specific. OpenVI does not
          install a mod menu or change your launcher settings.
        </p>
      </div>
    </dialog>
  );
}
