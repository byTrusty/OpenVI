import { useEffect, useState } from 'react';

import { organizationKey, readOrganization, type ModOrganization } from './modOrganization';

export function useModOrganization(game: string, runner: string) {
  const key = organizationKey(game, runner);
  const load = () => {
    try {
      return readOrganization(localStorage.getItem(key));
    } catch {
      return readOrganization(null);
    }
  };
  const [saved, setSaved] = useState(() => ({ key, value: load() }));
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const reload = () => setSaved({ key, value: load() });
    window.addEventListener('openvi-mod-organization-changed', reload);
    window.addEventListener('storage', reload);
    return () => {
      window.removeEventListener('openvi-mod-organization-changed', reload);
      window.removeEventListener('storage', reload);
    };
  }, [key]);
  const organization = saved.key === key ? saved.value : load();
  function update(change: (previous: ModOrganization) => ModOrganization) {
    const value = change(organization);
    try {
      localStorage.setItem(key, JSON.stringify(value));
      setSaved({ key, value });
      setError(null);
      window.dispatchEvent(new Event('openvi-mod-organization-changed'));
    } catch (error) {
      setError(`Could not save mod organization: ${String(error)}`);
    }
  }
  return { organization, update, error };
}
