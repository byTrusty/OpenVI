/** A pausable animation loop. Stopping retains the caller's scene; disposal prevents later restarts. */
export function frameLoop(
  draw: FrameRequestCallback,
  request: (callback: FrameRequestCallback) => number = (callback) => requestAnimationFrame(callback),
  cancel: (id: number) => void = (id) => cancelAnimationFrame(id),
) {
  let frame: number | null = null;
  let active = false;
  let disposed = false;
  let generation = 0;
  function schedule() {
    if (active && !disposed && frame === null) {
      const ticket = generation;
      frame = request((now) => tick(now, ticket));
    }
  }
  function tick(now: number, ticket: number) {
    if (ticket !== generation) return;
    frame = null;
    if (!active || disposed) return;
    draw(now);
    schedule();
  }
  return {
    setActive(shown: boolean) {
      const next = shown && !disposed;
      if (active === next) return;
      generation++;
      active = next;
      if (!active && frame !== null) {
        cancel(frame);
        frame = null;
      }
      schedule();
    },
    dispose() {
      generation++;
      disposed = true;
      active = false;
      if (frame !== null) cancel(frame);
      frame = null;
    },
  };
}
