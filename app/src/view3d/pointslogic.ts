// The 3D conversation view's pure parts (docs/view3d-points.md): reading the model's lists, which turns are shown, how high each stands,
// where each speaker's recent turns center, and how a measured number is printed. No drawing and no reading of the model here, so
// node tests can check every rule. The numbers are the model's own; the view only places them.

import type { HintDoc, HintMarker, HintPoints } from "./hintdoc";

/** One reporter the host is asked for (`model_list_columns`). */
export interface ListAsk { text: string; kind: "nums" | "words" | "one" }

/** One column of the host's reply. */
export type ListColumn = { kind: "nums"; values: (number | null)[] } | { kind: "words"; values: string[] } | { kind: "one"; value: number | null } | { error: string };
export interface ListsReply { ticks: number | null; columns: ListColumn[] }

/** The turns a model reported so far, one entry for each, in turn order. A missing number is NaN. */
export interface Turns {
  count: number;
  x: Float64Array;
  y: Float64Array;
  z: Float64Array | null;
  /** The speaker of each turn, as text, or null when the model gave no group. */
  group: string[] | null;
  label: string[] | null;
  measure: Float64Array | null;
}

/** The reporters to ask for, in order, and where each one's answer is: the same order as the asks. */
export interface PointsAsks {
  asks: ListAsk[];
  at: { x: number; y: number; z: number; group: number; label: number; measure: number; markers: { x: number; y: number; z: number }[] };
}

export function pointsAsks(hint: HintPoints, markers: readonly HintMarker[], measure: string | null): PointsAsks {
  const asks: ListAsk[] = [];
  const add = (text: string | null, kind: ListAsk["kind"]) => (text === null ? -1 : asks.push({ text, kind }) - 1);
  const at = {
    x: add(hint.x, "nums"), y: add(hint.y, "nums"), z: add(hint.z, "nums"), group: add(hint.group, "words"), label: add(hint.label, "words"), measure: add(measure, "nums"),
    markers: markers.map((k) => ({ x: add(k.x, "one"), y: add(k.y, "one"), z: add(k.z, "one") })),
  };
  return { asks, at };
}

export interface Decoded { turns: Turns | null; markers: ({ x: number; y: number; z: number } | null)[]; problems: string[] }

/** The model's lists as turns. Lists of different lengths are cut to the shortest and said so; a column that failed is a problem, and without x and y there are no turns. */
export function decodeLists(reply: ListsReply, a: PointsAsks): Decoded {
  const problems: string[] = [];
  const col = (i: number): ListColumn | null => (i < 0 ? null : reply.columns[i] ?? null);
  const nums = (i: number, what: string): (number | null)[] | null => {
    const c = col(i);
    if (!c) return null;
    if ("error" in c) { problems.push(`${what}: ${c.error}`); return null; }
    return c.kind === "nums" ? c.values : null;
  };
  const words = (i: number, what: string): string[] | null => {
    const c = col(i);
    if (!c) return null;
    if ("error" in c) { problems.push(`${what}: ${c.error}`); return null; }
    return c.kind === "words" ? c.values : null;
  };
  const xs = nums(a.at.x, "x"), ys = nums(a.at.y, "y");
  const zs = nums(a.at.z, "z"), ms = nums(a.at.measure, "measure");
  const gs = words(a.at.group, "group"), ls = words(a.at.label, "label");
  const markers = a.at.markers.map((m) => {
    const one = (i: number) => { const c = col(i); return c && "kind" in c && c.kind === "one" ? c.value : null; };
    const x = one(m.x), y = one(m.y), z = m.z < 0 ? 0 : one(m.z);
    return x === null || y === null || z === null ? null : { x, y, z };
  });
  if (!xs || !ys) return { turns: null, markers, problems };
  const lists = [xs.length, ys.length, ...[zs, ms, gs, ls].filter((l): l is NonNullable<typeof l> => l !== null).map((l) => l.length)];
  const n = Math.min(...lists);
  if (Math.max(...lists) !== n) problems.push(`the lists are not all the same length (${lists.join(", ")}): the shortest is used`);
  const f = (l: (number | null)[]) => Float64Array.from({ length: n }, (_, i) => l[i] ?? NaN);
  return { turns: { count: n, x: f(xs), y: f(ys), z: zs ? f(zs) : null, group: gs ? gs.slice(0, n) : null, label: ls ? ls.slice(0, n) : null, measure: ms ? f(ms) : null }, markers, problems };
}

/** Whether the third meaning axis says anything: it is there, and the shown turns do not all stand at one value (a model that has no third axis may report zeros). */
export function hasSpace(t: Turns | null): boolean {
  if (!t || !t.z) return false;
  let lo = Infinity, hi = -Infinity;
  for (let i = 0; i < t.count; i++) { const v = t.z[i]; if (Number.isFinite(v)) { lo = Math.min(lo, v); hi = Math.max(hi, v); } }
  return hi > lo;
}

/** The tallest the time view stands, in scene units. */
export const TIME_HEIGHT = 26;

/** The turns shown when `now` turns have been taken and the newest `keep` are kept (0 for all): turn numbers `first` to `now`, counted from 1. */
export function shownTurns(now: number, keep: number): { first: number; last: number } {
  if (now <= 0) return { first: 1, last: 0 };
  const first = keep > 0 ? Math.max(1, now - keep + 1) : 1;
  return { first, last: now };
}

/**
 * How high a turn stands in the time view: `(turn - first) * 26 / span`, where `span` is `keep - 1`, or `max(20, now)` when all are kept.
 * With `keep` 40 and 100 turns, turn 61 stands at 0 and turn 100 at 26; with all kept and 10 turns, turn 10 stands at 13. (With all
 * kept the first turn is counted as 0, so the picture does not jump when the first turns arrive.)
 */
export function timeHeight(turn: number, now: number, keep: number): number {
  const first = keep > 0 ? now - keep + 1 : 0;
  const span = keep > 0 ? Math.max(1, keep - 1) : Math.max(20, now);
  return ((turn - first) * TIME_HEIGHT) / span;
}

/** Where the picture is centered and how many scene units one unit of meaning takes: the same scale on every axis, so shapes are not stretched. */
export interface Fit { cx: number; cy: number; cz: number; scale: number }

export function fitBounds(t: Turns, first: number, last: number, space: boolean, half: number): Fit {
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  const axes = [t.x, t.y, space && t.z ? t.z : null];
  for (let i = first - 1; i < last; i++) {
    axes.forEach((a, k) => {
      if (!a) return;
      const v = a[i];
      if (Number.isFinite(v)) { lo[k] = Math.min(lo[k], v); hi[k] = Math.max(hi[k], v); }
    });
  }
  const mid = (k: number) => (Number.isFinite(lo[k]) ? (lo[k] + hi[k]) / 2 : 0);
  const reach = Math.max(...[0, 1, 2].map((k) => (Number.isFinite(lo[k]) ? hi[k] - lo[k] : 0)));
  // A single point or a flat run still gets a scale: one unit of meaning is a tenth of the floor.
  const scale = reach > 0 ? (2 * half * 0.9) / reach : half / 10;
  return { cx: mid(0), cy: mid(1), cz: mid(2), scale };
}

/** The center of each speaker's last `k` shown turns (turn numbers from 1): the mean of their places, as the view computes it and labels it. */
export function groupCenters(t: Turns, first: number, last: number, k = 5): { group: string; x: number; y: number; z: number; turns: number[] }[] {
  if (!t.group) return [];
  const by = new Map<string, number[]>();
  for (let i = first - 1; i < last; i++) {
    const g = t.group[i];
    const l = by.get(g) ?? [];
    l.push(i);
    by.set(g, l);
  }
  const out: { group: string; x: number; y: number; z: number; turns: number[] }[] = [];
  for (const [group, all] of by) {
    const mine = all.slice(-k).filter((i) => Number.isFinite(t.x[i]) && Number.isFinite(t.y[i]));
    if (!mine.length) continue;
    const mean = (a: Float64Array | null) => (a ? mine.reduce((s, i) => s + (Number.isFinite(a[i]) ? a[i] : 0), 0) / mine.length : 0);
    out.push({ group, x: mean(t.x), y: mean(t.y), z: mean(t.z), turns: mine.map((i) => i + 1) });
  }
  return out;
}

/** The distinct speakers in the order they first spoke, so a speaker keeps a color as the window moves. */
export function groupOrder(t: Turns): string[] {
  const seen: string[] = [];
  if (t.group) for (const g of t.group) if (!seen.includes(g)) seen.push(g);
  return seen;
}

/** A measured number as shown: two decimals, a tie going away from zero as NetLogo's `precision` does, so 0.615 shows as 0.62. The stored number is not changed. */
export function measureText(v: number): string {
  if (!Number.isFinite(v)) return "no value";
  // Shift the decimal point in the number's shortest text, so 0.615 is 61.5 and not 61.49999999999999.
  const shifted = Number(`${Math.abs(v)}e2`);
  const hundredths = Number.isFinite(shifted) ? Math.round(shifted) : Math.round(Math.abs(v) * 100);
  return ((Math.sign(v) * hundredths) / 100).toFixed(2);
}

/** The measure as a phrase: the model's words with the number put before a closing "(measured)", as in "gap to the turn before 0.62 (measured)". */
export function measurePhrase(label: string | null, v: number): string {
  const words = (label ?? "measure").trim();
  const m = /^(.*?)\s*\(measured\)$/.exec(words);
  return m ? `${m[1] || "measure"} ${measureText(v)} (measured)` : `${words} ${measureText(v)}`;
}

/** A hover or live line for one turn: the speaker, the model's text, and the measured number with its words. */
export function turnLine(t: Turns, i: number, measureLabel: string | null): string {
  const who = t.group ? t.group[i] : null;
  const text = t.label ? t.label[i] : null;
  const head = text ?? `${who ? `${who}, ` : ""}turn ${i + 1}`;
  const has = t.measure && Number.isFinite(t.measure[i]) && i > 0;
  // A model's own label may already carry the number; it is not added a second time.
  return has && !head.includes(measureText(t.measure![i])) ? `${head}, ${measurePhrase(measureLabel, t.measure![i])}` : head;
}

/** One color for each speaker, in the order they first spoke: well apart in hue, in the model's own six (orange, teal, violet, yellow, blue, pink), for a dark and a light background. */
const GROUP_DARK = ["#ff9e4a", "#4ad1c8", "#b58cff", "#ffd84a", "#5aa7ff", "#ff7ab6"];
const GROUP_LIGHT = ["#d9650a", "#0a8f88", "#7a4bd6", "#a88200", "#1f6fd1", "#c4357d"];
export const groupPalette = (dark: boolean): readonly string[] => (dark ? GROUP_DARK : GROUP_LIGHT);

/** The reporters' names written in a hint can be words that suggest noise: the panel says so, as the network view does. */
export function guessesRandom(doc: HintDoc): boolean {
  const p = doc.points;
  const names = [p?.x, p?.y, p?.z, p?.group, p?.label, doc.measure?.reporter, ...doc.markers.flatMap((m) => [m.x, m.y, m.z])];
  return names.some((n) => !!n && /random/i.test(n));
}

/** The Show chooser's choices (turns kept): 0 is all. */
export const KEEP_CHOICES: readonly number[] = [20, 40, 80, 0];
export const keepWords = (k: number) => (k === 0 ? "All turns" : `Last ${k} turns`);
