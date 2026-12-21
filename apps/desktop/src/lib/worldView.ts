/** Where the world is looked at from (RAGE space, metres; radians). */
export type WorldStart = { x: number; y: number; z?: number; yaw?: number; pitch?: number };
const FIRST: WorldStart = { x: 1960, y: 1500, z: 140, yaw: 0.5, pitch: -0.2 };

/** Camera positions live only in this frontend session, never in saved map edits or localStorage. */
export function createWorldViews() {
  const views = new Map<string, WorldStart>();
  return {
    lastView(root: string): WorldStart {
      return { ...(views.get(root) ?? FIRST) };
    },
    keepLastView(root: string, view: WorldStart) {
      if (!Number.isFinite(view.x) || !Number.isFinite(view.y)) return;
      if ([view.z, view.yaw, view.pitch].some((part) => part !== undefined && !Number.isFinite(part))) return;
      views.set(root, { ...view });
    },
  };
}
export const { lastView, keepLastView } = createWorldViews();
