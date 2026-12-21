import { Eye, FolderDown, FolderUp, Focus, Palette } from 'lucide-react';
import { type ReactNode, useContext, useEffect, useRef, useState } from 'react';

import { type Outcome, runExport } from '../lib/actions';
import { saveModel } from '../lib/export';
import { GameRootContext } from '../lib/gameRoot';
import { type ModelImportSource, requestModelImport } from '../lib/mods';
import { isAssembly, type ModelStats, type RenderMode, type Side } from '../lib/scene';
import { AnimationBar } from './AnimationBar';
import { CaptureButtons } from './CaptureButtons';
import { SavedNote } from './copy';
import { ErrorPanel } from './ErrorPanel';
import { MaterialsPanel } from './MaterialsPanel';
import { BusyOverlay, StageSkeleton } from './skeleton';
import { useBufferedScene } from './useBufferedScene';

/** A model's size in one line, for the footer. */
function describeStats(stats: ModelStats): string {
  const size = stats.size.map((side) => side.toFixed(2)).join(' × ');
  return `${stats.meshes} meshes · ${stats.triangles.toLocaleString('en-US')} triangles · ${size} m`;
}

const sides: [Side, string][] = [
  ['front', 'Front'],
  ['three-quarter', '¾'],
  ['side', 'Side'],
  ['back', 'Back'],
];

const modes: { mode: RenderMode; label: string; hint: string }[] = [
  { mode: 'lit', label: 'Lit (textures and lights)', hint: 'Textures and lights: the model as it is meant to look' },
  { mode: 'unlit', label: 'Unlit (textures only)', hint: 'Textures without lighting: the raw colours' },
  { mode: 'clay', label: 'Clay (shape only)', hint: 'No textures, plain grey under the lights: the shape only' },
  {
    mode: 'normals',
    label: 'Normals (surface directions)',
    hint: 'Which way each surface faces, as colours: shows flipped or broken faces',
  },
  { mode: 'wireframe', label: 'Wireframe (triangle edges)', hint: 'Triangle edges only: the mesh density' },
];

/**
 * A GLB file on disk in an orbitable 3D view; `actions` go in the header bar. A new `path` loads under the model on
 * screen, which stays (blurred, under a spinner) until the new one fades in. `busy` says the caller is preparing a
 * new GLB (an assembly), shown the same way; `banner` reports a problem without losing the model on screen.
 */
export function ModelView({
  path,
  title,
  actions,
  busy = null,
  banner = null,
  sourceNote = null,
  animation = null,
  keepView = false,
  ownExport = false,
  initialMaterials = false,
  allowModelImport = true,
  importSource,
}: {
  path: string;
  title: string;
  actions?: ReactNode;
  busy?: string | null;
  banner?: string | null;
  sourceNote?: string | null;
  /** Looks at the next model from where this one is looked at, and offers the sides of a person. */
  keepView?: boolean;
  /** `actions` export the model themselves. */
  ownExport?: boolean;
  initialMaterials?: boolean;
  allowModelImport?: boolean;
  importSource?: ModelImportSource;
  /** A GLB whose animations play on this model (a clip exported on its own): switching clips keeps the model. */
  animation?: string | null;
}) {
  const root = useContext(GameRootContext);
  const stage = useRef<HTMLDivElement>(null);
  // Kept from one model to the next.
  const [mode, setMode] = useState<RenderMode>('lit');
  const [saved, setSaved] = useState<Outcome | null>(null);
  // Kept open from one model to the next, like the render mode.
  const [showMaterials, setShowMaterials] = useState(initialMaterials);
  /** Several models placed together (a weapon from its parts): no single GLB to export or report on. */
  const assembly = isAssembly(path);

  const { handle, stats, error, loading } = useBufferedScene(stage, path, { mode, keepView });
  // The clip's animations, loaded onto the model on screen; null: the model's own.
  const [clips, setClips] = useState<{ name: string; duration: number }[] | null>(null);
  const [clipLoading, setClipLoading] = useState(false);
  const [clipError, setClipError] = useState<string | null>(null);
  useEffect(() => {
    setClips(null);
    setClipError(null);
    if (!handle || !animation) return;
    let current = true;
    setClipLoading(true);
    handle.loadAnimations(animation).then(
      (list) => {
        if (!current) return;
        setClips(list);
        setClipLoading(false);
      },
      (failure: unknown) => {
        if (!current) return;
        setClipError(`Cannot load this clip: ${String(failure)}`);
        setClipLoading(false);
      },
    );
    return () => {
      current = false;
    };
  }, [handle, animation]);
  const animations = clips ?? stats?.animations ?? [];

  useEffect(() => {
    setSaved(null);
  }, [path]);

  return (
    <main aria-label={title} className="flex min-w-0 flex-1 flex-col">
      <div className="flex h-8 shrink-0 items-center gap-3 border-b border-border bg-card px-3 text-xs text-muted-foreground">
        <span className="min-w-0 flex-1 truncate text-foreground" title={title}>
          {title}
        </span>
        <SavedNote outcome={saved} className="max-w-72" />
        <span className="flex shrink-0 items-center gap-1 whitespace-nowrap">
          {actions}
          <CaptureButtons view={() => handle?.capturable ?? null} name={title} onDone={setSaved} />
          {!assembly && !ownExport && (
            <button
              type="button"
              title="Export the model, linked images and every native material texture as DDS"
              disabled={!root}
              onClick={() => root && runExport(() => saveModel(root, path), setSaved)}
              className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
            >
              <FolderDown className="size-3.5" />
              <span className="hidden lg:inline">Export</span>
            </button>
          )}
          {!assembly && !ownExport && allowModelImport && (
            <button
              type="button"
              title={`Import a replacement for ${title} into the separate mods folder`}
              disabled={!root}
              onClick={() => requestModelImport(title, importSource)}
              className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
            >
              <FolderUp className="size-3.5" />
              <span className="hidden lg:inline">Import</span>
            </button>
          )}
          <label className="flex items-center gap-1" title={modes.find((item) => item.mode === mode)?.hint}>
            <Eye className="size-3.5" />
            <select
              aria-label="Render mode"
              value={mode}
              onChange={(event) => {
                const next = modes.find((item) => item.mode === event.target.value)?.mode ?? 'lit';
                handle?.setMode(next);
                setMode(next);
              }}
              className={`h-6 rounded-sm border border-border bg-background px-1 text-foreground ${keepView ? 'max-w-20' : 'max-w-40'}`}
            >
              {modes.map((item) => (
                <option key={item.mode} value={item.mode} title={item.hint}>
                  {item.label}
                </option>
              ))}
            </select>
          </label>
          <button
            type="button"
            onClick={() => handle?.frame()}
            title="Frame the whole model"
            className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
          >
            <Focus className="size-3.5" />
            <span className={keepView ? 'sr-only' : 'hidden lg:inline'}>Frame</span>
          </button>
          <button
            type="button"
            aria-pressed={showMaterials}
            title="Each material's textures and why one is missing"
            onClick={() => setShowMaterials(!showMaterials)}
            className={`inline-flex h-6 items-center gap-1 rounded-sm px-1.5 ${
              showMaterials ? 'bg-primary/15 text-foreground' : 'text-foreground hover:bg-muted'
            }`}
          >
            <Palette className="size-3.5" />
            <span className={keepView ? 'sr-only' : 'hidden lg:inline'}>Materials</span>
          </button>
        </span>
      </div>
      <div className="flex min-h-0 flex-1">
        <div className="relative flex min-w-0 flex-1 flex-col">
          <div ref={stage} className="absolute inset-0" />
          {keepView && stats && (
            <div
              role="group"
              aria-label="Sides"
              className="absolute bottom-3 left-1/2 z-20 flex -translate-x-1/2 gap-0.5 rounded-md border border-border bg-card p-0.5 text-xs"
            >
              {sides.map(([side, label]) => (
                <button
                  key={side}
                  type="button"
                  onClick={() => handle?.lookFrom(side)}
                  className="h-6 rounded-sm px-2 text-foreground hover:bg-muted"
                >
                  {label}
                </button>
              ))}
            </div>
          )}
          {!stats && !error && <StageSkeleton label={busy ?? 'Loading model…'} />}
          {stats && (loading || busy || clipLoading) && (
            <BusyOverlay label={busy ?? (clipLoading ? 'Loading the clip…' : 'Loading model…')} />
          )}
          {!stats && error && (
            <div className="absolute inset-0 flex">
              <ErrorPanel title="This model cannot be shown" error={error} />
            </div>
          )}
          {stats && sourceNote && !(banner ?? error ?? clipError) && (
            <p className="absolute inset-x-3 top-3 z-20 rounded-md border border-border bg-card/95 px-3 py-1.5 text-xs text-muted-foreground">
              {sourceNote}
            </p>
          )}
          {stats && (banner ?? error ?? clipError) && (
            <p
              role="alert"
              className="absolute inset-x-3 top-3 z-20 rounded-md border border-destructive/40 bg-card/95 px-3 py-1.5 text-xs text-destructive"
            >
              {banner ?? error ?? clipError}
            </p>
          )}
        </div>
        {showMaterials && <MaterialsPanel glb={assembly ? null : path} handle={stats ? handle : null} />}
      </div>
      {stats && handle && animations.length > 0 && <AnimationBar handle={handle} animations={animations} />}
      <p className="flex h-6 shrink-0 items-center gap-3 border-t border-border bg-card px-3 text-xs whitespace-nowrap text-muted-foreground">
        <span className="truncate">Drag to orbit · right-drag to pan · wheel to zoom</span>
        {stats && (
          <span className="ml-auto truncate font-mono tabular-nums" title={describeStats(stats)}>
            {describeStats(stats)}
          </span>
        )}
        {stats && (
          <span
            className={`shrink-0 ${stats.missingTextures.length > 0 ? 'text-warning' : ''}`}
            title={
              stats.missingTextures.length > 0
                ? ['Missing (the materials show without them):', ...stats.missingTextures].join('\n')
                : undefined
            }
          >
            {stats.textures} textures
            {stats.missingTextures.length > 0 && `, ${stats.missingTextures.length} missing`}
          </span>
        )}
      </p>
    </main>
  );
}

/**
 * The 3D view's frame while its first GLB is being prepared (an export, an assembly): same header, stage and footer
 * as {@link ModelView}, so nothing moves when the model arrives. `error` replaces the stage with the reason.
 */
export function ModelViewSkeleton({
  title,
  label,
  actions,
  error = null,
}: {
  title: string;
  label: string;
  actions?: ReactNode;
  error?: string | null;
}) {
  return (
    <main aria-label={title} aria-busy={error === null} className="flex min-w-0 flex-1 flex-col">
      <div className="flex h-8 shrink-0 items-center gap-3 border-b border-border bg-card px-3 text-xs text-muted-foreground">
        <span className="min-w-0 flex-1 truncate text-foreground" title={title}>
          {title}
        </span>
        <span className="flex shrink-0 items-center gap-1 whitespace-nowrap">{actions}</span>
      </div>
      {error === null ? (
        <StageSkeleton label={label} />
      ) : (
        <ErrorPanel title="This model cannot be shown" error={error} />
      )}
      <p className="h-6 shrink-0 border-t border-border bg-card px-3 text-xs leading-6 text-muted-foreground">
        Drag to orbit · right-drag to pan · wheel to zoom
      </p>
    </main>
  );
}
