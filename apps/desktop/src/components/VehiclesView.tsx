import { save } from '@tauri-apps/plugin-dialog';
import { ArrowDown, ArrowUp, Car, FileDown } from 'lucide-react';
import { useMemo, useState } from 'react';

import type { Outcome } from '../lib/actions';
import { saveExport, type Vehicle, vehicleList, vehiclesCsv } from '../lib/catalog';
import { vehicleModelPreview } from '../lib/model';
import { SavedNote } from './copy';
import { ErrorPanel } from './ErrorPanel';
import { LoadingPanel } from './LoadingPanel';
import { listKeys, ModelPreview, PreviewPane, PreviewSection, Properties, useSettled } from './preview';
import { useSection } from './useSection';

type Column = {
  key: keyof Vehicle;
  label: string;
  width: string;
  numeric?: boolean;
  format?: (vehicle: Vehicle) => string;
};

const number = (value: number | null, digits = 0) =>
  value === null ? '' : value.toLocaleString('en-US', { maximumFractionDigits: digits });

const columns: Column[] = [
  { key: 'displayName', label: 'Name', width: 'minmax(10rem,1.4fr)', format: (v) => v.displayName ?? v.model ?? '' },
  { key: 'model', label: 'Model', width: 'minmax(8rem,1fr)', format: (v) => v.model ?? v.modelHash },
  { key: 'make', label: 'Make', width: 'minmax(6rem,0.8fr)' },
  {
    key: 'handlingName',
    label: 'Handling',
    width: 'minmax(7rem,0.8fr)',
    format: (v) => v.handlingName ?? v.handlingId ?? '',
  },
  { key: 'mass', label: 'Mass kg', width: '5.5rem', numeric: true, format: (v) => number(v.mass) },
  { key: 'maxSpeed', label: 'Top km/h', width: '5.5rem', numeric: true, format: (v) => number(v.maxSpeed) },
  { key: 'gears', label: 'Gears', width: '3.5rem', numeric: true, format: (v) => number(v.gears) },
  { key: 'configurations', label: 'Configs', width: '4.5rem', numeric: true, format: (v) => number(v.configurations) },
  { key: 'colour', label: 'Colour', width: '6rem' },
];

const grid = { gridTemplateColumns: columns.map((column) => column.width).join(' ') };

function compare(a: Vehicle, b: Vehicle, key: keyof Vehicle, descending: boolean): number {
  const x = key === 'displayName' ? (a.displayName ?? a.model) : a[key];
  const y = key === 'displayName' ? (b.displayName ?? b.model) : b[key];
  // Missing values last, whichever the direction.
  if (x === null) return y === null ? 0 : 1;
  if (y === null) return -1;
  const order = typeof x === 'number' && typeof y === 'number' ? x - y : String(x).localeCompare(String(y));
  return descending ? -order : order;
}

/** The vehicle catalog as a sortable table; the filter box narrows it, double-click opens the vehicle in 3D. */
export function VehiclesView({
  root,
  filter,
  onOpen,
}: {
  root: string;
  filter: string;
  onOpen: (vehicle: Vehicle) => void;
}) {
  const { loaded, progress, retry } = useSection(root, () => vehicleList(root));
  const [sort, setSort] = useState<{ key: keyof Vehicle; descending: boolean }>({
    key: 'displayName',
    descending: false,
  });
  const [saved, setSaved] = useState<Outcome | null>(null);
  /** The row the preview pane shows. */
  const [selected, setSelected] = useState<Vehicle | null>(null);
  /** The row the selected one is compared with. */
  const [compared, setCompared] = useState<Vehicle | null>(null);

  const rows = useMemo(() => {
    if (loaded.state !== 'ready') return [];
    const needle = filter.trim().toLowerCase();
    const matching = needle
      ? loaded.value.vehicles.filter((v) =>
          [v.displayName, v.model, v.make, v.modelHash, v.handlingName].some((text) =>
            text?.toLowerCase().includes(needle),
          ),
        )
      : loaded.value.vehicles;
    return [...matching].sort((a, b) => compare(a, b, sort.key, sort.descending));
  }, [loaded, filter, sort]);

  async function exportAs(format: 'csv' | 'json') {
    const path = await save({
      title: 'Export vehicles',
      defaultPath: `vehicles.${format}`,
      filters: [{ name: format.toUpperCase(), extensions: [format] }],
    });
    if (!path) return;
    const contents = format === 'csv' ? vehiclesCsv(rows) : `${JSON.stringify(rows, null, 2)}\n`;
    try {
      await saveExport(path, contents);
      setSaved({ path });
    } catch (error) {
      setSaved({ error: String(error) });
    }
  }

  if (loaded.state === 'loading') {
    return (
      <LoadingPanel
        icon={Car}
        title="Reading the vehicle tables"
        note="The first time scans packs.rpf and data.rpf; then decoding takes a few seconds."
        step={progress}
      />
    );
  }

  if (loaded.state === 'failed') {
    return <ErrorPanel title="Vehicles are not available" error={loaded.error} onRetry={retry} />;
  }

  const all = loaded.value.vehicles;
  return (
    <div className="flex min-w-0 flex-1">
      <main aria-label="Vehicles" className="flex min-w-0 flex-1 flex-col">
        <div className="flex h-8 shrink-0 items-center gap-3 border-b border-border bg-card px-3 text-xs text-muted-foreground">
          <span className="font-title text-foreground">Vehicles</span>
          <span className="font-mono tabular-nums">
            {rows.length === all.length ? `${all.length} models` : `${rows.length} of ${all.length} models`}
          </span>
          <span>{all.filter((v) => v.displayName).length} with a display name</span>
          <SavedNote outcome={saved} />
          <span className="ml-auto flex items-center gap-1">
            {(['csv', 'json'] as const).map((format) => (
              <button
                key={format}
                type="button"
                onClick={() => void exportAs(format)}
                className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
              >
                <FileDown className="size-3.5" />
                {format.toUpperCase()}
              </button>
            ))}
          </span>
        </div>
        <div className="grid h-7 shrink-0 items-center gap-3 border-b border-border bg-card px-3 text-xs" style={grid}>
          {columns.map((column) => (
            <button
              key={column.key}
              type="button"
              onClick={() =>
                setSort((previous) => ({
                  key: column.key,
                  descending: previous.key === column.key ? !previous.descending : column.numeric === true,
                }))
              }
              className={`flex items-center gap-1 truncate text-muted-foreground hover:text-foreground ${column.numeric ? 'justify-end' : ''}`}
            >
              {column.label}
              {sort.key === column.key &&
                (sort.descending ? <ArrowDown className="size-3" /> : <ArrowUp className="size-3" />)}
            </button>
          ))}
        </div>
        <div
          tabIndex={0}
          aria-label="Vehicles list"
          onKeyDown={listKeys(rows, (row) => row.modelHash, selected, setSelected, onOpen)}
          className="flex-1 overflow-auto outline-none"
        >
          {rows.length === 0 && <p className="px-3 py-6 text-center text-muted-foreground">No vehicle matches.</p>}
          {rows.map((vehicle) => (
            <div
              key={vehicle.modelHash}
              role="row"
              title={vehicle.model ? `Double-click to see ${vehicle.model} in 3D` : vehicle.modelHash}
              data-row={vehicle.modelHash}
              onClick={(event) => {
                if ((event.ctrlKey || event.metaKey) && selected && selected.modelHash !== vehicle.modelHash) {
                  setCompared(vehicle);
                  return;
                }
                setSelected(vehicle);
                setCompared(null);
              }}
              onDoubleClick={() => onOpen(vehicle)}
              className={`grid h-6 cursor-default items-center gap-3 px-3 ${
                selected?.modelHash === vehicle.modelHash || compared?.modelHash === vehicle.modelHash
                  ? 'row-selected'
                  : 'hover:bg-secondary'
              }`}
              style={grid}
            >
              {columns.map((column) => {
                const text = column.format ? column.format(vehicle) : String(vehicle[column.key] ?? '');
                if (column.key === 'colour') {
                  return (
                    <span
                      key={column.key}
                      className="flex items-center gap-1.5 font-mono text-xs text-muted-foreground"
                    >
                      {vehicle.colour && (
                        <span
                          className="size-3 shrink-0 rounded-sm border border-border"
                          style={{ backgroundColor: vehicle.colour }}
                        />
                      )}
                      {vehicle.colour ?? ''}
                    </span>
                  );
                }
                return (
                  <span
                    key={column.key}
                    className={`truncate ${column.numeric ? 'text-right font-mono text-xs text-muted-foreground tabular-nums' : ''} ${
                      column.key === 'model' ? 'font-mono text-xs text-muted-foreground' : ''
                    }`}
                  >
                    {text}
                  </span>
                );
              })}
            </div>
          ))}
        </div>
      </main>
      {selected && compared && <ComparePane vehicles={[selected, compared]} onClose={() => setCompared(null)} />}
      {selected && !compared && <VehiclePane root={root} vehicle={selected} onOpen={() => onOpen(selected)} />}
    </div>
  );
}

/** What two vehicles are compared on; `better` says which way wins. */
const comparedOn: {
  label: string;
  key: 'mass' | 'maxSpeed' | 'gears' | 'driveForce' | 'steeringLock';
  unit: string;
}[] = [
  { label: 'Top speed', key: 'maxSpeed', unit: 'km/h' },
  { label: 'Drive force', key: 'driveForce', unit: '' },
  { label: 'Mass', key: 'mass', unit: 'kg' },
  { label: 'Gears', key: 'gears', unit: '' },
  { label: 'Steering lock', key: 'steeringLock', unit: 'rad' },
];

/** Two vehicles side by side: each value as a bar against the greater of the two. */
function ComparePane({ vehicles, onClose }: { vehicles: [Vehicle, Vehicle]; onClose: () => void }) {
  const [first, second] = vehicles;
  const nameOf = (vehicle: Vehicle) => vehicle.displayName ?? vehicle.model ?? vehicle.modelHash;
  const colours = ['bg-primary', 'bg-highlight'];
  return (
    <PreviewPane title={`${nameOf(first)} / ${nameOf(second)}`} subtitle="Compared" onOpen={null}>
      <PreviewSection>
        {comparedOn.map(({ label, key, unit }) => {
          const values = [first[key], second[key]];
          const most = Math.max(...values.map((value) => value ?? 0), 1e-9);
          return (
            <div key={key} className="mb-3">
              <p className="text-muted-foreground">{label}</p>
              {values.map((value, side) => (
                <div key={side === 0 ? first.modelHash : second.modelHash} className="flex h-5 items-center gap-2">
                  <span className="h-2 flex-1 overflow-hidden rounded-full bg-muted">
                    <span
                      className={`block h-full ${colours[side]}`}
                      style={{ width: `${((value ?? 0) / most) * 100}%` }}
                    />
                  </span>
                  <span className="w-24 text-right font-mono tabular-nums">
                    {value === null ? '—' : `${number(value, value < 10 ? 3 : 0)} ${unit}`}
                  </span>
                </div>
              ))}
            </div>
          );
        })}
        <p className="flex items-center gap-2">
          <span className="size-2 rounded-full bg-primary" />
          {nameOf(first)}
        </p>
        <p className="flex items-center gap-2">
          <span className="size-2 rounded-full bg-highlight" />
          {nameOf(second)}
        </p>
        <button
          type="button"
          onClick={onClose}
          className="mt-3 inline-flex h-6 items-center rounded-sm border border-border px-2 hover:bg-muted"
        >
          Stop comparing
        </button>
      </PreviewSection>
    </PreviewPane>
  );
}

/** The selected vehicle: its data and the car turning in 3D. */
function VehiclePane({ root, vehicle, onOpen }: { root: string; vehicle: Vehicle; onOpen: () => void }) {
  const model = vehicle.model ?? vehicle.modelHash;
  const glb = useSettled(`${root}:${vehicle.modelHash}`, () => vehicleModelPreview(root, model), 400);
  return (
    <PreviewPane
      title={vehicle.displayName ?? vehicle.model ?? vehicle.modelHash}
      subtitle={[vehicle.make, vehicle.model].filter(Boolean).join(' · ')}
      onOpen={model ? onOpen : null}
    >
      {model && (
        <PreviewSection>
          <ModelPreview
            loaded={glb}
            waiting="Opening its high-detail model from levels.rpf… (the first scan can take several minutes)"
          />
        </PreviewSection>
      )}
      <PreviewSection>
        <Properties
          rows={[
            ['Model', vehicle.model, true],
            ['Hash', vehicle.modelHash, true],
            ['Make', vehicle.make],
            ['Handling', vehicle.handlingName ?? vehicle.handlingId, true],
            ['Mass', vehicle.mass === null ? null : `${number(vehicle.mass)} kg`],
            ['Top speed', vehicle.maxSpeed === null ? null : `${number(vehicle.maxSpeed)} km/h`],
            ['Gears', vehicle.gears],
            ['Drive force', vehicle.driveForce === null ? null : number(vehicle.driveForce, 3)],
            ['Steering lock', vehicle.steeringLock === null ? null : `${number(vehicle.steeringLock, 3)} rad`],
            ['Configurations', vehicle.configurations],
            ['Palettes', vehicle.palettes],
            ['Colour', vehicle.colour, true],
            ['Rim', vehicle.rim, true],
            ['Tyre', vehicle.tyre, true],
          ]}
        />
        <p className="mt-2 text-muted-foreground">Ctrl+click another vehicle to compare them.</p>
      </PreviewSection>
    </PreviewPane>
  );
}
