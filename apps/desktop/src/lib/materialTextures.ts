import type { MaterialReport, TextureSlot } from './model';

export type MaterialTexture = TextureSlot & { key: string; references: number };
/** A shader may refer to the same image in several slots/materials. */
export function uniqueMaterialTextures(materials: MaterialReport[]): MaterialTexture[] {
  const images = new Map<string, MaterialTexture>();
  for (const texture of materials.flatMap((material) => material.textures)) {
    let key: string | null = null;
    if (texture.textureHash) key = 'hash:' + texture.textureHash.toLowerCase();
    else if (texture.file) key = 'file:' + texture.file;
    if (!key) continue;
    const existing = images.get(key);
    if (existing) {
      existing.references += 1;
      if (!existing.file && texture.file) Object.assign(existing, texture);
    } else images.set(key, { ...texture, key, references: 1 });
  }
  return [...images.values()];
}
