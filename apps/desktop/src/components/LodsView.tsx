import { Layers } from 'lucide-react';
import { useEffect, useState } from 'react';

import { type FoundModel, type LodList, lodModels } from '../lib/model';

/** The recovered model/member names, rather than only resource names in the general index. */
export function LodsView({
  root,
  filter,
  onOpen,
}: {
  root: string;
  filter: string;
  onOpen: (model: FoundModel) => void;
}) {
  const [loaded, setLoaded] = useState<LodList | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(true);
  useEffect(() => {
    let current = true;
    setBusy(true);
    setError(null);
    const timer = setTimeout(() => {
      lodModels(root, filter)
        .then(
          (data) => {
            if (current) setLoaded(data);
          },
          (error: unknown) => {
            if (current) setError(String(error));
          },
        )
        .finally(() => {
          if (current) setBusy(false);
        });
    }, 150);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [root, filter]);
  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col" aria-label="LOD models">
      <header className="space-y-1 border-b border-border px-4 py-3 text-xs">
        <h1 className="flex items-center gap-2 font-title text-base">
          <Layers className="size-4" /> LODs
        </h1>
        <p className="text-muted-foreground">
          LOD and SLOD models recovered from scanned archives, including named members inside grouped resources. Search
          by model name in the toolbar.
        </p>
        <p className="text-muted-foreground">
          Open a model to inspect its own materials and export its textures. Model names identify this list; LOD family
          relationships are not inferred.
        </p>
        {loaded && (
          <p>
            {loaded.models.length.toLocaleString()} of {loaded.total.toLocaleString()} matching models
            {loaded.total > loaded.models.length ? ' · narrow the search to see the others' : ''}
          </p>
        )}
      </header>
      {busy && (
        <p role="status" className="px-4 py-2 text-xs text-muted-foreground">
          Reading LOD model names…
        </p>
      )}
      {error && (
        <p role="alert" className="px-4 py-2 text-xs text-destructive">
          {error}
        </p>
      )}
      {loaded && loaded.unavailable.length > 0 && (
        <p className="px-4 py-2 text-xs text-warning">
          Some scan metadata is unavailable: {loaded.unavailable.join(', ')}. Reopen those archives to refresh it.
        </p>
      )}
      <div className="min-h-0 flex-1 overflow-auto text-xs" aria-busy={busy}>
        {!busy && !error && loaded?.models.length === 0 && (
          <p className="px-4 py-3 text-muted-foreground">No recovered LOD name matches this search.</p>
        )}
        {loaded?.models.map((model) => (
          <button
            type="button"
            key={model.entry.path + '#' + (model.member ?? '')}
            onClick={() => onOpen(model)}
            className="flex w-full items-center gap-3 border-b border-border px-4 py-2 text-left hover:bg-muted"
            title="Open model and materials"
          >
            <span className="min-w-0 flex-1">
              <span className="block truncate font-mono">{model.entry.name}</span>
              <span className="block truncate text-muted-foreground">{model.container ?? model.entry.location}</span>
            </span>
            <span className="shrink-0 text-muted-foreground">{model.member ? 'Grouped member' : 'Standalone'}</span>
            <span className="shrink-0 text-primary">Open model</span>
          </button>
        ))}
      </div>
    </main>
  );
}
