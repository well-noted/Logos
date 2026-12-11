// Compare side by side in the 3D tab: your run on the left and another run (the model authors' reference run, or a
// run kept with Keep this run) on the right, with one camera and one timeline. The other run is a recording, read from files: nothing
// is run again. Pure logic: runs under node's test runner.

import type { Markers } from "./logic";

/** A run read from its folder (the host's `landscape_run`), as the 3D tab keeps it. */
export interface RecordedRun {
  folder: string;
  label: string;
  /** The settings it was made with (switches as 1 and 0). */
  settings: Record<string, number>;
  /** The end of the run: each grid by its lowercase name, and the counts. */
  end: Map<string, Float32Array>;
  endCounts: { label: string; part: number; whole: number }[];
  steps: number;
  /** Every step, when the recording kept them (`frames/`): the ticks, each grid per step, the counts, shown values, haze and turtles. */
  frames: RecordedFrames | null;
  /** The model changed since the run was made (its stamp differs). */
  stale: boolean;
  /** Made under an older stamp: whether the model changed is not known. */
  olderStamp?: boolean;
}

export interface RecordedFrames {
  ticks: number[];
  grids: Map<string, Float32Array[]>;
  steps: { tick: number; counts: { part: number; whole: number }[]; shows: Record<string, string>; haze: number | null }[];
  turtles: (readonly (number | string | number[])[])[][];
}

/** The index of the recorded step to show beside the live run's `tick`: the last step at or before it (the first, before any). */
export function stepIndexAt(ticks: readonly number[], tick: number): number {
  let i = 0;
  for (let k = 0; k < ticks.length; k++) if (ticks[k] <= tick) i = k;
  return i;
}

/** The other run's grids at a tick: that step's when it kept every step, else its end. Also says whether it is the end shown for a tick before it. */
export function gridsAt(run: RecordedRun, tick: number): { grids: Map<string, Float32Array>; step: number | null; endOnly: boolean } {
  const f = run.frames;
  if (!f || f.ticks.length === 0) return { grids: run.end, step: null, endOnly: true };
  const i = stepIndexAt(f.ticks, tick);
  const grids = new Map<string, Float32Array>();
  for (const [k, v] of f.grids) if (v[i]) grids.set(k, v[i]);
  for (const [k, v] of run.end) if (!grids.has(k)) grids.set(k, v);
  return { grids, step: i, endOnly: false };
}

/** The other run's counts at a tick (from its steps when kept, else its end). */
export function countsAt(run: RecordedRun, tick: number): { part: number; whole: number }[] {
  const f = run.frames;
  if (f && f.steps.length) return f.steps[stepIndexAt(f.ticks, tick)]?.counts ?? [];
  return run.endCounts.map((c) => ({ part: c.part, whole: c.whole }));
}

/** 1 for each patch where every one of the grids is the same in both runs, else 0 (grids missing on either side count as different). */
export function sameMask(a: readonly (Float32Array | null | undefined)[], b: readonly (Float32Array | null | undefined)[], n: number): Uint8Array {
  const out = new Uint8Array(n).fill(1);
  for (let g = 0; g < Math.max(a.length, b.length); g++) {
    const x = a[g], y = b[g];
    if (!x || !y || x.length !== n || y.length !== n) { out.fill(0); return out; }
    for (let i = 0; i < n; i++) if (x[i] !== y[i] && !(Number.isNaN(x[i]) && Number.isNaN(y[i]))) out[i] = 0;
  }
  return out;
}

/** "Gray out what is the same in both": the picture's texels of each patch marked same become a pale gray of their own brightness. */
export function grayOut(img: { w: number; h: number; rgba: Uint8ClampedArray }, mask: Uint8Array, patchesW: number, k: number): { w: number; h: number; rgba: Uint8ClampedArray } {
  const rgba = new Uint8ClampedArray(img.rgba);
  for (let y = 0; y < img.h; y++) {
    const py = Math.floor(y / k);
    for (let x = 0; x < img.w; x++) {
      if (!mask[py * patchesW + Math.floor(x / k)]) continue;
      const o = (y * img.w + x) * 4;
      const l = 0.299 * rgba[o] + 0.587 * rgba[o + 1] + 0.114 * rgba[o + 2];
      const v = 150 + l * 0.38;
      rgba[o] = v; rgba[o + 1] = v; rgba[o + 2] = v;
    }
  }
  return { w: img.w, h: img.h, rgba };
}

/** The line above the two sides: "Farm families: 56 in your run, 69 with conservation (13 more)". */
export function familiesLine(label: string, mine: number, theirs: number, theirName: string): string {
  const name = label.charAt(0).toUpperCase() + label.slice(1);
  const d = theirs - mine;
  return `${name}: ${fmt(mine)} in your run, ${fmt(theirs)} ${theirName}${d !== 0 ? ` (${fmt(Math.abs(d))} ${d > 0 ? "more" : "fewer"})` : ""}`;
}
const fmt = (n: number) => (Number.isInteger(n) ? String(n) : n.toFixed(1));

/** What the other side's header calls the other run: "with conservation" from "The same ten years with soil conservation", else "in the other run". */
export function theirWords(label: string): string {
  const m = /\bwith(out)? ([a-z][\w -]*)$/i.exec(label.trim());
  if (m) { const last = m[2].trim().split(/\s+/).pop()!; return `with${m[1] ?? ""} ${last}`; }
  return "in the other run";
}

// NetLogo's color numbers: 14 base hues, each with shades from black (x0) through the hue (x5) to white (x9.9).
const BASE: [number, number, number][] = [
  [141, 141, 141], [215, 50, 41], [241, 105, 19], [156, 109, 70], [237, 237, 47], [87, 176, 58], [42, 209, 57],
  [27, 158, 119], [82, 196, 196], [43, 140, 190], [50, 92, 168], [123, 78, 163], [166, 25, 105], [224, 126, 149],
];
/** The RGB of a NetLogo color number (as NetLogo's `extract-rgb`, to a unit's precision), or of an RGB list. */
export function netlogoRgb(c: number | number[]): [number, number, number] {
  if (Array.isArray(c)) return [c[0] ?? 0, c[1] ?? 0, c[2] ?? 0].map((v) => Math.max(0, Math.min(255, Math.round(v)))) as [number, number, number];
  const x = ((c % 140) + 140) % 140;
  const hue = Math.floor(x / 10), shade = x - hue * 10;
  const b = BASE[hue];
  if (shade < 5) return b.map((v) => Math.round((v * shade) / 5)) as [number, number, number];
  const t = (shade - 5) / 5;
  return b.map((v) => Math.round(v + (255 - v) * t)) as [number, number, number];
}

/** The recorded turtles of one step as markers: [who, xcor, ycor, shape, color, size, heading] each, placed as the live ones are. */
export function recordedMarkers(rows: readonly (readonly (number | string | number[])[])[], shapes: readonly string[], corner: { minPxcor: number; maxPycor: number }): Markers {
  const n = rows.length;
  const m: Markers = { count: n, who: new Float64Array(n), px: new Float32Array(n), py: new Float32Array(n), rgb: new Uint8Array(n * 3), size: new Float32Array(n), heading: new Float32Array(n), shape: new Uint16Array(n) };
  rows.forEach((r, i) => {
    const [who, x, y, shape, color, size, heading] = r as [number, number, number, string, number | number[], number, number];
    m.who[i] = who; m.px[i] = x - corner.minPxcor; m.py[i] = corner.maxPycor - y;
    const rgb = netlogoRgb(color);
    m.rgb.set(rgb, i * 3);
    m.size[i] = size > 0 ? size : 1; m.heading[i] = heading || 0;
    const s = shapes.findIndex((name) => name.toLowerCase() === String(shape).toLowerCase());
    m.shape[i] = s >= 0 ? s : 0;
  });
  return m;
}
