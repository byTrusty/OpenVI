import { convertFileSrc } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';

import { type ModEntry, type ModPreview as Preview, modPreview } from '../lib/mods';
import { CodeView } from './CodeView';
import { ModelView } from './ModelView';

export function ModPreview({
  game,
  runner,
  entry,
  revision,
}: {
  game: string;
  runner: string;
  entry: ModEntry;
  revision: number;
}) {
  const [selection, setSelection] = useState<string | null>(null);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [texture, setTexture] = useState(false);
  useEffect(() => {
    let current = true;
    setLoading(true);
    setError(null);
    modPreview(game, runner, entry.id, selection).then(
      (value) => {
        if (current) {
          setPreview(value);
          setLoading(false);
        }
      },
      (error: unknown) => {
        if (current) {
          setError(String(error));
          setLoading(false);
        }
      },
    );
    return () => {
      current = false;
    };
  }, [game, runner, entry.id, selection, revision]);
  const control = 'rounded-sm border border-border bg-background px-2 py-1 text-xs hover:bg-muted disabled:opacity-40';
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" aria-label="Imported mod preview" aria-busy={loading}>
      <div className="flex flex-wrap items-center gap-2 border-b border-border bg-card px-3 py-2 text-xs">
        <span className="min-w-0 flex-1 truncate" title={entry.name}>
          {entry.name}
        </span>
        {!entry.enabled && <span className="text-warning">Disabled · preview only</span>}
        {preview && preview.choices.length > 0 && (
          <select
            aria-label={
              entry.name.toLowerCase().endsWith('.zmt') ? 'Metadata section' : 'Preview model, LOD and configuration'
            }
            disabled={loading}
            value={preview.selected ?? ''}
            className={`${control} max-w-96`}
            onChange={(event) => {
              setSelection(event.target.value);
              setTexture(false);
            }}
          >
            {preview.choices.map((choice) => (
              <option key={choice.key} value={choice.key}>
                {choice.name}
              </option>
            ))}
          </select>
        )}
        {!!preview?.fittedModels.length && (
          <details className="w-full text-muted-foreground">
            <summary className="cursor-pointer">Fitted source models ({preview.fittedModels.length})</summary>
            <ul className="max-h-32 overflow-auto py-1 font-mono">
              {preview.fittedModels.map((model) => (
                <li key={model}>{model}</li>
              ))}
            </ul>
          </details>
        )}
        {preview?.image && preview.path && (
          <button type="button" className={control} aria-pressed={texture} onClick={() => setTexture(!texture)}>
            {texture ? 'Show model' : 'Show texture'}
          </button>
        )}
      </div>
      {loading && (
        <p role="status" className="px-3 py-2 text-xs text-muted-foreground">
          {entry.kind === 'texture'
            ? 'Opening the imported texture and finding a model that uses it…'
            : 'Opening the imported asset…'}
        </p>
      )}
      {error && (
        <p role="alert" className="px-3 py-2 text-xs whitespace-pre-wrap text-destructive">
          {error}
        </p>
      )}
      {!error && preview && (
        <>
          {preview.warnings.map((warning) => (
            <p key={warning} className="px-3 py-1 text-xs text-warning">
              {warning}
            </p>
          ))}
          {preview.path && !texture && (
            <ModelView
              path={preview.path}
              title={entry.name}
              ownExport
              keepView
              allowModelImport={false}
              busy={loading ? 'Updating the imported preview…' : null}
              sourceNote={
                preview.selected?.startsWith('vehicle:')
                  ? 'Configuration fitted to this imported model and LOD. Matching MID parts are used when available; Fitted source models shows the actual parts and any fallbacks. Preview only.'
                  : 'Imported mod preview with enabled texture replacements. In-game rendering may differ.'
              }
            />
          )}
          {(!preview.path || texture) && preview.image && (
            <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto p-4">
              <img
                src={convertFileSrc(preview.image)}
                alt={`Imported texture ${entry.name}`}
                className="max-h-full max-w-full object-contain"
              />
            </div>
          )}
          {!preview.path && !preview.image && preview.text !== null && (
            <CodeView value={preview.text} language={entry.kind === 'script' ? 'lua' : 'json'} wrap={false} />
          )}
        </>
      )}
    </div>
  );
}
