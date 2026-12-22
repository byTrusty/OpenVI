import { invoke } from '@tauri-apps/api/core';
import { useEffect, useMemo, useState } from 'react';

import type { Entry } from '../lib/fs';
import { metadataDisplay } from '../lib/metadataDisplay';
import { metadataPreview } from '../lib/resource';
import { CodeView } from './CodeView';
import { ErrorPanel } from './ErrorPanel';
import { HexView } from './HexView';

type RecordPreview = { text: string; namedFields: number; unresolvedFields: number; suggestedFields: number };

type RecordRow = { index: number; title: string; identifier: string };
type Page = {
  kinds: { kind: string; label: string; count: number }[];
  kind: string;
  records: RecordRow[];
  total: number;
  more: boolean;
};

/** Native identifiers stay intact; this is a readable, searchable view of the decoded records. */
export function MetadataView({ root, entry }: { root: string; entry: Entry }) {
  const [kind, setKind] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [start, setStart] = useState(0);
  const [page, setPage] = useState<Page | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [readable, setReadable] = useState(true);
  const [suggestions, setSuggestions] = useState(true);
  const [namedOnly, setNamedOnly] = useState(true);
  const [coverage, setCoverage] = useState<RecordPreview | null>(null);
  const [mode, setMode] = useState<'records' | 'source' | 'hex'>('records');
  const [text, setText] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(true);
  useEffect(() => {
    let current = true;
    setBusy(true);
    setError(null);
    setPage(null);
    invoke<Page>('metadata_records', { root, path: entry.path, kind, query, start }).then(
      (next) => {
        if (!current) return;
        setPage(next);
        setSelected(next.records[0]?.index ?? null);
        setBusy(false);
      },
      (failure: unknown) => {
        if (current) {
          setError(String(failure));
          setBusy(false);
        }
      },
    );
    return () => {
      current = false;
    };
  }, [root, entry.path, kind, query, start]);
  useEffect(() => {
    let current = true;
    setText('');
    setError(null);
    setCoverage(null);
    let request: Promise<string | RecordPreview> | null = null;
    if (mode === 'source') request = metadataPreview(root, entry.path).then((v) => v.text);
    else if (mode === 'records' && page && selected !== null)
      request = invoke<RecordPreview>('metadata_record', {
        root,
        path: entry.path,
        kind: page.kind,
        index: selected,
        readable,
        suggestions,
      });
    request?.then(
      (value) => {
        if (current) {
          if (typeof value === 'string') setText(value);
          else {
            setText(value.text);
            setCoverage(value);
          }
        }
      },
      (failure: unknown) => {
        if (current) setError(String(failure));
      },
    );
    return () => {
      current = false;
    };
  }, [root, entry.path, page, selected, readable, suggestions, mode]);
  const displayed = useMemo(
    () => metadataDisplay(text, readable && namedOnly && mode === 'records'),
    [text, readable, namedOnly, mode],
  );
  return (
    <main className="flex min-w-0 flex-1 flex-col" aria-label={entry.name}>
      <div className="flex min-h-9 shrink-0 items-center gap-2 border-b border-border bg-card px-3 text-xs">
        <span className="truncate" title={entry.originalName ?? entry.path}>
          {entry.name}
        </span>
        <span className="ml-auto flex items-center gap-2">
          <select
            aria-label="Metadata view"
            value={mode}
            onChange={(event) => {
              const next = event.target.value;
              if (next === 'records' || next === 'source' || next === 'hex') setMode(next);
            }}
            className="rounded border border-input bg-background px-2 py-1"
          >
            <option value="records">Browse records</option>
            <option value="source">Source JSON / schema</option>
            <option value="hex">Hex bytes</option>
          </select>
          {mode === 'records' && (
            <label className="flex items-center gap-1">
              <input type="checkbox" checked={readable} onChange={(event) => setReadable(event.target.checked)} />
              Readable names
            </label>
          )}
        </span>
      </div>
      {mode === 'records' && readable && (
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-border bg-card px-3 py-1.5 text-xs">
          <label className="flex items-center gap-1">
            <input type="checkbox" checked={namedOnly} onChange={(event) => setNamedOnly(event.target.checked)} />
            Named fields only
          </label>
          <label
            className="flex items-center gap-1"
            title="Names marked ~ are community suggestions, not confirmed original names."
          >
            <input type="checkbox" checked={suggestions} onChange={(event) => setSuggestions(event.target.checked)} />
            Suggested names (~)
          </label>
          {coverage && (
            <span className="text-muted-foreground">
              {coverage.namedFields} named fields · {coverage.unresolvedFields} still unknown
              {namedOnly ? ' (filtered)' : ''} · {coverage.suggestedFields} suggestions
            </span>
          )}
        </div>
      )}
      {mode === 'hex' && <HexView root={root} path={entry.path} />}
      {mode === 'source' &&
        (error ? (
          <ErrorPanel title="Metadata could not be read" error={error} />
        ) : (
          <CodeView value={text} language="json" wrap={false} />
        ))}
      {mode === 'records' && (
        <div className="flex min-h-0 flex-1">
          <aside className="flex w-72 shrink-0 flex-col border-r border-border bg-card">
            <div className="space-y-2 border-b border-border p-2">
              <select
                aria-label="Record type"
                className="w-full rounded border border-input bg-background p-1 text-xs"
                value={page?.kind ?? kind ?? ''}
                onChange={(event) => {
                  setKind(event.target.value);
                  setStart(0);
                }}
              >
                {!page && <option value="">Loading record types…</option>}
                {page?.kinds.map((item) => (
                  <option key={item.kind} value={item.kind}>
                    {item.label} ({item.count.toLocaleString()})
                  </option>
                ))}
              </select>
              <input
                aria-label="Find a metadata record"
                placeholder="Find a car, part or identifier…"
                className="w-full rounded border border-input bg-background p-1 text-xs"
                value={query}
                onChange={(event) => {
                  setQuery(event.target.value);
                  setStart(0);
                }}
              />
            </div>
            <div className="min-h-0 flex-1 overflow-auto p-1">
              {busy && <p className="p-2 text-xs text-muted-foreground">Reading native records and resolving names…</p>}
              {page?.records.map((row) => (
                <button
                  type="button"
                  key={row.index}
                  title={row.identifier}
                  onClick={() => setSelected(row.index)}
                  className={`block w-full truncate rounded px-2 py-1 text-left text-xs ${selected === row.index ? 'row-selected' : 'hover:bg-muted'}`}
                >
                  {row.title}
                </button>
              ))}
              {page && !page.records.length && (
                <p className="p-2 text-xs text-muted-foreground">No matching records.</p>
              )}
            </div>
            <div className="flex items-center justify-between border-t border-border p-2 text-xs">
              <button disabled={start === 0} onClick={() => setStart(Math.max(0, start - 200))}>
                Previous
              </button>
              <span>{page ? `${page.total.toLocaleString()} records` : 'Loading…'}</span>
              <button disabled={!page?.more} onClick={() => setStart(start + 200)}>
                Next
              </button>
            </div>
          </aside>
          <div className="flex min-w-0 flex-1 flex-col">
            <p className="border-b border-border px-3 py-1 text-xs text-muted-foreground">
              Community field and component names are included. ~ marks suggestions. Turn off Named fields only to
              inspect every unknown field.
            </p>
            {error ? (
              <ErrorPanel title="Metadata could not be read" error={error} />
            ) : (
              <CodeView value={displayed} language="json" wrap={false} />
            )}
          </div>
        </div>
      )}
    </main>
  );
}
