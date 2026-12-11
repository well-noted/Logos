// Which link is under the pointer in the 2D view: the distance from a point to a link's drawn segment, the way NetLogo draws a link on a
// world that wraps (the shortest path, in two pieces where it crosses the edge). Pure geometry in world (patch) units; the view turns the
// pointer into world units and a pixel radius into patches. Only reads positions.

export interface WorldBox { minPxcor: number; maxPxcor: number; minPycor: number; maxPycor: number; wrapX: boolean; wrapY: boolean }

/** The distance from point (px, py) to the segment (x0, y0)-(x1, y1). */
export function distToSegment(px: number, py: number, x0: number, y0: number, x1: number, y1: number): number {
  const dx = x1 - x0, dy = y1 - y0;
  const len2 = dx * dx + dy * dy;
  const t = len2 === 0 ? 0 : Math.max(0, Math.min(1, ((px - x0) * dx + (py - y0) * dy) / len2));
  return Math.hypot(px - (x0 + t * dx), py - (y0 + t * dy));
}

/**
 * The pieces a link is drawn as: one segment, or two where its shortest path crosses a wrapping edge (the end that is more than half the
 * world away is drawn past the edge, and the other end's copy is drawn past the opposite edge).
 */
export function drawnSegments(a: [number, number], b: [number, number], w: WorldBox): [number, number, number, number][] {
  const width = w.maxPxcor - w.minPxcor + 1, height = w.maxPycor - w.minPycor + 1;
  let sx = 0, sy = 0;
  if (w.wrapX && Math.abs(b[0] - a[0]) > width / 2) sx = b[0] < a[0] ? width : -width;
  if (w.wrapY && Math.abs(b[1] - a[1]) > height / 2) sy = b[1] < a[1] ? height : -height;
  if (sx === 0 && sy === 0) return [[a[0], a[1], b[0], b[1]]];
  return [[a[0], a[1], b[0] + sx, b[1] + sy], [a[0] - sx, a[1] - sy, b[0], b[1]]];
}

/** The distance from a point to the link between `a` and `b`, as the link is drawn. */
export function linkDistance(p: [number, number], a: [number, number], b: [number, number], w: WorldBox): number {
  let best = Infinity;
  for (const [x0, y0, x1, y1] of drawnSegments(a, b, w)) best = Math.min(best, distToSegment(p[0], p[1], x0, y0, x1, y1));
  return best;
}

/** The link columns the picking reads: the ends are the turtles' `who`, looked up in `positions`. */
export interface LinkEnds { n: number; end1: ArrayLike<number>; end2: ArrayLike<number>; hidden: ArrayLike<number> }

/**
 * The index of the link nearest the point within `radius` world units, or null. `at` gives a turtle's position by `who` (null when it is
 * gone). A link with a hidden mark, or with an end that has no position, is passed over. Looks at every link: the 2D view's links are
 * few enough that this costs well under a millisecond.
 */
export function pickLink(p: [number, number], l: LinkEnds, at: (who: number) => [number, number] | null, w: WorldBox, radius: number): number | null {
  let best = -1, bd = radius;
  for (let i = 0; i < l.n; i++) {
    if (l.hidden[i]) continue;
    const a = at(l.end1[i]), b = at(l.end2[i]);
    if (!a || !b) continue;
    const d = linkDistance(p, a, b, w);
    if (d <= bd) { bd = d; best = i; }
  }
  return best < 0 ? null : best;
}
