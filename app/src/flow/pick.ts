// Picking several blocks and notes of the Flowchart: Ctrl or
// Shift and a click adds one or takes it out, and a box drawn on empty canvas picks what it
// touches. Kept free of the page so it can be tested; tab.tsx moves, styles and removes
// what is picked.

/** The picked ones after a Ctrl or Shift click on `id`, and the one selected; a single pick
 * is just a selection. `picked` is empty when one block or none is selected (`selected`). */
export function togglePick(picked: string[], selected: string | null, id: string): { picked: string[]; selected: string | null } {
  const have = picked.length ? picked : selected ? [selected] : [];
  const next = have.includes(id) ? have.filter((x) => x !== id) : [...have, id];
  return { picked: next.length > 1 ? next : [], selected: next[next.length - 1] ?? null };
}

export interface PickRect { x: number; y: number; w: number; h: number }

/** The ids of the rectangles a box from (x0, y0) to (x1, y1), drawn either way, touches. */
export function boxPick(rects: { id: string; r: PickRect | null }[], x0: number, y0: number, x1: number, y1: number): string[] {
  const [l, r] = [Math.min(x0, x1), Math.max(x0, x1)], [t, b] = [Math.min(y0, y1), Math.max(y0, y1)];
  return rects.filter(({ r: q }) => q && q.x < r && q.x + q.w > l && q.y < b && q.y + q.h > t).map(({ id }) => id);
}

/** A drag's offset with Shift held: kept to the axis it has gone further along, so what is
 * dragged stays in line with where it was; without Shift, as dragged. */
export function lockAxis(dx: number, dy: number, shift: boolean): { dx: number; dy: number } {
  if (!shift) return { dx, dy };
  return Math.abs(dx) >= Math.abs(dy) ? { dx, dy: 0 } : { dx: 0, dy };
}
