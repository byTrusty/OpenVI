/** A display filter only: native bytes and exported source JSON are never passed through it. */
export function metadataDisplay(text: string, namedOnly: boolean): string {
  if (!namedOnly || !text) return text;
  const visit = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(visit);
    if (!value || typeof value !== 'object') return value;
    return Object.fromEntries(
      Object.entries(value)
        .filter(([key]) => !/^Unresolved field \[[0-9a-f]{8}\]$/.test(key))
        .map(([key, item]) => [key, visit(item)]),
    );
  };
  try {
    return JSON.stringify(visit(JSON.parse(text)), null, 2);
  } catch {
    return text;
  }
}
