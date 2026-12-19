import { Check, Copy, FolderSearch } from 'lucide-react';
import { useEffect, useState } from 'react';

import { copyText, type Outcome, reveal } from '../lib/actions';

/** A small button that copies `text`, and says so for a moment. */
export function CopyButton({ text, label, className = '' }: { text: string; label: string; className?: string }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 1200);
    return () => clearTimeout(timer);
  }, [copied]);

  return (
    <button
      type="button"
      title={copied ? 'Copied' : label}
      aria-label={label}
      onClick={() => void copyText(text).then(() => setCopied(true))}
      className={`grid size-5 shrink-0 place-items-center rounded-sm text-muted-foreground hover:bg-muted hover:text-foreground ${className}`}
    >
      {copied ? <Check className="size-3 text-highlight" /> : <Copy className="size-3" />}
    </button>
  );
}

/** Where an export went, with its path to copy and the folder to show, or why it failed. */
export function SavedNote({ outcome, className = '' }: { outcome: Outcome | null; className?: string }) {
  if (!outcome) return null;
  if (outcome.error !== undefined) {
    return (
      <span role="alert" className={`min-w-0 truncate text-destructive select-text ${className}`} title={outcome.error}>
        {outcome.error}
      </span>
    );
  }
  const { path } = outcome;
  return (
    <output className={`flex min-w-0 items-center gap-0.5 ${className}`}>
      <span className="min-w-0 truncate select-text" title={path}>
        Saved to {path}
      </span>
      {outcome.warning && (
        <span role="status" className="min-w-0 truncate text-warning" title={outcome.warning}>
          {outcome.warning}
        </span>
      )}
      <CopyButton text={path} label="Copy the path" />
      <button
        type="button"
        title="Show in the file manager"
        aria-label="Show in the file manager"
        onClick={() => void reveal(path)}
        className="grid size-5 shrink-0 place-items-center rounded-sm text-muted-foreground hover:bg-muted hover:text-foreground"
      >
        <FolderSearch className="size-3" />
      </button>
    </output>
  );
}
