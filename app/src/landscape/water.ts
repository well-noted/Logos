// Canals for the 3D view: each canal as a ribbon on the ground whose width and color follow the water in it, with arrows
// that run along it to show which way the water goes. The canals are found from the model's own patch variables (the number
// of the canal on a patch, its place along the canal from the head gate, and the water passing), so any landscape model that
// names them gets the same picture. Pure geometry: the scene gives it the ground's height and draws what it returns.

import { isNoData } from "./logic";
import { WATER_COLOR, type Rgb } from "./publicview";

/** One canal: points in patch units from the head gate to the end, and the water passing each (0 for a dry canal). */
export interface Canal { id: number; pts: [number, number][]; flow: number[]; /** A dash of an intake stub, drawn without arrows. */ stub?: boolean; /** The way water enters a canal from the river: not drawn, only the path its arrowheads slide along (from the river to the head gate). */ guide?: boolean }

/**
 * The canals in a grid: each canal number's patches in the order the model gave them (its place from the head gate; patches
 * with a negative place are not on the canal's path). `flow` may be null when the model has none, and every canal then
 * carries water.
 */
export function canalPaths(canal: Float32Array, order: Float32Array, flow: Float32Array | null, w: number): Canal[] {
  const by = new Map<number, { o: number; x: number; y: number; f: number }[]>();
  for (let i = 0; i < canal.length; i++) {
    const id = canal[i], o = order[i];
    if (isNoData(id) || !(id > 0) || isNoData(o) || o < 0) continue;
    const f = flow ? (isNoData(flow[i]) ? 0 : Math.max(0, flow[i])) : 1;
    const list = by.get(id) ?? [];
    list.push({ o, x: i % w, y: Math.floor(i / w), f });
    by.set(id, list);
  }
  return [...by.entries()].sort((a, b) => a[0] - b[0]).map(([id, list]) => {
    list.sort((p, q) => p.o - q.o);
    return { id, pts: list.map((p) => [p.x, p.y] as [number, number]), flow: list.map((p) => p.f) };
  }).filter((c) => c.pts.length >= 2);
}

/** Rounds a path's corners (Chaikin's cutting, `times` rounds), carrying the water along: ends stay where they are. */
export function smoothCanal(c: Canal, times = 2): Canal {
  let pts = c.pts, flow = c.flow;
  for (let n = 0; n < times; n++) {
    const np: [number, number][] = [pts[0]], nf: number[] = [flow[0]];
    for (let i = 0; i + 1 < pts.length; i++) {
      const [x0, y0] = pts[i], [x1, y1] = pts[i + 1];
      np.push([x0 * 0.75 + x1 * 0.25, y0 * 0.75 + y1 * 0.25], [x0 * 0.25 + x1 * 0.75, y0 * 0.25 + y1 * 0.75]);
      nf.push(flow[i] * 0.75 + flow[i + 1] * 0.25, flow[i] * 0.25 + flow[i + 1] * 0.75);
    }
    np.push(pts[pts.length - 1]);
    nf.push(flow[flow.length - 1]);
    pts = np;
    flow = nf;
  }
  return { id: c.id, pts, flow, stub: c.stub, guide: c.guide };
}

/** The ribbon's half-width in patch units for a flow: at least half a patch, up to about two patches at the most water. */
export function halfWidth(flow: number, maxFlow: number): number {
  if (!(flow > 0) || !(maxFlow > 0)) return 0.16;
  return 0.55 + 1.6 * Math.min(1, flow / maxFlow);
}

export const DRY_CANAL: Rgb = [112, 70, 44];

/** The water in a canal with little of it: a clear blue, deeper than the river's pale shore, so a canal never looks washed out. */
const CANAL_LOW: Rgb = [66, 134, 206];

/** The color of a canal where `flow` passes: pale and thin when there is little water, deep blue and wide when there is much; a dry canal is a brown ditch. */
export function canalColor(flow: number, maxFlow: number): Rgb {
  if (!(flow > 0) || !(maxFlow > 0)) return DRY_CANAL;
  const t = Math.min(1, Math.pow(flow / maxFlow, 0.8));
  return [0, 1, 2].map((k) => Math.round(CANAL_LOW[k] + (WATER_COLOR[k] - CANAL_LOW[k]) * t)) as Rgb;
}

export interface Ribbons {
  /** x, z (patch units) for each vertex; two vertices for each path point, left then right. */
  xz: Float32Array;
  /** r, g, b, 0 to 1. */
  rgb: Float32Array;
  /** u along the canal in units of `pattern` patches (arrows repeat once a pattern), v 0 to 1 across. */
  uv: Float32Array;
  /** 1 where the canal carries water (arrows show), 0 where it is dry. */
  wet: Float32Array;
  indices: Uint32Array;
}

/**
 * The ribbons for the canals: a strip of triangles along each, as wide as its water asks. `pattern` is how many patches one
 * arrow takes along the canal. The strip's direction is the canal's, head gate first, so the arrows run downstream.
 */
export function buildRibbons(all: readonly Canal[], pattern = 3, maxFlow?: number): Ribbons {
  const canals = all.filter((c) => !c.guide);
  const max = maxFlow ?? Math.max(0, ...canals.filter((c) => !c.stub).flatMap((c) => c.flow));
  const total = canals.reduce((n, c) => n + c.pts.length, 0);
  const xz = new Float32Array(total * 4), rgb = new Float32Array(total * 6), uv = new Float32Array(total * 4), wet = new Float32Array(total * 2);
  const indices: number[] = [];
  let v = 0;
  for (const c of canals) {
    const n = c.pts.length;
    let along = 0;
    for (let i = 0; i < n; i++) {
      const [x, y] = c.pts[i];
      const a = c.pts[Math.max(0, i - 1)], b = c.pts[Math.min(n - 1, i + 1)];
      let tx = b[0] - a[0], ty = b[1] - a[1];
      const len = Math.hypot(tx, ty) || 1;
      tx /= len; ty /= len;
      if (i > 0) along += Math.hypot(x - c.pts[i - 1][0], y - c.pts[i - 1][1]);
      const hw = c.stub ? 0.5 : halfWidth(c.flow[i], max);
      const col = (c.stub ? WATER_COLOR : canalColor(c.flow[i], max)).map((q) => q / 255);
      for (const side of [-1, 1]) {
        const k = v * 2;
        xz[k] = x - ty * hw * side;
        xz[k + 1] = y + tx * hw * side;
        rgb[v * 3] = col[0]; rgb[v * 3 + 1] = col[1]; rgb[v * 3 + 2] = col[2];
        uv[k] = along / pattern;
        uv[k + 1] = side < 0 ? 0 : 1;
        wet[v] = !c.stub && c.flow[i] > 0 ? 1 : 0;
        v++;
      }
      if (i > 0) {
        const p = v - 4, q = v - 2;
        indices.push(p, p + 1, q, p + 1, q + 1, q);
      }
    }
  }
  return { xz, rgb, uv, wet, indices: Uint32Array.from(indices) };
}

/** Arrowheads as triangles, in patch units: x, y for each vertex, six vertices (two triangles) for each arrowhead. */
export interface ArrowShapes { fill: Float32Array; outline: Float32Array }

/**
 * Arrowheads along each canal's centerline, `spacing` patches apart, `size` patches long, pointing the way the water runs (the canal's
 * own order: head gate first; an intake's guide runs from the river to the head gate, so the water is seen to come in from the river) and turning with the canal, so they stay arrows on curves. `phase` (0 to 1) slides them along by a
 * share of the spacing, for the water to be seen moving. A canal's water always gets at least `minPerCanal` arrowheads, however short, so no canal is left looking unmarked. `scaleAt` (a factor for a point of the ground, 1 by default) makes an arrowhead and its spacing larger or smaller where the view calls for it, as in the distance of a tilted view. They are drawn only where the canal carries water, and not on intake stubs.
 * The outline is the same shape a little larger, to go under the fill.
 */
export function arrowShapes(canals: readonly Canal[], spacing: number, size: number, phase = 0, scaleAt?: (x: number, y: number) => number, minPerCanal = 3): ArrowShapes {
  const fill: number[] = [], outline: number[] = [];
  const push = (out: number[], x: number, y: number, dx: number, dy: number, k: number, size: number) => {
    const nx = -dy, ny = dx;
    // A dart: the tip ahead, two wings behind and a notch between them.
    const tip = [x + dx * 0.6 * size * k, y + dy * 0.6 * size * k];
    const l = [x - dx * 0.4 * size * k + nx * 0.5 * size * k, y - dy * 0.4 * size * k + ny * 0.5 * size * k];
    const r = [x - dx * 0.4 * size * k - nx * 0.5 * size * k, y - dy * 0.4 * size * k - ny * 0.5 * size * k];
    const n = [x - dx * 0.1 * size * k, y - dy * 0.1 * size * k];
    out.push(tip[0], tip[1], l[0], l[1], n[0], n[1], tip[0], tip[1], n[0], n[1], r[0], r[1]);
  };
  for (const c of canals) {
    if (c.stub || c.pts.length < 2) continue;
    const cum = [0];
    for (let i = 1; i < c.pts.length; i++) cum.push(cum[i - 1] + Math.hypot(c.pts[i][0] - c.pts[i - 1][0], c.pts[i][1] - c.pts[i - 1][1]));
    const total = cum[cum.length - 1];
    let wetLength = 0;
    for (let i = 1; i < c.pts.length; i++) if (c.flow[i - 1] > 0 && c.flow[i] > 0) wetLength += cum[i] - cum[i - 1];
    if (!(wetLength > 0)) continue;
    const gap = Math.min(spacing, wetLength / ((c.guide ? 2 : minPerCanal) + 1));
    const at = (s: number): { x: number; y: number; wet: boolean } => {
      const t = Math.min(total, Math.max(0, s));
      let i = 1;
      while (i < cum.length - 1 && cum[i] < t) i++;
      const seg = cum[i] - cum[i - 1] || 1, f = (t - cum[i - 1]) / seg;
      return {
        x: c.pts[i - 1][0] + (c.pts[i][0] - c.pts[i - 1][0]) * f, y: c.pts[i - 1][1] + (c.pts[i][1] - c.pts[i - 1][1]) * f,
        wet: c.flow[i - 1] > 0 && c.flow[i] > 0,
      };
    };
    const start = at(0);
    let s = (((phase % 1) + 1) % 1) * gap * (scaleAt?.(start.x, start.y) ?? 1);
    while (s < total) {
      const p = at(s);
      const k = scaleAt?.(p.x, p.y) ?? 1;
      const sz = size * k;
      if (p.wet) {
        const a = at(s - sz * 0.5), b = at(s + sz * 0.5);
        const len = Math.hypot(b.x - a.x, b.y - a.y);
        if (len > 0) {
          const dx = (b.x - a.x) / len, dy = (b.y - a.y) / len;
          push(outline, p.x, p.y, dx, dy, 1.5, sz);
          push(fill, p.x, p.y, dx, dy, 1, sz);
        }
      }
      s += gap * k;
    }
  }
  return { fill: Float32Array.from(fill), outline: Float32Array.from(outline) };
}

/** The river cell nearest a point (a patch whose `river` value is at least `min`, which is what the model counts as river), and how far, in patches. */
export function nearestRiver(river: Float32Array, w: number, px: number, py: number, min = 0.65): { x: number; y: number; d: number } | null {
  let best: { x: number; y: number; d: number } | null = null;
  for (let i = 0; i < river.length; i++) {
    if (!(river[i] >= min)) continue;
    const x = i % w, y = Math.floor(i / w), d = Math.hypot(x - px, y - py);
    if (!best || d < best.d) best = { x, y, d };
  }
  return best;
}

/**
 * A short dashed line from each canal's head to the nearest river cell the model has, as dashes (canals with `stub` set), so an
 * intake is drawn joined to the river it takes from, and a guide (not drawn) for the arrowheads to slide along from the river into the canal. A river farther than `maxMeters` from the head gets no stub: the label says so instead.
 */
export function intakeStubs(canals: readonly Canal[], river: Float32Array, w: number, patchMeters: number, maxMeters = 500): Canal[] {
  const out: Canal[] = [];
  let n = 0;
  for (const c of canals) {
    const [hx, hy] = c.pts[0];
    const r = nearestRiver(river, w, hx, hy);
    if (!r || r.d * patchMeters > maxMeters || r.d < 0.75) continue;
    const dashes = Math.max(1, Math.round(r.d / 2));
    for (let k = 0; k < dashes; k++) {
      const t0 = k / dashes, t1 = (k + 0.7) / dashes;
      out.push({ id: -(++n), pts: [[hx + (r.x - hx) * t0, hy + (r.y - hy) * t0], [hx + (r.x - hx) * t1, hy + (r.y - hy) * t1]], flow: [1, 1], stub: true });
    }
    out.push({ id: -(++n), pts: [[r.x, r.y], [hx, hy]], flow: [1, 1], guide: true });
  }
  return out;
}

export interface Intake { id: number; px: number; py: number; text: string; /** A small second callout, when the river the model has is not near the head. */ note: string | null; atEdge: boolean }

/** Heads (or tails) that lie within `together` patches of one another, as groups of indices. */
function clusters(points: readonly { px: number; py: number }[], together: number): number[][] {
  const used = new Set<number>(), out: number[][] = [];
  points.forEach((a, i) => {
    if (used.has(i)) return;
    const g = points.map((b, j) => (Math.hypot(a.px - b.px, a.py - b.py) <= together ? j : -1)).filter((j) => j >= 0 && !used.has(j));
    g.forEach((j) => used.add(j));
    out.push(g);
  });
  return out;
}

/**
 * Where each canal takes its water in: its head, the first point of its path. A head at the edge of the world (within `margin`
 * patches) is an intake from outside the view and says which way the river lies; a head inside the world is a head gate. When
 * `metersToRiver` says the river the model has is farther than `maxMeters`, the label says its course is not in the data.
 * Heads within `together` patches of one another share one label. `river` is what the model calls its river ("the Salt River"), or null.
 */
export function intakes(canals: readonly Canal[], w: number, h: number, river: string | null, margin = 3, together = 8, metersToRiver?: (px: number, py: number) => number, maxMeters = 500): Intake[] {
  const from = river ? `the ${river.replace(/^the /i, "")}` : "the river";
  const heads = canals.map((c) => ({ id: c.id, px: c.pts[0][0], py: c.pts[0][1] }));
  return clusters(heads, together).map((group) => {
    const px = group.reduce((n, j) => n + heads[j].px, 0) / group.length, py = group.reduce((n, j) => n + heads[j].py, 0) / group.length;
    const east = w - 1 - px, west = px, north = py, south = h - 1 - py;
    const near = Math.min(east, west, north, south);
    const atEdge = near <= margin;
    const side = near === east ? "east" : near === west ? "west" : near === north ? "north" : "south";
    // One label for the group, and the note when any of its heads is far from the river the model has.
    const far = metersToRiver ? group.some((j) => metersToRiver(heads[j].px, heads[j].py) > maxMeters) : false;
    const parts = [`from ${from}${atEdge ? `, upstream to the ${side} of this view` : ""}`];
    if (group.length > 1) parts.push(`${group.length} canals`);
    return { id: heads[group[0]].id, px, py, text: `Water enters here (${parts.join("; ")})`, note: far ? "Intake: river's course here is uncertain" : null, atEdge };
  });
}

export interface Tail { id: number; px: number; py: number; text: string; reaches: boolean }

/**
 * Where each canal's water ends: a canal that carries water to its last patch ends in the fields ("Canal ends: water has spread into
 * the fields"); one that has run dry before its end is marked where the water stops. A canal with no water at all has no mark. Tails within
 * `together` patches of one another share a label.
 */
export function tails(canals: readonly Canal[], together = 8): Tail[] {
  const ends = canals.flatMap((c) => {
    if (c.stub) return [];
    let last = -1;
    for (let i = 0; i < c.flow.length; i++) if (c.flow[i] > 0) last = i;
    if (last < 0) return [];
    return [{ id: c.id, px: c.pts[last][0], py: c.pts[last][1], reaches: last === c.pts.length - 1 }];
  });
  const out: Tail[] = [];
  for (const reaches of [true, false]) {
    const list = ends.filter((e) => e.reaches === reaches);
    for (const group of clusters(list, together)) {
      const px = group.reduce((n, j) => n + list[j].px, 0) / group.length, py = group.reduce((n, j) => n + list[j].py, 0) / group.length;
      const many = group.length > 1 ? ` (${group.length} canals)` : "";
      out.push({ id: list[group[0]].id, px, py, reaches, text: (reaches ? "Canal ends: water has spread into the fields" : "Water runs out here: the canal beyond is dry") + many });
    }
  }
  return out;
}

/** Where a canal's name goes: its middle, moved `beside` patches to one side (the north side, or the west for a canal that runs north and south), so the name sits next to the canal and not on it. */
export function canalNameSpot(c: Canal, beside = 3): { px: number; py: number } {
  const i = Math.max(1, Math.min(c.pts.length - 1, c.pts.length >> 1));
  const [x0, y0] = c.pts[i - 1], [x1, y1] = c.pts[Math.min(c.pts.length - 1, i + 1)];
  const len = Math.hypot(x1 - x0, y1 - y0) || 1;
  let nx = -(y1 - y0) / len, ny = (x1 - x0) / len;
  if (Math.abs(ny) < 0.3 ? nx > 0 : ny > 0) { nx = -nx; ny = -ny; }
  const [x, y] = c.pts[i];
  return { px: x + nx * beside, py: y + ny * beside };
}

// ---- flowing lines: the water drawn as light streaks that drift downstream --------------------------------------------

/** FlowStreaks as triangles: x, y in patch units for each vertex, its opacity (0 to 1), and the indices of the triangles. */
export interface FlowStreaks { xy: Float32Array; alpha: Float32Array; indices: Uint32Array }

/** A number in [0, 1) from three integers: the same streak gets the same value every frame, which is all the "randomness" the picture has (it never touches the model's random numbers). */
export function unitHash(a: number, b: number, c: number): number {
  let h = (Math.imul(a | 0, 374761393) + Math.imul(b | 0, 668265263) + Math.imul(c | 0, 2147483647)) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  h ^= h >>> 16;
  return (h >>> 0) / 4294967296;
}

class StreakBuilder {
  xy: number[] = [];
  alpha: number[] = [];
  indices: number[] = [];
  /** A thin strip from `from` to `to` along a line, `half` patches to each side; its ends fade out so a streak has no hard edge. */
  strip(points: readonly { x: number; y: number; tx: number; ty: number }[], half: number, a: number): void {
    const base = this.xy.length / 2;
    points.forEach((p, i) => {
      const al = i === 0 || i === points.length - 1 ? 0 : a;
      this.xy.push(p.x - p.ty * half, p.y + p.tx * half, p.x + p.ty * half, p.y - p.tx * half);
      this.alpha.push(al, al);
    });
    for (let i = 0; i + 1 < points.length; i++) {
      const v = base + i * 2;
      this.indices.push(v, v + 1, v + 2, v + 1, v + 3, v + 2);
    }
  }
  done(): FlowStreaks {
    return { xy: Float32Array.from(this.xy), alpha: Float32Array.from(this.alpha), indices: Uint32Array.from(this.indices) };
  }
}

/**
 * Light streaks drifting downstream along each canal's centerline (head gate to the end, an intake's guide from the river into the head
 * gate): thin lines in a few lanes across the canal, each lane drifting at a speed that follows the canal's water. Where the water is
 * strong the streaks are many, bright and quick; as it thins toward a tail they are fewer and fainter; a dry stretch has none. `time`
 * is seconds of drift; `unit` is how many patches one pixel covers, so a streak is a line a pixel or two thick at any zoom. A streak's
 * place, length and fate come from a fixed hash of its canal and number, so the picture is the same each time and uses no random numbers.
 */
export function streakShapes(canals: readonly Canal[], time: number, unit: number, maxFlow?: number): FlowStreaks {
  const b = new StreakBuilder();
  const max = maxFlow ?? Math.max(0, ...canals.filter((c) => !c.stub && !c.guide).flatMap((c) => c.flow));
  if (!(max > 0)) return b.done();
  for (const c of canals) {
    if (c.stub || c.pts.length < 2) continue;
    const cum = [0];
    for (let i = 1; i < c.pts.length; i++) cum.push(cum[i - 1] + Math.hypot(c.pts[i][0] - c.pts[i - 1][0], c.pts[i][1] - c.pts[i - 1][1]));
    const total = cum[cum.length - 1];
    const ratio = (f: number) => (c.guide ? 0.6 : Math.min(1, Math.max(0, f / max)));
    const at = (s: number) => {
      const t = Math.min(total, Math.max(0, s));
      let i = 1;
      while (i < cum.length - 1 && cum[i] < t) i++;
      const seg = cum[i] - cum[i - 1] || 1, f = (t - cum[i - 1]) / seg;
      const dx = c.pts[i][0] - c.pts[i - 1][0], dy = c.pts[i][1] - c.pts[i - 1][1], len = Math.hypot(dx, dy) || 1;
      const wet = c.flow[i - 1] > 0 && c.flow[i] > 0;
      return { x: c.pts[i - 1][0] + dx * f, y: c.pts[i - 1][1] + dy * f, tx: dx / len, ty: dy / len, r: wet ? ratio(c.flow[i - 1] + (c.flow[i] - c.flow[i - 1]) * f) : 0 };
    };
    const wetFlows = c.flow.filter((f) => f > 0);
    if (!wetFlows.length) continue;
    const rMean = ratio(wetFlows.reduce((n, f) => n + f, 0) / wetFlows.length);
    const seed = Math.abs(c.id) * 7919;
    const lanes = Math.max(2, Math.min(4, Math.round(halfWidth(rMean * max, max) * 1.6)));
    const speed = 1.4 + 3.6 * rMean;
    for (let k = 0; k < lanes; k++) {
      const lane = lanes > 1 ? (k / (lanes - 1) - 0.5) * 1.5 : 0;
      const spacing = 3 + unitHash(seed, k, 999) * 1.8;
      const shift = time * speed * (0.85 + 0.3 * unitHash(seed, k, 998));
      const mMin = Math.floor((-shift - 6) / spacing), mMax = Math.ceil((total - shift) / spacing);
      for (let m = mMin; m <= mMax; m++) {
        const h1 = unitHash(seed + k, m, 1), h2 = unitHash(seed + k, m, 2), h3 = unitHash(seed + k, m, 3);
        const s0 = m * spacing + shift + (h1 - 0.5) * spacing * 0.5;
        const len = Math.max(1.8 + 3 * h2, 14 * unit);
        if (s0 + len < 0 || s0 > total) continue;
        const mid = at(s0 + len / 2);
        if (!(mid.r > 0)) continue;
        if (h3 > 0.25 + 0.75 * mid.r) continue; // the more water, the more streaks
        const a = (0.3 + 0.55 * mid.r) * (0.75 + 0.25 * h1);
        const half = Math.max(0.07, 1.4 * unit);
        const pts = [s0, s0 + len / 2, s0 + len].map((s) => {
          const p = at(s);
          const off = lane * (c.guide ? 0.8 : halfWidth(p.r * max, max));
          return { x: p.x - p.ty * off, y: p.y + p.tx * off, tx: p.tx, ty: p.ty };
        });
        b.strip(pts, half, a);
      }
    }
  }
  return b.done();
}

/**
 * Gentler ripples drifting along the river's band in the way the river flows (`dir`, a unit vector in patch units: x east, y south):
 * short faint lines on a fixed scatter over the cells counted as river, each travelling a few patches and then starting again.
 */
export function rippleShapes(river: Float32Array, w: number, dir: readonly [number, number], time: number, unit: number): FlowStreaks {
  const b = new StreakBuilder();
  const travel = 5;
  for (let i = 0; i < river.length; i++) {
    const r = river[i];
    if (!(r >= 0.65) || unitHash(i, 0, 11) > 0.2) continue;
    const speed = 0.7 + 0.7 * unitHash(i, 1, 11);
    const off = ((time * speed + unitHash(i, 3, 11) * travel) % travel) - travel / 2;
    const cx = (i % w) + (unitHash(i, 4, 11) - 0.5) + dir[0] * off, cy = Math.floor(i / w) + (unitHash(i, 5, 11) - 0.5) + dir[1] * off;
    const len = Math.max(2 + 2.5 * unitHash(i, 6, 11), 12 * unit);
    const fade = 1 - Math.abs(off) / (travel / 2);
    const a = (0.2 + 0.2 * r) * fade * (0.7 + 0.3 * unitHash(i, 7, 11));
    if (!(a > 0.02)) continue;
    const pts = [-0.5, 0, 0.5].map((f) => ({ x: cx + dir[0] * len * f, y: cy + dir[1] * len * f, tx: dir[0], ty: dir[1] }));
    b.strip(pts, Math.max(0.07, 1.2 * unit), a);
  }
  return b.done();
}
