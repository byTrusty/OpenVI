/** Session-only inspection overrides. Nothing here is serialized with the saved camera view. */
export class InspectionEdits<T> {
  private changes = new Map<number, { original: number[]; matrix: number[]; context: T; hidden: boolean }>();

  get size(): number {
    return this.changes.size;
  }

  get(id: number) {
    return this.changes.get(id);
  }

  set(id: number, original: ArrayLike<number>, matrix: ArrayLike<number>, context: T): boolean {
    const next = Array.from(matrix);
    if (next.length !== 16 || !next.every(Number.isFinite)) return false;
    const previous = this.changes.get(id);
    this.changes.set(id, {
      original: previous?.original ?? Array.from(original),
      matrix: next,
      context: previous?.context ?? context,
      hidden: previous?.hidden ?? false,
    });
    return true;
  }

  hide(id: number): void {
    const change = this.changes.get(id);
    if (change) change.hidden = true;
  }

  reset(id: number): number[] | null {
    const original = this.changes.get(id)?.original ?? null;
    this.changes.delete(id);
    return original;
  }

  clear(): void {
    this.changes.clear();
  }

  entries() {
    return this.changes.entries();
  }
}
