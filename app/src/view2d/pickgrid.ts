// Finding the turtle or link under the pointer without looking at all of them: a uniform grid of buckets over the world, built once per
// sample (O(n)), and a lookup that looks at the buckets around a point and at most `MAX_CANDIDATES` turtles in them. Pure logic: runs under
// node's test runner. Only reads positions; nothing here touches the model.

/** The most turtles one lookup examines; when more are close, the nearest ones to the point are kept. */
export const MAX_CANDIDATES = 256;

/** A grid over points (x to the right, y down or up, any origin), one bucket per `cell` units. */
export class PointGrid {
  private readonly start: Int32Array;
  private readonly items: Int32Array;
  readonly cols: number;
  readonly rows: number;

  constructor(private readonly xs: ArrayLike<number>, private readonly ys: ArrayLike<number>, readonly minX: number, readonly minY: number, width: number, height: number, readonly cell: number, count = xs.length) {
    this.cols = Math.max(1, Math.ceil(width / cell));
    this.rows = Math.max(1, Math.ceil(height / cell));
    const counts = new Int32Array(this.cols * this.rows + 1);
    const bucket = new Int32Array(count).fill(-1);
    for (let i = 0; i < count; i++) {
      if (!Number.isFinite(xs[i]) || !Number.isFinite(ys[i])) continue;
      const b = this.bucketOf(xs[i], ys[i]);
      bucket[i] = b;
      counts[b + 1]++;
    }
    for (let b = 0; b < this.cols * this.rows; b++) counts[b + 1] += counts[b];
    this.start = counts;
    this.items = new Int32Array(counts[this.cols * this.rows]);
    const fill = counts.slice(0, this.cols * this.rows);
    for (let i = 0; i < count; i++) if (bucket[i] >= 0) this.items[fill[bucket[i]]++] = i;
  }

  private col(x: number): number { return Math.min(this.cols - 1, Math.max(0, Math.floor((x - this.minX) / this.cell))); }
  private row(y: number): number { return Math.min(this.rows - 1, Math.max(0, Math.floor((y - this.minY) / this.cell))); }
  private bucketOf(x: number, y: number): number { return this.row(y) * this.cols + this.col(x); }

  /** The points within `r` of (x, y), at most `max` of them (the nearest, when more are close), nearest first. */
  near(x: number, y: number, r: number, max = MAX_CANDIDATES): number[] {
    const out: number[] = [];
    const c0 = this.col(x - r), c1 = this.col(x + r), r0 = this.row(y - r), r1 = this.row(y + r);
    const r2 = r * r;
    for (let row = r0; row <= r1; row++) for (let col = c0; col <= c1; col++) {
      const b = row * this.cols + col;
      for (let k = this.start[b]; k < this.start[b + 1]; k++) {
        const i = this.items[k];
        const dx = this.xs[i] - x, dy = this.ys[i] - y;
        if (dx * dx + dy * dy <= r2) out.push(i);
      }
    }
    const d = (i: number) => (this.xs[i] - x) ** 2 + (this.ys[i] - y) ** 2;
    out.sort((a, b) => d(a) - d(b));
    return out.length > max ? out.slice(0, max) : out;
  }
}

/** The cell size for a world: one bucket per 4 by 4 patches, 8 by 8 above a million patches. */
export function cellFor(patches: number): number {
  return patches > 1_000_000 ? 8 : 4;
}

/** The point nearest (x, y) within `r`, by brute force: what `PointGrid.near` must agree with. */
export function nearestBrute(xs: ArrayLike<number>, ys: ArrayLike<number>, x: number, y: number, r: number, count = xs.length): number | null {
  let best = -1, bd = r * r;
  for (let i = 0; i < count; i++) {
    const d = (xs[i] - x) ** 2 + (ys[i] - y) ** 2;
    if (d <= bd) { bd = d; best = i; }
  }
  return best < 0 ? null : best;
}

/** How far (in pixels) a pointer may be from a turtle and still point at it: wider for a finger than for a mouse or a pen. */
export function pickRadius(pointerType: string): number {
  return pointerType === "touch" ? 20 : 8;
}
