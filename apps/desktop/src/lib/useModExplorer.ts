import { invoke } from '@tauri-apps/api/core';
import { useEffect, useMemo, useState } from 'react';

import { modsListings } from './modExplorer';
import { withPackGroups } from './modOrganization';
import { modEnvironment, modRunnerKey, type ModEnvironment } from './mods';
import { useModOrganization } from './useModOrganization';

export function useModExplorer(game: string | null, gameName: string, revision: number) {
  const [runner, setRunner] = useState(localStorage.getItem(modRunnerKey) ?? '');
  const [state, setState] = useState<{ game: string; environment: ModEnvironment } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { organization } = useModOrganization(game ?? '', runner);
  useEffect(() => {
    if (!game) return;
    const controller = new AbortController();
    const gamePath = game;
    const cancelled = () => controller.signal.aborted;
    setError(null);
    async function load() {
      const selected = localStorage.getItem(modRunnerKey) || (await invoke<string[]>('mod_runners'))[0] || '';
      if (cancelled()) return;
      setRunner(selected);
      if (!selected) {
        setState(null);
        return;
      }
      localStorage.setItem(modRunnerKey, selected);
      const environment = await modEnvironment(gamePath, selected);
      if (!cancelled()) setState({ game: gamePath, environment });
    }
    void load().catch((error: unknown) => {
      if (!cancelled()) {
        setError(String(error));
        setState(null);
      }
    });
    return () => {
      controller.abort();
    };
  }, [game, revision]);
  const entries = state?.game === game ? state.environment.entries : [];
  const listings = useMemo(
    () => modsListings(game ?? '', gameName, entries, withPackGroups(organization, entries)),
    [game, gameName, entries, organization],
  );
  return { runner, entries, listings, error };
}
