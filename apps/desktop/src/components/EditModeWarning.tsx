import { Shield } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

export function EditModeWarning({ onContinue, onCancel }: { onContinue: () => Promise<void>; onCancel: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function enable() {
    setBusy(true);
    setError(null);
    try {
      await onContinue();
    } catch (error) {
      setError(String(error));
      setBusy(false);
    }
  }
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  return (
    <dialog
      ref={dialog}
      onCancel={(event) => {
        event.preventDefault();
        if (!busy) onCancel();
      }}
      aria-labelledby="edit-mode-title"
      className="m-auto w-[30rem] max-w-[90vw] space-y-4 rounded-lg border border-border bg-popover p-5 text-sm text-foreground backdrop:bg-background/80"
    >
      <h2 id="edit-mode-title" className="flex items-center gap-2 font-title text-lg">
        <Shield className="size-5" /> Enter Edit Mode?
      </h2>
      <p>
        While in Edit Mode, all changes will automatically save to your separate mods folder. Do you want to continue?
      </p>
      <p className="text-muted-foreground">
        Original game archives stay unchanged. OpenVI tracks imports so you can disable or remove them later. Exiting
        Edit Mode locks editing; installed imports remain active until disabled.
      </p>
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={onCancel}
          className="rounded-sm border border-border px-3 py-2 hover:bg-muted disabled:opacity-40"
        >
          Cancel
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void enable()}
          className="text-primary-foreground rounded-sm bg-primary px-3 py-2 disabled:opacity-40"
        >
          Continue
        </button>
      </div>
    </dialog>
  );
}
