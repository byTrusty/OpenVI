import { open } from '@tauri-apps/plugin-dialog';
import { X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import type { Outcome } from '../lib/actions';
import { type CatalogProgress, onCatalogProgress } from '../lib/catalog';
import { type BatchFormat, type BatchReport, exportBatch, stopBatch } from '../lib/export';
import { typeLabel } from '../lib/format';
import type { Entry } from '../lib/fs';
import { SavedNote } from './copy';
import { StepProgress } from './LoadingPanel';

const formats: { id: BatchFormat; label: string; hint: string }[] = [
  { id: 'raw', label: 'As stored', hint: 'inflated, otherwise untouched' },
  { id: 'png', label: 'Textures, PNG', hint: 'every texture of each resource' },
  { id: 'dds', label: 'Textures, DDS', hint: 'with their mips, for a texture tool' },
  { id: 'glb', label: 'Models, GLB', hint: 'with their textures; collisions and navigation meshes too' },
  { id: 'text', label: 'Text and metadata', hint: 'XML, text, JSON' },
];

/** Exports every resource listed (or one type of them) into a folder, in one form. */
export function ExportDialog({ root, entries, onClose }: { root: string; entries: Entry[]; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const resources = entries.filter((entry) => entry.kind === 'resource' && !entry.modelMember);
  const grouped = entries.filter((entry) => entry.modelMember).length;
  const types = [...new Set(resources.map(typeLabel))].sort();
  const [type, setType] = useState('all');
  const [format, setFormat] = useState<BatchFormat>('raw');
  const [progress, setProgress] = useState<CatalogProgress | null>(null);
  const [running, setRunning] = useState(false);
  const [report, setReport] = useState<BatchReport | null>(null);
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const chosen = type === 'all' ? resources : resources.filter((entry) => typeLabel(entry) === type);

  useEffect(() => {
    dialog.current?.showModal();
    const stop = onCatalogProgress(setProgress);
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  async function start() {
    const folder = await open({ title: 'Export to folder', directory: true });
    if (typeof folder !== 'string') return;
    setRunning(true);
    setReport(null);
    setOutcome(null);
    setProgress(null);
    try {
      setReport(await exportBatch(root, chosen, format, folder));
      setOutcome({ path: folder });
    } catch (error) {
      setOutcome({ error: String(error) });
    } finally {
      setRunning(false);
    }
  }

  return (
    <dialog
      ref={dialog}
      aria-label="Export"
      onCancel={(event) => {
        if (running) event.preventDefault();
      }}
      onClose={onClose}
      className="m-auto w-[30rem] max-w-[92vw] rounded-lg border border-border bg-popover p-0 text-xs text-foreground backdrop:bg-background/70"
    >
      <header className="flex items-center border-b border-border px-4 py-2">
        <h2 className="font-title text-sm">Export</h2>
        <button
          type="button"
          aria-label="Close"
          disabled={running}
          onClick={() => dialog.current?.close()}
          className="ml-auto grid size-6 place-items-center rounded-sm hover:bg-muted disabled:opacity-35"
        >
          <X className="size-4" />
        </button>
      </header>
      <div className="flex flex-col gap-3 p-4">
        <label className="flex items-center gap-3">
          <span className="w-16 text-muted-foreground">What</span>
          <select
            value={type}
            disabled={running}
            onChange={(event) => setType(event.target.value)}
            className="h-7 min-w-0 flex-1 rounded-sm border border-border bg-background px-1.5"
          >
            <option value="all">Everything listed ({resources.length.toLocaleString('en-US')})</option>
            {types.map((name) => (
              <option key={name} value={name}>
                {name} ({resources.filter((entry) => typeLabel(entry) === name).length.toLocaleString('en-US')})
              </option>
            ))}
          </select>
        </label>
        <fieldset disabled={running} className="flex gap-3">
          <legend className="float-left w-16 text-muted-foreground">As</legend>
          <div className="flex flex-col gap-1">
            {formats.map((item) => (
              <label key={item.id} className="flex items-center gap-2">
                <input
                  type="radio"
                  name="format"
                  checked={format === item.id}
                  onChange={() => setFormat(item.id)}
                  className="accent-primary"
                />
                {item.label}
                <span className="text-muted-foreground">{item.hint}</span>
              </label>
            ))}
          </div>
        </fieldset>
        {grouped > 0 && (
          <p className="text-muted-foreground">
            {grouped} grouped models are excluded from raw resource batch export. Open each model for its GLB and
            material texture exports.
          </p>
        )}
        {format === 'glb' && chosen.length > 50 && (
          <p className="text-warning">
            {chosen.length.toLocaleString('en-US')} models at about a second each, more with many textures: this can
            take a while. It can be stopped.
          </p>
        )}
        {running && <StepProgress step={progress} idle="Starting…" />}
        {report && (
          <div>
            <p>
              {report.written.toLocaleString('en-US')} written
              {report.skipped > 0 && `, ${report.skipped.toLocaleString('en-US')} with nothing in this form`}
              {report.failed.length > 0 && `, ${report.failed.length.toLocaleString('en-US')} failed`}
              {report.stopped && ', stopped'}
            </p>
            {report.failed.length > 0 && (
              <pre className="mt-2 max-h-32 overflow-auto rounded-sm border border-border bg-background p-2 font-mono text-xs whitespace-pre-wrap text-muted-foreground select-text">
                {report.failed.slice(0, 200).join('\n')}
              </pre>
            )}
          </div>
        )}
        <SavedNote outcome={outcome} className="text-muted-foreground" />
        <div className="flex justify-end gap-2">
          {running ? (
            <button
              type="button"
              onClick={() => void stopBatch()}
              className="h-7 rounded-sm border border-border px-3 hover:bg-muted"
            >
              Stop
            </button>
          ) : (
            <button
              type="button"
              disabled={chosen.length === 0}
              onClick={() => void start()}
              className="h-7 rounded-sm bg-accent-gradient px-3 font-semibold text-on-accent hover:brightness-110 disabled:opacity-35"
            >
              Export {chosen.length.toLocaleString('en-US')}…
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}
