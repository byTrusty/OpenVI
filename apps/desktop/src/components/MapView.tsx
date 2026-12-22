import { ArrowLeft, Box, Crosshair, Layers, Map as MapIcon, Plane, Search } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';

import {
  at,
  type MapArea,
  mapArea,
  mapGrids,
  mapGround,
  type MapInfo,
  mapInfo,
  mapLights,
  mapPoints,
  mapRoads,
} from '../lib/map';
import type { MapHandle, MapPoints } from '../lib/mapScene';
import { lastView, type WorldStart } from '../lib/worldView';
import { ErrorPanel } from './ErrorPanel';
import { LoadingPanel, StepProgress } from './LoadingPanel';
import { ModelView } from './ModelView';
import { PreviewPane, PreviewSection, Properties } from './preview';
import { useSection } from './useSection';
import { WorldView } from './WorldView';

type Layer = 'entities' | 'interiors' | 'roads' | 'lights' | 'ground' | 'grid';

const layerList: { id: Layer; label: string; hint: string }[] = [
  { id: 'entities', label: 'Entities', hint: 'Everything the map files place, coloured by height' },
  { id: 'interiors', label: 'Interiors', hint: 'White squares' },
  { id: 'roads', label: 'Roads and paths', hint: 'Freeways red, main roads amber, streets grey, boat paths blue' },
  { id: 'lights', label: 'Lights', hint: 'Every light outdoors, in its colour' },
  { id: 'ground', label: 'Height map', hint: "The game's height map, lit from the side" },
  { id: 'grid', label: 'Streaming grid', hint: 'The largest cells the game streams the world by' },
];

type MapData = { info: MapInfo; points: MapPoints };

/** Everything the map shows: what it places, and the module that draws it. */
async function loadMap(root: string): Promise<MapData> {
  const info = await mapInfo(root);
  const [buffer, scene] = await Promise.all([mapPoints(root), import('../lib/mapScene')]);
  return { info, points: scene.readPoints(buffer) };
}

/**
 * The map: the world in 3D, and from above every entity the map files place, coloured by height, where the filter box
 * lights up the entities whose model matches; a click shows an entity, whose model can be found in the explorer.
 */
export function MapView({
  editMode,
  modRevision,
  root,
  active,
  filter,
  onFind,
  focus,
}: {
  root: string;
  editMode: boolean;
  modRevision: number;
  active: boolean;
  filter: string;
  onFind: (model: string) => void;
  /** A point to centre on when the map opens (from the Interiors section), metres. */
  focus: { x: number; y: number } | null;
}) {
  const { loaded, progress, retry } = useSection(root, () => loadMap(root));
  const [picked, setPicked] = useState<number | null>(null);
  const host = useRef<HTMLDivElement>(null);
  const handle = useRef<MapHandle | null>(null);
  const activeRef = useRef(active);
  useEffect(() => {
    activeRef.current = active;
    handle.current?.setActive(active);
  }, [active]);
  /** Counts the scenes mounted: each one gets its layers anew. */
  const [mounted, setMounted] = useState(0);
  /** Layers put in the scene, or on their way. */
  const layersIn = useRef(new Set<Layer>());
  const [shown, setShown] = useState<ReadonlySet<Layer>>(new Set<Layer>(['entities', 'interiors']));
  const [busyLayers, setBusyLayers] = useState<ReadonlySet<Layer>>(new Set());
  const [layerError, setLayerError] = useState<string | null>(null);
  /** The area shown in 3D: being put together, ready, or failed. */
  const [area, setArea] = useState<
    | { state: 'loading'; x: number; y: number }
    | { state: 'ready'; x: number; y: number; value: MapArea }
    | { state: 'failed'; error: string }
    | null
  >(null);

  /** The free-flying world, from this point. */
  const [world, setWorld] = useState<WorldStart | null>(() => focus ?? lastView(root));
  /** The 3D area or the world replace the map: its scene is mounted again when the map comes back. */
  const mapHidden = area !== null || world !== null;

  const areaRequest = useRef(0);
  function openArea(x: number, y: number) {
    const request = ++areaRequest.current;
    setArea({ state: 'loading', x, y });
    mapArea(root, x, y, 100).then(
      (value) => {
        if (areaRequest.current === request) setArea({ state: 'ready', x, y, value });
      },
      (error: unknown) => {
        if (areaRequest.current === request) setArea({ state: 'failed', error: String(error) });
      },
    );
  }

  useEffect(() => {
    if (area?.state === 'ready' || area?.state === 'loading') openArea(area.x, area.y);
  }, [editMode, modRevision]);

  useEffect(() => {
    if (loaded.state !== 'ready' || !host.current || mapHidden) return;
    let disposed = false;
    const element = host.current;
    void import('../lib/mapScene').then(({ mountMap }) => {
      if (disposed) return;
      const interiors = new Float32Array(
        loaded.value.info.interiors.flatMap((interior) => [interior.position[0], interior.position[1]]),
      );
      handle.current = mountMap(element, loaded.value.points, interiors, setPicked);
      handle.current.setActive(activeRef.current);
      layersIn.current = new Set();
      setMounted((count) => count + 1);
      if (focus) handle.current.focus(focus.x, focus.y, 400);
    });
    return () => {
      disposed = true;
      handle.current?.dispose();
      handle.current = null;
    };
  }, [loaded, mapHidden]);

  // Models whose name contains the filter.
  const matching = useMemo(() => {
    if (loaded.state !== 'ready') return null;
    const needle = filter.trim().toLowerCase();
    if (!needle) return null;
    const found = new Set<number>();
    loaded.value.info.models.forEach((name, index) => {
      if (name.toLowerCase().includes(needle)) found.add(index);
    });
    return found;
  }, [loaded, filter]);

  useEffect(() => {
    for (const { id } of layerList) applyLayer(id, shown.has(id));
  }, [shown, mounted]);

  /** Shows or takes away a layer; what it is made of is read the first time. */
  function applyLayer(id: Layer, on: boolean) {
    const view = handle.current;
    if (!view) return;
    if (id === 'entities') view.showEntities(on);
    else if (id === 'interiors') view.showInteriors(on);
    else if (!on) {
      if (id === 'roads') view.setRoads(null);
      else if (id === 'lights') view.setLights(null);
      else if (id === 'ground') view.setGround(null);
      else view.setGrid(null);
    } else if (!layersIn.current.has(id)) {
      layersIn.current.add(id);
      setBusyLayers((previous) => new Set(previous).add(id));
      void readLayer(id, view)
        .catch((failure: unknown) => {
          layersIn.current.delete(id);
          setLayerError(String(failure));
        })
        .finally(() => setBusyLayers((previous) => new Set([...previous].filter((other) => other !== id))));
    }
    if (!on) layersIn.current.delete(id);
  }

  async function readLayer(id: Layer, view: MapHandle) {
    // Only while the map it was read for is on screen, and the layer still wanted.
    const wanted = () => handle.current === view && layersIn.current.has(id);
    if (id === 'roads') {
      const buffer = await mapRoads(root);
      if (wanted()) view.setRoads(buffer);
    } else if (id === 'lights') {
      const buffer = await mapLights(root);
      if (wanted()) view.setLights(buffer);
    } else if (id === 'ground') {
      const picture = await mapGround(root);
      if (wanted()) view.setGround(picture);
      else URL.revokeObjectURL(picture.url);
    } else if (id === 'grid') {
      const grids = await mapGrids(root);
      if (wanted()) view.setGrid(grids[0] ?? null);
    }
  }

  useEffect(() => {
    if (focus) setWorld(focus);
  }, [focus]);

  useEffect(() => {
    handle.current?.highlight(matching);
  }, [matching]);

  useEffect(() => {
    handle.current?.mark(picked);
  }, [picked]);

  const matchingCount = useMemo(() => {
    if (loaded.state !== 'ready' || !matching) return 0;
    let count = 0;
    const { points } = loaded.value;
    for (let index = 0; index < points.count; index++) if (matching.has(at(points.models, index))) count++;
    return count;
  }, [loaded, matching]);

  if (loaded.state === 'loading') {
    return (
      <LoadingPanel
        icon={MapIcon}
        title="Reading the map"
        note="The first time reads every map file of levels.rpf (a few minutes); then it is cached."
        step={progress}
      />
    );
  }
  if (loaded.state === 'failed') {
    return <ErrorPanel title="The map is not available" error={loaded.error} onRetry={retry} />;
  }

  const { info, points } = loaded.value;
  if (world) {
    return (
      <WorldView
        editMode={editMode}
        modRevision={modRevision}
        root={root}
        active={active}
        points={points}
        models={info.models}
        start={world}
        onBack={() => setWorld(null)}
        onFind={onFind}
      />
    );
  }
  if (area) {
    const back = (
      <button
        type="button"
        onClick={() => {
          areaRequest.current++;
          setArea(null);
        }}
        className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
      >
        <ArrowLeft className="size-3.5" />
        Map
      </button>
    );
    if (area.state === 'ready') {
      return (
        <ModelView
          path={area.value.manifest}
          title={`Around ${area.x.toFixed(0)}, ${area.y.toFixed(0)} · ${area.value.entities.toLocaleString('en-US')} entities, ${area.value.models} models`}
          actions={back}
          banner={
            area.value.missing > 0 ? `${area.value.missing} entities left out (no model found or exported).` : null
          }
        />
      );
    }
    return (
      <main className="flex min-w-0 flex-1 flex-col items-center justify-center gap-3 p-10 text-xs">
        {area.state === 'loading' ? (
          <div className="flex w-96 flex-col items-center text-center">
            <Box className="mb-3 size-8 text-primary" />
            <h2 className="font-title text-foreground">Putting the area together in 3D</h2>
            <p className="mt-1 mb-4 text-muted-foreground">
              The first time exports every model within 100 m (a minute or more); then they are reused.
            </p>
            <StepProgress step={progress} idle="Starting…" />
          </div>
        ) : (
          <ErrorPanel title="This area cannot be shown" error={area.error} />
        )}
        {back}
      </main>
    );
  }
  const model = picked === null ? null : (info.models[at(points.models, picked)] ?? null);
  const instances =
    picked === null ? 0 : points.models.reduce((sum, value) => sum + (value === at(points.models, picked) ? 1 : 0), 0);
  const [minX, minY, maxX, maxY] = info.summary.bounds;
  return (
    <div className="flex min-w-0 flex-1">
      <main aria-label="Map" className="flex min-w-0 flex-1 flex-col">
        <div className="flex h-8 shrink-0 items-center gap-3 border-b border-border bg-card px-3 text-xs text-muted-foreground">
          <span className="font-title text-foreground">Map</span>
          <span className="font-mono tabular-nums">
            {info.summary.entities.toLocaleString('en-US')} entities · {info.summary.models.toLocaleString('en-US')}{' '}
            models · {info.summary.files.toLocaleString('en-US')} map files ·{' '}
            {Math.round(maxX - minX).toLocaleString('en-US')} × {Math.round(maxY - minY).toLocaleString('en-US')} m
          </span>
          <button
            type="button"
            title="Fly through the world from the centre of the view (each 128 m block takes about a minute the first time)"
            onClick={() => {
              const centre = handle.current?.center();
              if (centre) setWorld(centre);
            }}
            className="ml-auto inline-flex h-6 items-center gap-1 rounded-sm bg-accent-gradient px-2 font-semibold text-on-accent"
          >
            <Plane className="size-3.5" />
            Fly here
          </button>
          <button
            type="button"
            title="See 100 m around the centre of the view in 3D (a minute or more the first time)"
            onClick={() => {
              const centre = handle.current?.center();
              if (centre) openArea(centre.x, centre.y);
            }}
            className="inline-flex h-6 items-center gap-1 rounded-sm px-2 text-foreground hover:bg-muted"
          >
            <Box className="size-3.5" />
            3D here
          </button>
          <details className="relative">
            <summary className="inline-flex h-6 cursor-default items-center gap-1 rounded-sm px-2 text-foreground hover:bg-muted">
              <Layers className="size-3.5" />
              Layers
            </summary>
            <div className="absolute top-7 right-0 z-20 w-60 rounded-md border border-border bg-popover p-2">
              {layerList.map(({ id, label, hint }) => (
                <label key={id} title={hint} className="flex h-6 items-center gap-2 text-foreground">
                  <input
                    type="checkbox"
                    checked={shown.has(id)}
                    onChange={(event) => {
                      setLayerError(null);
                      const on = event.target.checked;
                      setShown((previous) =>
                        on ? new Set(previous).add(id) : new Set([...previous].filter((other) => other !== id)),
                      );
                    }}
                    className="accent-primary"
                  />
                  {label}
                  {busyLayers.has(id) && <span className="ml-auto text-muted-foreground">reading…</span>}
                </label>
              ))}
              {layerError && <p className="mt-1 text-destructive select-text">{layerError}</p>}
            </div>
          </details>
          {matching && (
            <span className="text-foreground">
              {matchingCount.toLocaleString('en-US')} placed of {matching.size.toLocaleString('en-US')} matching models
            </span>
          )}
        </div>
        <div ref={host} className="relative min-h-0 flex-1" />
        <p className="flex h-6 shrink-0 items-center gap-3 border-t border-border bg-card px-3 text-xs text-muted-foreground">
          <span>Drag to pan · wheel to zoom · click an entity</span>
          <span className="ml-auto">
            North up · coloured by height · type a model name in the filter box to light it up
          </span>
        </p>
      </main>
      {picked !== null && model !== null && (
        <PreviewPane title={model} subtitle="Map entity" onOpen={null}>
          <PreviewSection>
            <Properties
              rows={[
                ['Model', model],
                [
                  'Position',
                  `${at(points.positions, picked * 3).toFixed(1)}, ${at(points.positions, picked * 3 + 1).toFixed(1)}, ${at(points.positions, picked * 3 + 2).toFixed(1)}`,
                ],
                ['Placed', `${instances.toLocaleString('en-US')} times`],
              ]}
            />
            <div className="mt-2 flex flex-wrap gap-1 whitespace-nowrap">
              <button
                type="button"
                onClick={() => onFind(model)}
                className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-xs text-foreground hover:bg-muted"
              >
                <Search className="size-3.5" />
                Find its model
              </button>
              <button
                type="button"
                onClick={() =>
                  handle.current?.focus(at(points.positions, picked * 3), at(points.positions, picked * 3 + 1), 200)
                }
                className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-xs text-foreground hover:bg-muted"
              >
                <Crosshair className="size-3.5" />
                Zoom in
              </button>
              <button
                type="button"
                onClick={() => openArea(at(points.positions, picked * 3), at(points.positions, picked * 3 + 1))}
                className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-xs text-foreground hover:bg-muted"
              >
                <Box className="size-3.5" />
                3D around
              </button>
              <button
                type="button"
                onClick={() =>
                  setWorld({ x: at(points.positions, picked * 3), y: at(points.positions, picked * 3 + 1) })
                }
                className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-xs text-foreground hover:bg-muted"
              >
                <Plane className="size-3.5" />
                Fly here
              </button>
            </div>
          </PreviewSection>
        </PreviewPane>
      )}
    </div>
  );
}
