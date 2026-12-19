import { revealItemInDir } from '@tauri-apps/plugin-opener';

/** Puts `text` on the clipboard. */
export function copyText(text: string): Promise<void> {
  return navigator.clipboard.writeText(text);
}

/** Shows a file or folder on disk in the system's file manager. */
export function reveal(path: string): Promise<void> {
  return revealItemInDir(path);
}

/** What an export left behind: where it went, or why it failed. */
export type ExportDestination = { path: string; warning?: string };
export type Outcome =
  | (ExportDestination & { error?: undefined })
  | { path?: undefined; warning?: undefined; error: string };

/** Runs an export that answers with its destination (null: the user gave up) and hands over the {@link Outcome}. */
export function runExport(
  save: () => Promise<string | ExportDestination | null>,
  done: (outcome: Outcome) => void,
): void {
  save().then(
    (path) => {
      if (path) done(typeof path === 'string' ? { path } : path);
    },
    (error: unknown) => done({ error: String(error) }),
  );
}
