import type { ModEntry } from './mods';

/** Asset names are verified texture references, and may include shared users. */
export function modDescription(entry: ModEntry, assets: readonly string[] = []): string {
  if (entry.kind === 'texture') {
    if (assets.length) return `Used by ${assets.join(', ')}`;
    const dimensions = entry.detail.match(/\b\d+\s*[×x]\s*\d+\b/)?.[0];
    return dimensions ? `Texture replacement · ${dimensions}` : 'Texture replacement';
  }
  if (entry.kind === 'script') return 'VISE script';
  const member = entry.detail.match(/\bmember\s+([\w.-]+)/i)?.[1];
  if (member) return `Edited dictionary member: ${member}`;
  if (/\.zdd$/i.test(entry.name)) return 'Model dictionary replacement';
  if (/\.(zdr|zft)$/i.test(entry.name)) return 'Model replacement';
  return 'Native asset replacement';
}
