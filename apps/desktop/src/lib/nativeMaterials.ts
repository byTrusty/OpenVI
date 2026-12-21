import * as THREE from 'three';

/** Each loaded material is corrected once, even when several meshes or assemblies share it. */
const corrected = new WeakSet<THREE.Material>();

/**
 * SixNG keeps DirectX green in its native normal PNGs. glTF/three.js expect the other handedness.
 * Compensate in the viewer, after GLTFLoader has handled missing tangents. Original images and exports
 * stay untouched. A regular GLB (including a Blender re-export) must retain its own convention.
 */
export function applyNativeNormalConvention(root: THREE.Object3D, generator: unknown): void {
  if (generator !== 'sixng-extractor') return;
  root.traverse((object) => {
    if (!(object instanceof THREE.Mesh)) return;
    const materials = Array.isArray(object.material) ? object.material : [object.material];
    for (const material of materials) {
      if (!(material instanceof THREE.MeshStandardMaterial) || corrected.has(material)) continue;
      const hash: unknown = material.userData['shader_name_hash'];
      const textures: unknown = material.userData['textures'];
      if (
        typeof hash !== 'string' ||
        !/^[0-9a-f]{8}$/i.test(hash) ||
        !Array.isArray(textures) ||
        !material.normalMap ||
        material.normalMapType !== THREE.TangentSpaceNormalMap
      ) {
        continue;
      }
      // Multiply the loader's scale: it has its own sign adjustment when tangents are absent.
      material.normalScale.y *= -1;
      corrected.add(material);
    }
  });
}
