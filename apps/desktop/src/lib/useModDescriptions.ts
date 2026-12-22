import { invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';

import type { ModEntry } from './mods';

/** Resolve descriptions separately so opening/managing imports never waits on a model search. */
export function useModDescriptions(game: string, runner: string, entries: ModEntry[] | undefined) {
  const [assets, setAssets] = useState<Record<string, string[]>>({});
  useEffect(() => {
    const controller = new AbortController();
    const cancelled = () => controller.signal.aborted;
    setAssets({});
    async function load() {
      const quick = await invoke<Record<string, string[]>>('mod_descriptions', { game, runner, indexed: false });
      if (cancelled()) return;
      setAssets(quick);
      const value = await invoke<Record<string, string[]>>('mod_descriptions', { game, runner, indexed: true });
      if (!cancelled()) setAssets(value);
    }
    if (runner && entries?.some((entry) => entry.kind === 'texture')) void load().catch(() => {}); // Keep available names or the generic description if metadata is unavailable.
    return () => {
      controller.abort();
    };
  }, [game, runner, entries]);
  return assets;
}
