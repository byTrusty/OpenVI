import {
  Bookmark,
  Move3d,
  Rotate3d,
  Scaling,
  RotateCcw,
  EyeOff,
  Compass,
  Footprints,
  SunDim,
  Layers,
  Map as MapIcon,
  MapPin,
  Search,
  Sun,
  Trash2,
  Waves,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';

import type { Outcome } from '../lib/actions';
import { type CatalogProgress, describeStep, onCatalogProgress } from '../lib/catalog';
import {
  mapCell,
  mapLights,
  mapRoads,
  mapShape,
  mapShapes,
  mapWeathers,
  type ShapeKind,
  worldModels,
  worldTextures,
  worldTree,
  releaseWorld,
} from '../lib/map';
import type { MapPoints } from '../lib/mapScene';
import { mapModPreview, type MapModPreview } from '../lib/mods';
import { forgetPlace, placeText, readPlace, savedPlaces, savePlace } from '../lib/savedPlaces';
import { type Weather, weatherLabel } from '../lib/weather';
import { countModels, findModels, groundNear, placementsOf } from '../lib/worldFind';
import type { Picked, WorldHandle, WorldMode, WorldStatus } from '../lib/worldScene';
import { readTree } from '../lib/worldTree';
import { keepLastView, lastView, type WorldStart } from '../lib/worldView';
import { CaptureButtons } from './CaptureButtons';
import { CopyButton, SavedNote } from './copy';
import { Properties } from './preview';

const presets: [string, number][] = [
  ['Dawn', 6],
  ['Morning', 9],
  ['Noon', 12.5],
  ['Afternoon', 15.5],
  ['Sunset', 19.2],
  ['Night', 22.5],
];

type WorldLayer = 'roads' | 'lights' | ShapeKind;

const layerList: { id: WorldLayer; label: string; hint: string }[] = [
  { id: 'roads', label: 'Roads and paths', hint: 'Freeways red, main roads amber, streets grey, boat paths blue' },
  { id: 'lights', label: 'Lights', hint: 'Every light outdoors, in its colour; they show at dusk and by night' },
  {
    id: 'collision',
    label: 'Collision',
    hint: 'What stops people and cars, a colour a surface; the first time finds where each piece lies (a few minutes)',
  },
  {
    id: 'navigation',
    label: 'Navigation mesh',
    hint: 'Where people may walk; the first time finds where each piece lies (a few minutes)',
  },
];

const compass = ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'];

/**
 * The world in 3D, flown through freely, in the spirit of CodeWalker: the whole map at once through the game's own
 * stand-ins, sharper and sharper around the camera; an Environment panel sets the hour, the weather, the detail and the
 * speed.
 */
export function WorldView({
  editMode,
  modRevision,
  root,
  active,
  points,
  models,
  start,
  onBack,
  onFind,
}: {
  root: string;
  editMode: boolean;
  modRevision: number;
  active: boolean;
  points: MapPoints;
  /** Names of the models `points` place. */
  models: string[];
  start: WorldStart;
  onBack: () => void;
  onFind: (model: string) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const handle = useRef<WorldHandle | null>(null);
  const activeRef = useRef(active);
  const editModeRef = useRef(editMode);
  editModeRef.current = editMode;
  const viewRef = useRef<string | null>(null);
  const [modPreview, setModPreview] = useState<MapModPreview | null>(null);
  const [modError, setModError] = useState<string | null>(null);

  useEffect(() => {
    activeRef.current = active;
    handle.current?.setActive(active);
  }, [active]);
  const cameraRequest = useRef<{ root: string; start: WorldStart } | null>(null);
  const [status, setStatus] = useState<WorldStatus | null>(null);
  const [hour, setHour] = useState(10.5);
  const [water, setWater] = useState(true);
  const [shadows, setShadows] = useState(true);
  const [walking, setWalking] = useState(false);
  const [speed, setSpeed] = useState(25);
  const [detail, setDetail] = useState(1);
  const [target, setTarget] = useState('');
  const [targetError, setTargetError] = useState<string | null>(null);
  const [mode, setMode] = useState<WorldMode>('lit');
  const [weathers, setWeathers] = useState<Weather[]>([]);
  /** Its name; empty is a plain clear sky. */
  const [weather, setWeather] = useState('Sunny');
  const [layers, setLayers] = useState<ReadonlySet<WorldLayer>>(new Set());
  const [busyLayers, setBusyLayers] = useState<ReadonlySet<WorldLayer>>(new Set());
  const [layerError, setLayerError] = useState<string | null>(null);
  const [progress, setProgress] = useState<CatalogProgress | null>(null);
  const [query, setQuery] = useState('');
  /** Where the model being looked for stands, and which of these places one is at. */
  const [found, setFound] = useState<{
    name: string;
    places: { x: number; y: number; z: number }[];
    at: number;
  } | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [tools, setTools] = useState(false);
  const [transformMode, setTransformMode] = useState<'translate' | 'rotate' | 'scale'>('translate');
  const [places, setPlaces] = useState(() => savedPlaces(root));
  const [saved, setSaved] = useState<Outcome | null>(null);

  /** Whether the world's tree is there; before, what is being read. */
  const [tree, setTree] = useState<{ state: 'loading' } | { state: 'ready' } | { state: 'failed'; error: string }>({
    state: 'loading',
  });
  /** Counts the views mounted: each gets the settings anew. */
  const [mounted, setMounted] = useState(0);

  useEffect(() => {
    const element = host.current;
    if (!element) return;
    let disposed = false;
    const viewId = crypto.randomUUID();
    viewRef.current = viewId;
    void import('../lib/worldScene').then(({ mountWorld }) => {
      if (disposed) return;
      const resume = cameraRequest.current?.root === root && cameraRequest.current.start === start;
      const camera = resume ? lastView(root) : start;
      cameraRequest.current = { root, start };
      handle.current = mountWorld(
        element,
        {
          models: (keys, farOnes) => worldModels(root, viewId, keys, farOnes),
          textures: (keys) => worldTextures(root, viewId, keys),
          cell: (column, row, size, detailOf) => mapCell(root, column, row, size, detailOf),
          groundAt: (x, y) => groundNear(points.positions, x, y),
        },
        setStatus,
        setPicked,
        camera,
      );
      handle.current.setActive(false);
      setMounted((count) => count + 1);
      setTree({ state: 'loading' });
      Promise.all([worldTree(root, viewId), mapModPreview(root, viewId, editModeRef.current)]).then(
        ([buffer, mods]) => {
          if (disposed) return;
          handle.current?.setTree(readTree(buffer));
          handle.current?.setActive(activeRef.current);
          setModPreview(mods);
          setTree({ state: 'ready' });
        },
        (error: unknown) => !disposed && setTree({ state: 'failed', error: String(error) }),
      );
    });
    return () => {
      disposed = true;
      const view = handle.current?.view();
      if (view) keepLastView(root, view);
      handle.current?.dispose();
      handle.current = null;
      viewRef.current = null;
      void releaseWorld(viewId).catch(() => {});
    };
  }, [root, points, start]);

  useEffect(() => {
    const view = viewRef.current;
    if (!active || !view || tree.state !== 'ready') return;
    let current = true;
    mapModPreview(root, view, editMode).then(
      (mods) => {
        if (viewRef.current !== view) return;
        handle.current?.invalidateModels(mods.changed);
        if (!current) return;
        setModPreview(mods);
        setModError(null);
      },
      (error: unknown) => {
        if (current) setModError(String(error));
      },
    );
    return () => {
      current = false;
    };
  }, [root, active, editMode, modRevision, tree.state]);

  useEffect(() => handle.current?.setTransformMode(tools ? transformMode : null), [tools, transformMode, mounted]);

  useEffect(() => handle.current?.setTime(hour), [hour, mounted]);
  useEffect(() => handle.current?.setWater(water), [water, mounted]);
  useEffect(() => handle.current?.setShadows(shadows), [shadows, mounted]);
  useEffect(() => handle.current?.setSpeed(speed), [speed, mounted]);
  useEffect(() => handle.current?.setDetail(detail), [detail, mounted]);

  useEffect(() => handle.current?.setMode(mode), [mode, mounted]);
  useEffect(
    () => handle.current?.setWeather(weathers.find((item) => item.name === weather) ?? null),
    [weather, weathers, mounted],
  );
  useEffect(() => {
    let current = true;
    mapWeathers(root).then(
      (list) => current && setWeathers(list),
      (error: unknown) => current && setLayerError(String(error)),
    );
    const stop = onCatalogProgress((step) => current && setProgress(step));
    return () => {
      current = false;
      void stop.then((unlisten) => unlisten());
    };
  }, [root]);

  const counts = useMemo(() => countModels(points.models, models.length), [points, models]);
  const matches = useMemo(() => findModels(models, counts, query, 12), [models, counts, query]);

  /** Looks at a placement from a little above and to the south. */
  function goTo(place: { x: number; y: number; z: number }) {
    handle.current?.teleport(place.x, place.y - 12, { z: place.z + 5, yaw: 0, pitch: -0.3 });
  }

  function look(index: number, name: string) {
    const view = handle.current?.view();
    if (!view) return;
    const list = placementsOf(points.positions, points.models, index, view);
    const first = list[0];
    if (!first) return;
    setFound({ name, places: list, at: 0 });
    setQuery('');
    goTo(first);
  }

  function step(by: number) {
    if (!found) return;
    const next = (found.at + by + found.places.length) % found.places.length;
    const place = found.places[next];
    if (!place) return;
    setFound({ ...found, at: next });
    goTo(place);
  }

  async function toggle(id: WorldLayer, on: boolean) {
    setLayers((previous) => new Set(on ? [...previous, id] : [...previous].filter((other) => other !== id)));
    const view = handle.current;
    if (!view) return;
    if (!on) {
      if (id === 'roads') view.setRoads(null);
      else if (id === 'lights') view.setLights(null);
      else view.setShapes(id, null, () => Promise.resolve(null));
      return;
    }
    setBusyLayers((previous) => new Set([...previous, id]));
    setLayerError(null);
    try {
      if (id === 'roads') view.setRoads(await mapRoads(root));
      else if (id === 'lights') view.setLights(await mapLights(root));
      else view.setShapes(id, await mapShapes(root, id), (shape) => mapShape(root, id, shape.offset));
    } catch (error) {
      setLayerError(String(error));
      setLayers((previous) => new Set([...previous].filter((other) => other !== id)));
    } finally {
      setBusyLayers((previous) => new Set([...previous].filter((other) => other !== id)));
      setProgress(null);
    }
  }

  /** On the ground, held by the collision: the first time finds where each piece lies (a few minutes). */
  async function toggleWalking(on: boolean) {
    setWalking(on);
    const view = handle.current;
    if (!view) return;
    if (!on) {
      view.setWalking(null, () => Promise.resolve(null));
      return;
    }
    setLayerError(null);
    try {
      view.setWalking(await mapShapes(root, 'collision'), (shape) => mapShape(root, 'collision', shape.offset));
    } catch (error) {
      setLayerError(String(error));
      setWalking(false);
    } finally {
      setProgress(null);
    }
  }

  function teleport() {
    const place = readPlace(target);
    setTargetError(place ? null : 'Type x, y or x, y, z');
    if (place) handle.current?.teleport(place.x, place.y, place);
  }

  function keep() {
    const view = handle.current?.view();
    if (!view) return;
    const name = target.trim() && !readPlace(target) ? target.trim() : `${view.x.toFixed(0)}, ${view.y.toFixed(0)}`;
    setPlaces(savePlace(root, { name, ...view }));
    setTarget('');
  }

  const clock = `${String(Math.floor(hour)).padStart(2, '0')}:${String(Math.round((hour % 1) * 60) % 60).padStart(2, '0')}`;
  return (
    <main
      aria-label="World"
      className="relative flex min-w-0 flex-1"
      onKeyDown={(event) => {
        if (
          event.target instanceof HTMLElement &&
          event.target.closest('input, textarea, select, [contenteditable="true"]')
        )
          return;
        if (event.code === 'KeyT' && !event.ctrlKey && !event.altKey && !event.metaKey && !event.repeat) {
          event.preventDefault();
          event.stopPropagation();
          setTools((shown) => !shown);
        }
      }}
    >
      <div ref={host} className="absolute inset-0" />
      <div className="absolute top-3 left-3 flex max-w-[calc(100%-20rem)] flex-wrap items-center gap-2 rounded-md border border-border bg-card p-2 text-xs">
        <button
          type="button"
          onClick={onBack}
          className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
        >
          <MapIcon className="size-3.5" />
          From above
        </button>
        <button
          type="button"
          aria-pressed={tools}
          onClick={() => setTools(!tools)}
          className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
          title="Toggle inspection toolbar (T)"
        >
          <Move3d className="size-3.5" /> Tools (T)
        </button>
        {(status?.inspectionChanges ?? 0) > 0 && (
          <button
            type="button"
            onClick={() => handle.current?.resetInspection()}
            className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-warning hover:bg-muted"
          >
            <RotateCcw className="size-3.5" /> Reset all ({status?.inspectionChanges})
          </button>
        )}
        <span className="h-4 w-px bg-border" />
        <MapPin className="size-3.5 text-primary" />
        <input
          aria-label="Teleport to x, y"
          value={target}
          onChange={(event) => setTarget(event.target.value)}
          onKeyDown={(event) => event.key === 'Enter' && teleport()}
          placeholder="Teleport: x, y, z"
          title="Enter goes there; a name typed here names the place kept with the bookmark"
          className="h-6 w-40 rounded-sm border border-border bg-background px-2 font-mono text-foreground"
        />
        {targetError && <span className="text-destructive">{targetError}</span>}
        <button
          type="button"
          title="Keep this view (under the name typed, or its coordinates)"
          aria-label="Keep this view"
          onClick={keep}
          className="grid size-6 place-items-center rounded-sm text-foreground hover:bg-muted"
        >
          <Bookmark className="size-3.5" />
        </button>
        {status && (
          <CopyButton
            text={placeText(handle.current?.view() ?? { x: status.x, y: status.y, z: status.z, yaw: 0, pitch: 0 })}
            label="Copy this view, to paste in the box"
          />
        )}
        <CaptureButtons view={() => handle.current?.capturable ?? null} name="world" onDone={setSaved} />
        <SavedNote outcome={saved} className="max-w-72 text-muted-foreground" />
        <span className="relative">
          <Search className="pointer-events-none absolute top-1.5 left-1.5 size-3 text-muted-foreground" />
          <input
            aria-label="Find a model in the world"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              const first = matches[0];
              if (event.key === 'Enter' && first) look(first.index, first.name);
              if (event.key === 'Escape') setQuery('');
            }}
            placeholder="Find a model"
            spellCheck={false}
            className="h-6 w-44 rounded-sm border border-border bg-background pr-2 pl-6 font-mono text-foreground"
          />
          {matches.length > 0 && (
            <ul className="absolute top-7 left-0 z-10 w-72 rounded-md border border-border bg-card py-1">
              {matches.map((item) => (
                <li key={item.index}>
                  <button
                    type="button"
                    onClick={() => look(item.index, item.name)}
                    className="flex h-6 w-full items-center gap-2 px-2 text-left hover:bg-secondary"
                  >
                    <span className="min-w-0 flex-1 truncate font-mono text-foreground">{item.name}</span>
                    <span className="font-mono text-muted-foreground tabular-nums">{item.count}×</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </span>
        {found && (
          <span className="inline-flex h-6 items-center rounded-sm bg-secondary text-foreground">
            <button
              type="button"
              aria-label="Previous place"
              onClick={() => step(-1)}
              className="h-6 px-1.5 hover:bg-muted"
            >
              ‹
            </button>
            <span className="max-w-44 truncate font-mono" title={found.name}>
              {found.name}
            </span>
            <span className="px-1.5 font-mono text-muted-foreground tabular-nums">
              {found.at + 1}/{found.places.length}
            </span>
            <button type="button" aria-label="Next place" onClick={() => step(1)} className="h-6 px-1.5 hover:bg-muted">
              ›
            </button>
            <button
              type="button"
              aria-label="Stop looking for it"
              onClick={() => setFound(null)}
              className="grid size-6 place-items-center text-muted-foreground hover:text-foreground"
            >
              <X className="size-3" />
            </button>
          </span>
        )}
        {places.map((place) => (
          <span key={place.name} className="inline-flex h-6 items-center rounded-sm bg-secondary">
            <button
              type="button"
              title={placeText(place)}
              onClick={() => handle.current?.teleport(place.x, place.y, place)}
              className="h-6 max-w-40 truncate rounded-sm px-1.5 text-foreground hover:bg-muted"
            >
              {place.name}
            </button>
            <button
              type="button"
              aria-label={`Forget ${place.name}`}
              title="Forget this place"
              onClick={() => setPlaces(forgetPlace(root, place.name))}
              className="grid size-6 place-items-center text-muted-foreground hover:text-foreground"
            >
              <Trash2 className="size-3" />
            </button>
          </span>
        ))}
      </div>
      <aside
        aria-label="Environment"
        className="absolute top-3 right-3 max-h-[calc(100%-1.5rem)] w-64 overflow-x-hidden overflow-y-auto rounded-md border border-border bg-card p-3 text-xs"
      >
        <header className="mb-2 flex items-center gap-2">
          <Sun className="size-3.5 text-primary" />
          <h2 className="font-title text-foreground">Environment</h2>
          <span className="ml-auto font-mono text-muted-foreground">{clock}</span>
        </header>
        <input
          aria-label="Time of day"
          type="range"
          min={0}
          max={24}
          step={0.1}
          value={hour}
          onChange={(event) => setHour(Number(event.target.value))}
          className="w-full accent-primary"
        />
        <div className="mt-2 grid grid-cols-3 gap-1">
          {presets.map(([label, value]) => (
            <button
              key={label}
              type="button"
              onClick={() => setHour(value)}
              className="h-6 rounded-sm bg-secondary text-muted-foreground hover:text-foreground"
            >
              {label}
            </button>
          ))}
        </div>
        <p className="mt-3 rounded-sm border border-border px-2 py-1.5" role="status">
          {editMode
            ? `Mods shown · ${modPreview?.models ?? 0} models · ${modPreview?.textures ?? 0} textures`
            : 'Original map · Enable Edit Mode to preview mods'}
        </p>
        {modError && (
          <p role="alert" className="mt-2 text-warning">
            Mods could not refresh: {modError}
          </p>
        )}
        {modPreview && modPreview.warnings.length > 0 && (
          <details className="mt-2 text-warning">
            <summary>Mod preview notes ({modPreview.warnings.length})</summary>
            {modPreview.warnings.map((warning) => (
              <p key={warning} className="mt-1 break-words">
                {warning}
              </p>
            ))}
          </details>
        )}
        <label className="mt-3 flex items-center gap-2 text-muted-foreground">
          <input
            type="checkbox"
            checked={water}
            onChange={(event) => setWater(event.target.checked)}
            className="accent-primary"
          />
          <Waves className="size-3.5" />
          Sea
        </label>
        <label className="mt-1 flex items-center gap-2 text-muted-foreground" title="The sun's shadows near the camera">
          <input
            type="checkbox"
            checked={shadows}
            onChange={(event) => setShadows(event.target.checked)}
            className="accent-primary"
          />
          <SunDim className="size-3.5" />
          Shadows
        </label>
        <label
          className="mt-1 flex items-center gap-2 text-muted-foreground"
          title="Walks on the ground, stopped by walls (the game's collision); Shift runs"
        >
          <input
            type="checkbox"
            checked={walking}
            onChange={(event) => void toggleWalking(event.target.checked)}
            className="accent-primary"
          />
          <Footprints className="size-3.5" />
          On foot
        </label>
        <div className="mt-3 grid grid-cols-2 gap-2">
          <select
            aria-label="Weather"
            value={weather}
            title="The game's weathers: their light, haze and fog at this hour; clouds and rain are not drawn"
            onChange={(event) => setWeather(event.target.value)}
            className="h-6 min-w-0 rounded-sm border border-border bg-background px-1 text-foreground"
          >
            <option value="">Plain sky</option>
            {weathers.map((item) => (
              <option key={item.name} value={item.name}>
                {weatherLabel(item.name)}
              </option>
            ))}
          </select>
          <select
            aria-label="Render mode"
            value={mode}
            onChange={(event) => {
              const next = event.target.value;
              setMode(next === 'clay' || next === 'wireframe' ? next : 'lit');
            }}
            className="h-6 rounded-sm border border-border bg-background px-1 text-foreground"
          >
            <option value="lit">Lit</option>
            <option value="clay">Clay</option>
            <option value="wireframe">Wireframe</option>
          </select>
        </div>
        <fieldset className="mt-3 border-t border-border pt-2">
          <legend className="sr-only">Layers</legend>
          <p className="mb-1 flex items-center gap-2 text-foreground">
            <Layers className="size-3.5 text-primary" />
            Layers
          </p>
          {layerList.map(({ id, label, hint }) => (
            <label key={id} title={hint} className="flex h-6 items-center gap-2 text-muted-foreground">
              <input
                type="checkbox"
                checked={layers.has(id)}
                disabled={busyLayers.has(id)}
                onChange={(event) => void toggle(id, event.target.checked)}
                className="accent-primary"
              />
              {label}
              {busyLayers.has(id) && <span className="ml-auto truncate text-highlight">reading…</span>}
            </label>
          ))}
          {busyLayers.size > 0 && progress && (
            <p className="truncate text-muted-foreground" title={describeStep(progress)}>
              {describeStep(progress)}
            </p>
          )}
          {layerError && <p className="text-destructive select-text">{layerError}</p>}
        </fieldset>
        <div className="mt-3 flex items-center gap-2 text-muted-foreground">
          Draw distance
          <button
            type="button"
            title="Draw a smaller area: fewer models to load"
            onClick={() => setDetail(Math.max(detail - 0.25, 0.5))}
            className="ml-auto size-6 rounded-sm bg-secondary text-foreground"
          >
            −
          </button>
          <span className="w-16 text-center font-mono text-foreground">×{detail}</span>
          <button
            type="button"
            title="Draw a larger area: more models to load"
            onClick={() => setDetail(Math.min(detail + 0.25, 3))}
            className="size-6 rounded-sm bg-secondary text-foreground"
          >
            +
          </button>
        </div>
        <label className="mt-3 block text-muted-foreground">
          <span className="flex">
            Speed<span className="ml-auto font-mono text-foreground">{speed.toFixed(0)} m/s</span>
          </span>
          <input
            type="range"
            min={2}
            max={300}
            value={speed}
            onChange={(event) => setSpeed(Number(event.target.value))}
            className="w-full accent-primary"
          />
        </label>
        <p className="mt-2 text-muted-foreground">
          Click an entity · drag to look · WASD or ZQSD to fly · Space and C up and down · Shift faster · wheel sets the
          speed
        </p>
      </aside>
      {tree.state !== 'ready' && (
        <div
          role="status"
          className="absolute top-1/2 left-1/2 w-96 -translate-x-1/2 -translate-y-1/2 rounded-md border border-border bg-card p-4 text-xs"
        >
          <h2 className="font-title text-sm text-foreground">
            {tree.state === 'failed' ? 'The world cannot be shown' : 'Building the world'}
          </h2>
          {tree.state === 'failed' ? (
            <p className="mt-1 text-destructive select-text">{tree.error}</p>
          ) : (
            <p className="mt-1 text-muted-foreground">
              {progress ? describeStep(progress) : 'Reading its levels of detail…'}
              <br />
              Only the first time: it is kept for this version of the game.
            </p>
          )}
        </div>
      )}
      {tools && (
        <aside
          aria-label="Inspection tools"
          className="absolute top-28 left-3 w-64 rounded-md border border-border bg-card p-3 text-xs"
        >
          <h2 className="mb-2 font-title text-foreground">Inspection tools</h2>
          <div className="flex gap-1">
            {(
              [
                { mode: 'translate', label: 'Move', Icon: Move3d },
                { mode: 'rotate', label: 'Rotate', Icon: Rotate3d },
                { mode: 'scale', label: 'Scale', Icon: Scaling },
              ] as const
            ).map(({ mode: tool, label, Icon }) => (
              <button
                key={tool}
                type="button"
                aria-pressed={transformMode === tool}
                onClick={() => setTransformMode(tool)}
                className={
                  'inline-flex h-6 items-center gap-1 rounded-sm px-2 ' +
                  (transformMode === tool ? 'bg-secondary text-foreground' : 'text-muted-foreground hover:bg-muted')
                }
              >
                <Icon className="size-3.5" /> {label}
              </button>
            ))}
          </div>
          <div className="mt-2 flex flex-wrap gap-1">
            <button
              type="button"
              disabled={!picked}
              onClick={() => handle.current?.hideSelected()}
              className="inline-flex h-6 items-center gap-1 rounded-sm px-2 hover:bg-muted disabled:opacity-35"
            >
              <EyeOff className="size-3.5" /> Hide selected
            </button>
            <button
              type="button"
              disabled={!picked}
              onClick={() => handle.current?.resetSelected()}
              className="inline-flex h-6 items-center gap-1 rounded-sm px-2 hover:bg-muted disabled:opacity-35"
            >
              <RotateCcw className="size-3.5" /> Reset selected
            </button>
            <button
              type="button"
              disabled={!status?.inspectionChanges}
              onClick={() => handle.current?.resetInspection()}
              className="inline-flex h-6 items-center gap-1 rounded-sm px-2 hover:bg-muted disabled:opacity-35"
            >
              <RotateCcw className="size-3.5" /> Reset all
            </button>
          </div>
          <p className="mt-2 text-muted-foreground">
            Select an object, then drag a gizmo axis. Changes affect only this rendered placement, not its LOD family or
            collision.
          </p>
          <p className="mt-1 text-warning">
            Temporary: cleared when the world closes. Saved camera positions never include edits.
          </p>
        </aside>
      )}
      {picked && (
        <aside
          aria-label="Entity"
          className="absolute right-3 bottom-3 w-72 rounded-md border border-border bg-card p-3 text-xs"
        >
          <header className="mb-2 flex items-center gap-2">
            <h2 className="min-w-0 flex-1 truncate font-mono text-foreground select-text">{picked.name}</h2>
            <button
              type="button"
              aria-label="Close"
              onClick={() => {
                setPicked(null);
                handle.current?.unpick();
              }}
              className="grid size-5 place-items-center rounded-sm hover:bg-muted"
            >
              <X className="size-3.5" />
            </button>
          </header>
          <Properties
            rows={[
              ['Model', picked.name, true],
              ['Position', [picked.x, picked.y, picked.z].map((value) => value.toFixed(1)).join(', '), true],
              ['Detail', { high: 'Up close', low: 'Stand-in', far: 'Distant stand-in' }[picked.detail]],
              ['Distance', `${picked.distance.toFixed(0)} m`, true],
            ]}
          />
          <button
            type="button"
            onClick={() => onFind(picked.name)}
            className="mt-2 inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
          >
            <Search className="size-3.5" />
            Find its model
          </button>
        </aside>
      )}
      {status && (
        <div className="absolute bottom-3 left-3 rounded-md border border-border bg-card px-3 py-2 font-mono text-xs text-muted-foreground">
          <p className="flex items-center gap-2 text-foreground">
            <Compass className="size-3.5 text-primary" />
            {compass[Math.round(status.heading / 45) % 8]} {status.heading.toFixed(0)}° · {status.fps} fps
          </p>
          <p>
            {status.x.toFixed(1)} {status.y.toFixed(1)} {status.z.toFixed(1)}
          </p>
          <p>
            {status.models} models · {status.placed} placed · {status.calls} calls
            {status.waiting > 0 && ` · ${status.waiting} to come`}
            {status.fetching && ` · ${status.fetching}…`}
          </p>
          {status.error && <p className="max-w-80 truncate text-destructive">{status.error}</p>}
        </div>
      )}
    </main>
  );
}
