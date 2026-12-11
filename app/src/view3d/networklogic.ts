// The 3D network view's logic, with no drawing in it (docs/view3d-network.md): reading the host's agent columns, putting links on
// floors, stacking and ordering the floors, choosing the links to show, placing the nodes. Pure, so it runs under node's test runner.
//
// Nothing here changes a number the model gave: sizes, weights and the floors' values are the model's own; the view only decides where
// to put them. The ring orders ("by size", "by partners") are placements for the eye, and say so in the panel.

import type { FloorOrder, HintFloor, HintNetwork } from "./hintdoc";

// ------------------------------------------------------------------------------------------------ the host's columns

/** A column of one reporter: numbers (NaN where the value was not a number), or words as indexes into a table. */
export type Column =
  | { kind: "num"; values: Float64Array; error: string | null }
  | { kind: "cat"; index: Uint32Array; words: string[]; error: string | null };

/** One half of the host's `model_network_columns` reply (crates/logos-app/src/agentcols.rs documents the bytes). */
export interface AgentColumns {
  kind: "turtles" | "links";
  count: number;
  ticks: number | null;
  /** Turtles: `who`. */
  who: Float64Array;
  /** Links: the `who` of each end, the breed's number (0 for `links`, then the breeds asked for from 1; 65535 for none) and whether the link is directed. */
  end1: Float64Array;
  end2: Float64Array;
  breed: Uint16Array;
  directed: Uint8Array;
  columns: Column[];
}

const NO_WORD = 0xffffffff;

export function decodeAgentColumns(buf: ArrayBuffer): AgentColumns {
  const v = new DataView(buf);
  const descLen = v.getUint32(0, true);
  const count = v.getUint32(4, true);
  const desc = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 8, descLen))) as { ticks: number | null; kind: "turtles" | "links"; columns: { kind: "num" | "cat"; words?: string[]; error: string | null }[] };
  let at = 8 + descLen;
  const pad = (n: number) => Math.ceil(n / 8) * 8;
  const f64 = () => { const a = new Float64Array(buf.slice(at, at + count * 8)); at += count * 8; return a; };
  const out: AgentColumns = { kind: desc.kind, count, ticks: desc.ticks, who: new Float64Array(0), end1: new Float64Array(0), end2: new Float64Array(0), breed: new Uint16Array(0), directed: new Uint8Array(0), columns: [] };
  if (desc.kind === "turtles") out.who = f64();
  else {
    out.end1 = f64();
    out.end2 = f64();
    out.breed = new Uint16Array(buf.slice(at, at + count * 2));
    at += pad(count * 2);
    out.directed = new Uint8Array(buf.slice(at, at + count));
    at += pad(count);
  }
  for (const c of desc.columns) {
    if (c.kind === "num") out.columns.push({ kind: "num", values: f64(), error: c.error });
    else {
      out.columns.push({ kind: "cat", index: new Uint32Array(buf.slice(at, at + count * 4)), words: c.words ?? [], error: c.error });
      at += pad(count * 4);
    }
  }
  return out;
}

/** The reply of the host's `model_network_columns`: the nodes' length (u64), the link breeds' names' length (u64), the names (a JSON list, the
 *  model's own link breeds in declaration order, found in its code and the files it includes), the nodes' columns, then the links' columns,
 *  all from one moment of the run. */
export function splitNetworkColumns(buf: ArrayBuffer): { nodes: ArrayBuffer; links: ArrayBuffer; breeds: string[] } {
  const v = new DataView(buf);
  const nodesLen = Number(v.getBigUint64(0, true)), namesLen = Number(v.getBigUint64(8, true));
  const at = 16 + namesLen;
  if (!Number.isSafeInteger(nodesLen) || !Number.isSafeInteger(namesLen) || at + nodesLen > buf.byteLength) throw new Error("the network read came back in a form this view does not know");
  const breeds = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 16, namesLen))) as string[];
  return { nodes: buf.slice(at, at + nodesLen), links: buf.slice(at + nodesLen), breeds };
}

/** The tick the host read the columns at (null before reset-ticks), from the reply's description alone. */
export function columnsTick(buf: ArrayBuffer): number | null {
  const len = new DataView(buf).getUint32(0, true);
  const d = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 8, len))) as { ticks: number | null };
  return d.ticks;
}

/** The text of one value of a word column, or null when there is none. */
export function wordAt(c: Column, i: number): string | null {
  if (c.kind !== "cat") return null;
  const k = c.index[i];
  return k === NO_WORD ? null : (c.words[k] ?? null);
}

// ------------------------------------------------------------------------------------------------ sizes

/** The most floors drawn: a link variable with more values than this is not a way to tell layers apart. */
export const MAX_FLOORS = 96;
export const NODE_MIN_RADIUS = 0.1;
export const NODE_RADIUS_RANGE = 0.36;

/** A node's radius in patches' worth of the scene: `0.1 + 0.36 sqrt(v / max)`. A value that is not a positive number, or no maximum, gives the smallest. */
export function nodeRadius(v: number, max: number): number {
  if (!(v > 0) || !(max > 0) || !Number.isFinite(v) || !Number.isFinite(max)) return NODE_MIN_RADIUS;
  return (NODE_MIN_RADIUS * 100 + NODE_RADIUS_RANGE * 100 * Math.sqrt(Math.min(1, v / max))) / 100;
}

/** The largest finite value of a column, 0 when there is none. */
export function maxFinite(values: ArrayLike<number>): number {
  let m = 0;
  for (let i = 0; i < values.length; i++) if (Number.isFinite(values[i]) && values[i] > m) m = values[i];
  return m;
}

// ------------------------------------------------------------------------------------------------ floors

/** One floor as the data gives it: its key (a link breed's name, or a value of the floors variable) and the links lying on it. */
export interface FloorLinks { key: string | number; links: number[] }

/**
 * Puts links on floors. `keys` gives each link's floor key; floors are listed in the order a key first appears, after any `declared`
 * keys (a link breed with no links yet still has its floor). A link whose key is null lies on no floor.
 */
export function groupFloors(keys: readonly (string | number | null)[], declared: readonly (string | number)[] = []): FloorLinks[] {
  const floors: FloorLinks[] = [];
  const at = new Map<string | number, number>();
  const floorOf = (k: string | number) => {
    let i = at.get(k);
    if (i === undefined) { i = floors.length; at.set(k, i); floors.push({ key: k, links: [] }); }
    return floors[i];
  };
  for (const k of declared) floorOf(k);
  for (let i = 0; i < keys.length; i++) { const k = keys[i]; if (k !== null) floorOf(k).links.push(i); }
  return floors;
}

export interface FloorFacts {
  key: string | number;
  /** Links on the floor, and their weights added up. */
  count: number;
  total: number;
  /** The group word of the floor's hint, if any. */
  group: string | null;
}

/** The default order of floors: as listed for breeds, by value (ascending) for a variable. */
export function defaultOrder(byVariable: boolean): FloorOrder { return byVariable ? "value" : "listed"; }

/**
 * Where each floor goes: position 0 is the bottom floor. `listed` keeps the order the floors came in; `value` puts the smallest number
 * (or the first in alphabetical order) at the bottom; `weight` and `links` put the floor with the most at the bottom; `group` keeps
 * the floors of a group together, groups in the order their first floor was listed (floors with no group last). Ties keep the listed order.
 * Returns, for floor i, its position.
 */
export function floorOrder(floors: readonly FloorFacts[], order: FloorOrder): number[] {
  const idx = floors.map((_, i) => i);
  const cmpListed = (a: number, b: number) => a - b;
  const firstGroup = new Map<string, number>();
  floors.forEach((f, i) => { if (f.group !== null && !firstGroup.has(f.group)) firstGroup.set(f.group, i); });
  const rank = (i: number) => (floors[i].group === null ? Infinity : firstGroup.get(floors[i].group as string)!);
  let cmp = cmpListed;
  if (order === "value") {
    cmp = (a, b) => {
      const x = floors[a].key, y = floors[b].key;
      if (typeof x === "number" && typeof y === "number") return x - y || a - b;
      return String(x).localeCompare(String(y), "en", { numeric: true }) || a - b;
    };
  } else if (order === "weight") cmp = (a, b) => floors[b].total - floors[a].total || a - b;
  else if (order === "links") cmp = (a, b) => floors[b].count - floors[a].count || a - b;
  else if (order === "group") cmp = (a, b) => (rank(a) === rank(b) ? 0 : rank(a) < rank(b) ? -1 : 1) || a - b;
  idx.sort(cmp);
  const pos = new Array<number>(floors.length);
  idx.forEach((fi, p) => { pos[fi] = p; });
  return pos;
}

// ------------------------------------------------------------------------------------------------ links

/**
 * The `n` heaviest of the links in `ids` (indexes into `weights`), heaviest first; a tie keeps the model's order. A weight that is not a
 * number counts as 0. Does not change `ids`.
 */
export function topLinks(weights: ArrayLike<number>, ids: readonly number[], n: number): number[] {
  const w = (i: number) => (Number.isFinite(weights[i]) ? weights[i] : 0);
  return ids.slice().sort((a, b) => w(b) - w(a) || a - b).slice(0, Math.max(0, n));
}

/** How many distinct nodes each node shares a link with, over the links in `ids` on any floor (a link to itself does not count). */
export function partners(end1: ArrayLike<number>, end2: ArrayLike<number>, nodeCount: number, ids?: readonly number[]): Uint32Array {
  const seen: Set<number>[] = new Array(nodeCount);
  const add = (a: number, b: number) => { (seen[a] ??= new Set()).add(b); };
  const each = (i: number) => {
    const a = end1[i], b = end2[i];
    if (a < 0 || b < 0 || a >= nodeCount || b >= nodeCount || a === b || !Number.isInteger(a) || !Number.isInteger(b)) return;
    add(a, b);
    add(b, a);
  };
  if (ids) ids.forEach(each);
  else for (let i = 0; i < end1.length; i++) each(i);
  const out = new Uint32Array(nodeCount);
  for (let i = 0; i < nodeCount; i++) out[i] = seen[i]?.size ?? 0;
  return out;
}

/** Each node's index by its `who`, and the index a link's end names (-1 when the node is not among those listed). */
export function nodeIndex(whos: ArrayLike<number>): Map<number, number> {
  const m = new Map<number, number>();
  for (let i = 0; i < whos.length; i++) m.set(whos[i], i);
  return m;
}

export function linkEnds(whos: ArrayLike<number>, end1: ArrayLike<number>, end2: ArrayLike<number>): { a: Int32Array; b: Int32Array } {
  const at = nodeIndex(whos);
  const a = new Int32Array(end1.length), b = new Int32Array(end1.length);
  for (let i = 0; i < end1.length; i++) { a[i] = at.get(end1[i]) ?? -1; b[i] = at.get(end2[i]) ?? -1; }
  return { a, b };
}

// ------------------------------------------------------------------------------------------------ places

/** Where nodes stand on a floor: x and z in scene units, a node's own place being the same on every floor. */
export interface Places { x: Float64Array; z: Float64Array }

/** `radius` times the unit circle, the nodes round it in the order given (`order[i]` is the node at the ith place; the first is at angle 0). */
export function ringPositions(order: readonly number[], nodeCount: number, radius: number): Places {
  const x = new Float64Array(nodeCount), z = new Float64Array(nodeCount);
  const n = order.length;
  for (let i = 0; i < n; i++) {
    const t = (2 * Math.PI * i) / n;
    x[order[i]] = Math.cos(t) * radius;
    z[order[i]] = Math.sin(t) * radius;
  }
  return { x, z };
}

/** The nodes sorted by a key, largest first, ties in model order: the order of a ring "by size" or "by partners". A key that is not a number counts as smaller than any number. */
export function orderByKey(key: ArrayLike<number>): number[] {
  const k = (i: number) => (Number.isFinite(key[i]) ? key[i] : -Infinity);
  const idx: number[] = [];
  for (let i = 0; i < key.length; i++) idx.push(i);
  return idx.sort((a, b) => k(b) - k(a) || a - b);
}

/**
 * The model's own places (xcor, ycor) fitted into a square of half-width `half` around the middle of the nodes' box, one scale for both
 * directions so the shape is the model's. Nodes with no place sit in the middle. `z` runs down the model's y (north is away from the viewer).
 */
export function modelPositions(xs: ArrayLike<number>, ys: ArrayLike<number>, half: number): Places {
  const n = xs.length;
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (let i = 0; i < n; i++) {
    if (!Number.isFinite(xs[i]) || !Number.isFinite(ys[i])) continue;
    x0 = Math.min(x0, xs[i]); x1 = Math.max(x1, xs[i]); y0 = Math.min(y0, ys[i]); y1 = Math.max(y1, ys[i]);
  }
  const x = new Float64Array(n), z = new Float64Array(n);
  if (!(x1 >= x0)) return { x, z };
  const span = Math.max(x1 - x0, y1 - y0) || 1;
  const s = (2 * half) / span, cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
  for (let i = 0; i < n; i++) {
    if (!Number.isFinite(xs[i]) || !Number.isFinite(ys[i])) continue;
    x[i] = (xs[i] - cx) * s;
    z[i] = 0 - (ys[i] - cy) * s;
  }
  return { x, z };
}

// ------------------------------------------------------------------------------------------------ the network as the view holds it

export interface NetFloor {
  key: string | number;
  /** The words shown on the floor and in the list: the hint's label, else the breed's plain name, else the value. */
  label: string;
  color: string | null;
  group: string | null;
  /** The floor's links (indexes into the network's links), heaviest first. */
  links: number[];
  total: number;
  /** Link breeds' floors are directed or not as the breed is; a variable's floors are directed when every link on it is. */
  directed: boolean;
}

export interface Network {
  count: number;
  whos: Float64Array;
  /** The model's own size of each node (the `size` reporter), or null. */
  sizes: Float64Array | null;
  /** The model's own `height` of each node (the lifted view's), or null when the hint gives none. */
  heights: Float64Array | null;
  /** The model's own place of each node. */
  xs: Float64Array;
  ys: Float64Array;
  linkCount: number;
  a: Int32Array;
  b: Int32Array;
  weight: Float64Array;
  /** Links with an end that is not among the nodes are left out of every floor; this counts them. */
  dropped: number;
  floors: NetFloor[];
  partners: Uint32Array;
  /** Floors beyond `MAX_FLOORS` are left out, the ones with the fewest links first; this counts them. */
  floorsCut: number;
  /** The labels of the floors left out, in plain words. */
  floorsCutNames: string[];
  /** The floors come from `floors=breed`, or from a link variable. */
  byVariable: boolean;
}

export interface BuildInput {
  /** The nodes: columns `who`, then (as asked) xcor, ycor, size. */
  nodes: AgentColumns;
  /** The links: ends, breed, directed, then (as asked) the weight and the floors variable. */
  links: AgentColumns;
  /** Index into `columns` of each asked reporter, or -1. */
  xcol: number; ycol: number; sizeCol: number; heightCol?: number; weightCol: number; floorCol: number;
  /** Link breeds' names in the order the host numbered them (from 1). */
  breeds: readonly string[];
  hint: HintNetwork;
  floorHints: readonly HintFloor[];
}

const num = (c: Column | undefined, i: number): number => (c && c.kind === "num" ? c.values[i] : NaN);

/** The columns a request for this network asks of the host, in the order `buildNetwork` reads them. */
export function nodeReporters(hint: HintNetwork): string[] { return ["xcor", "ycor", ...(hint.size ? [hint.size] : []), ...(hint.height ? [hint.height] : [])]; }
export function linkReporters(hint: HintNetwork): { text: string; kind: "num" | "cat" }[] {
  const out: { text: string; kind: "num" | "cat" }[] = [];
  if (hint.weight) out.push({ text: hint.weight, kind: "num" });
  if (hint.floors && hint.floors !== "breed") out.push({ text: hint.floors, kind: "cat" });
  return out;
}

export function buildNetwork(inp: BuildInput): Network {
  const { nodes, links, hint } = inp;
  const count = nodes.count;
  const { a, b } = linkEnds(nodes.who, links.end1, links.end2);
  const n = links.count;
  const weight = new Float64Array(n).fill(1);
  const wc = links.columns[inp.weightCol];
  if (hint.weight && wc && wc.kind === "num") for (let i = 0; i < n; i++) weight[i] = wc.values[i];
  const byVariable = !!hint.floors && hint.floors !== "breed";
  // Each link's floor key.
  const keys: (string | number | null)[] = new Array(n).fill(null);
  let dropped = 0;
  const declared: (string | number)[] = [];
  if (byVariable) {
    const fc = links.columns[inp.floorCol];
    for (let i = 0; i < n; i++) {
      if (a[i] < 0 || b[i] < 0) { dropped++; continue; }
      const w = fc ? wordAt(fc, i) : null;
      keys[i] = w === null ? null : (/^-?\d+(\.\d+)?$/.test(w) ? Number(w) : w);
    }
  } else if (hint.floors === "breed") {
    inp.breeds.forEach((nm) => declared.push(nm));
    for (let i = 0; i < n; i++) {
      if (a[i] < 0 || b[i] < 0) { dropped++; continue; }
      const k = links.breed[i];
      keys[i] = k >= 1 && k <= inp.breeds.length ? inp.breeds[k - 1] : null;
    }
  } else {
    declared.push("links");
    for (let i = 0; i < n; i++) { if (a[i] < 0 || b[i] < 0) dropped++; else keys[i] = "links"; }
  }
  let grouped = groupFloors(keys, declared);
  const hintFor = (k: string | number) => inp.floorHints.find((h) => h.value === String(k));
  // Over the cap, the floors with the fewest links go (a tie: the one listed later); the rest keep their listed order.
  const floorsCut = Math.max(0, grouped.length - MAX_FLOORS);
  let floorsCutNames: string[] = [];
  if (floorsCut) {
    const order = grouped.map((_, i) => i).sort((x, y) => grouped[y].links.length - grouped[x].links.length || x - y);
    const keep = new Set(order.slice(0, MAX_FLOORS));
    floorsCutNames = grouped.filter((_, i) => !keep.has(i)).map((g) => hintFor(g.key)?.label ?? String(g.key));
    grouped = grouped.filter((_, i) => keep.has(i));
  }
  const floors: NetFloor[] = grouped.map((g) => {
    const h = hintFor(g.key);
    const ids = topLinks(weight, g.links, g.links.length);
    let total = 0;
    for (const i of g.links) if (Number.isFinite(weight[i])) total += weight[i];
    const directed = g.links.length > 0 && g.links.every((i) => links.directed[i] === 1);
    return { key: g.key, label: h?.label ?? String(g.key), color: h?.color ?? null, group: h?.group ?? null, links: ids, total, directed };
  });
  const sizes = hint.size && inp.sizeCol >= 0 && nodes.columns[inp.sizeCol]?.kind === "num" ? (nodes.columns[inp.sizeCol] as { values: Float64Array }).values : null;
  const hc = inp.heightCol !== undefined && inp.heightCol >= 0 ? nodes.columns[inp.heightCol] : undefined;
  const heights = hint.height && hc?.kind === "num" ? hc.values : null;
  const xs = new Float64Array(count), ys = new Float64Array(count);
  for (let i = 0; i < count; i++) { xs[i] = num(nodes.columns[inp.xcol], i); ys[i] = num(nodes.columns[inp.ycol], i); }
  const onFloors: number[] = [];
  for (const f of floors) onFloors.push(...f.links);
  return { count, whos: nodes.who, sizes, heights, xs, ys, linkCount: n, a, b, weight, dropped, floors, floorsCut, floorsCutNames, partners: partners(a, b, count, onFloors), byVariable };
}

/** How high the lifted view stands a node: `top · sqrt(v / max v)`; a node with no value, or none above 0, stands on the ground. */
export const LIFT_TOP = 16;
export function liftHeights(values: ArrayLike<number>, top: number = LIFT_TOP): Float64Array {
  const out = new Float64Array(values.length);
  const max = maxFinite(values);
  if (!(max > 0)) return out;
  for (let i = 0; i < values.length; i++) { const v = values[i]; if (Number.isFinite(v) && v > 0) out[i] = top * Math.sqrt(v / max); }
  return out;
}

/** The views a hint allows, the one it opens on first: `lifted` needs a `height`; with no `floors` key the lifted view is the first. */
export type NetworkMode = "floors" | "lifted";
export function networkModes(hint: HintNetwork): NetworkMode[] {
  if (!hint.height) return ["floors"];
  return hint.floors ? ["floors", "lifted"] : ["lifted", "floors"];
}

/** Floors in position order (bottom first) for an order, `null` meaning the hint's own or the default. */
export function stackedFloors(net: Network, order: FloorOrder | null): number[] {
  const o = order ?? defaultOrder(net.byVariable);
  const pos = floorOrder(net.floors.map((f) => ({ key: f.key, count: f.links.length, total: f.total, group: f.group })), o);
  return pos.map((p, i) => [p, i]).sort((x, y) => x[0] - y[0]).map((x) => x[1]);
}

/** The placement of nodes on every floor for a ring order. `model` uses the model's xcor and ycor; the others put the nodes round a circle. */
export type RingOrder = "model" | "size" | "partners";
export const RING_ORDERS: readonly RingOrder[] = ["model", "size", "partners"];

export function placeNodes(net: Network, ring: RingOrder, half: number): Places {
  if (ring === "model") return modelPositions(net.xs, net.ys, half);
  const key = ring === "size" && net.sizes ? net.sizes : Float64Array.from(net.partners);
  return ringPositions(orderByKey(key), net.count, half);
}

// ------------------------------------------------------------------------------------------------ colors

const PALETTE_LIGHT = ["#1b6fb0", "#2a8fb8", "#0f7f8f", "#b5651d", "#a14a76", "#7a5ab5", "#2e8b57", "#6b7280"];
const PALETTE_DARK = ["#5aa9e6", "#56c2dc", "#3cc0b0", "#f0a458", "#e07fb0", "#a78bfa", "#6fcf97", "#aab2bd"];

/** The colors floors take when the model's floor lines give none. Floors are told apart by their label too, never by color alone. */
export function floorPalette(dark: boolean): readonly string[] { return dark ? PALETTE_DARK : PALETTE_LIGHT; }
