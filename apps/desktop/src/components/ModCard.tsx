import { modDescription } from '../lib/modDescription';
import type { ModEntry } from '../lib/mods';

/** One full-card preview button; management buttons are separate siblings. */
export function ModCard({
  entry,
  assets,
  title,
  selected = false,
  compact = false,
  busy,
  canChange,
  onOpen,
  onChange,
}: {
  entry: ModEntry;
  assets?: readonly string[];
  title?: string;
  selected?: boolean;
  compact?: boolean;
  busy: boolean;
  canChange: boolean;
  onOpen: () => void;
  onChange: (remove: boolean, enabled?: boolean) => void;
}) {
  const description = modDescription(entry, assets);
  const control =
    'pointer-events-auto relative z-10 rounded-sm border border-border bg-popover px-2 py-1.5 text-xs hover:bg-muted disabled:opacity-40';
  return (
    <div
      className={`relative flex gap-2 rounded-sm border p-2 ${compact ? 'flex-col items-stretch' : 'flex-wrap items-center'} ${selected ? 'border-primary bg-primary/10' : 'border-border hover:bg-muted/40'}`}
    >
      <button
        type="button"
        aria-label={`View mod ${entry.name}`}
        title={`${description}\n${entry.name}\n${entry.detail}`}
        disabled={busy}
        onClick={onOpen}
        className="absolute inset-0 rounded-sm focus-visible:outline-2 focus-visible:outline-primary disabled:cursor-wait"
      />
      <div className="pointer-events-none relative min-w-0 flex-1">
        <p className="truncate text-xs">
          {entry.name.toLowerCase().endsWith('.zmt') ? entry.name : (title ?? entry.name)} · {entry.kind} ·{' '}
          {entry.enabled ? 'Enabled' : 'Disabled'}
        </p>
        <p title={description} className={`text-xs break-words text-muted-foreground ${compact ? 'line-clamp-2' : ''}`}>
          {description}
        </p>
      </div>
      <div className="pointer-events-none ml-auto flex shrink-0 gap-2">
        <button
          type="button"
          className={control}
          disabled={busy || !canChange}
          aria-label={`${entry.enabled ? 'Disable' : 'Enable'} ${entry.name}`}
          onClick={() => onChange(false, !entry.enabled)}
        >
          {entry.enabled ? 'Disable' : 'Enable'}
        </button>
        <button
          type="button"
          className={control}
          disabled={busy || !canChange}
          aria-label={`Remove ${entry.name}`}
          onClick={() => onChange(true)}
        >
          Remove
        </button>
      </div>
    </div>
  );
}
