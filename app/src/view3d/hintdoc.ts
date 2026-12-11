// The `; @view3d*` comment lines of a model as a document the Legend and labels panel can change, and the way the panel writes
// them back. The panel edits nothing but these lines: every other line of the code comes back exactly as it was (a comment is all
// NetLogo sees, so the model's results and its opening in NetLogo do not depend on them). Pure logic: runs under node's test runner.
//
// A line the panel does not understand (an unknown tag, a malformed argument) is kept as it is, in `leftover`, and shown to the user,
// so editing one thing never loses another.

import { compassVector, isReader, refWord, words } from "../landscape/publicview";
import { isLabelsPath } from "../map/featurelabels";

/** A line that is one of the view's hints, as the panel manages them. */
export const MANAGED = /^\s*;+\s*@(?:logos:)?view3d(-[a-z]+)?(?=\s|$)/;

export type ClassStyle = "ground" | "water" | string;

export interface HintClass { variable: string; value: number; label: string; style: ClassStyle }
export interface HintWater { river: string | null; above: number; canal: string | null; order: string | null; flow: string | null; names: string | null }
export interface HintPlace { x: number; y: number; label: string; note: string | null }
export interface HintShow { name: string; label: string; note: string | null }
export interface HintScenario { name: string; op: string; value: number; label: string }
export interface HintCount { label: string; part: string; whole: string }
export interface HintTint { reporter: string; color: string; label: string }
export interface HintLines { variable: string; color: string; label: string }
/** A network drawn in 3D (`; @view3d-network`): every key is optional; see docs/view3d-network.md. */
export interface HintNetwork { of: string | null; floors: string | null; height: string | null; weight: string | null; size: string | null; order: FloorOrder | null; top: number | null }
export type FloorOrder = "listed" | "value" | "weight" | "links" | "group";
export const FLOOR_ORDERS: readonly FloorOrder[] = ["listed", "value", "weight", "links", "group"];
/** The label, color and group of one floor (`; @view3d-floor`). */
export interface HintFloor { value: string; label: string; color: string | null; group: string | null }
/** A conversation drawn in 3D, a bubble for each turn (`; @view3d-points`); each key is a reporter that reports a list with one entry for each turn. */
export interface HintPoints { x: string; y: string; z: string | null; group: string | null; label: string | null; keep: number | null; open: "time" | "space" | null }
/** A named place drawn as a cone with a trail (`; @view3d-marker`): reporters that report one number each. */
export interface HintMarker { label: string; x: string; y: string; z: string | null }
/** The number the model measured for each turn (`; @view3d-measure`): a reporter that reports a list of numbers, and what it is called. */
export interface HintMeasure { reporter: string; label: string }
export interface HintReference { label: string; folder: string; scenario: string; others: string[] }

export interface HintDoc {
  /** The plain `view3d height=... color=...` lines, as they are. */
  base: string[];
  /** Whether the view opens in the natural look. */
  look: boolean;
  /** `; @view3d off`: the model has no meaningful 3D picture of its patches. */
  off: boolean;
  classes: HintClass[];
  water: HintWater | null;
  /** The model's own river: a reporter, and the way it runs (a compass word or degrees). */
  riverWhere: { reporter: string; dir: string | null } | null;
  riverLabel: string | null;
  places: HintPlace[];
  about: string | null;
  shows: HintShow[];
  scenarios: HintScenario[];
  counts: HintCount[];
  reference: HintReference | null;
  /** Soil or ground pulled toward a color by degrees (a reporter that gives 0 to 1 for each patch), lines where a variable changes between patches, and a haze over the whole picture. */
  tints: HintTint[];
  lines: HintLines[];
  haze: HintTint | null;
  /** The model's own words for the line under the picture. */
  caption: string | null;
  /** A name for the turtles' symbol in the key. */
  agents: string | null;
  /** Where the world lies when the model sets no GIS envelope: min and max x, min and max y, in the units its places use. */
  extent: [number, number, number, number] | null;
  /** The model's file of names for its map (canals, rivers, places), relative to its folder (docs/feature-labels.md). */
  labels: string | null;
  /** The network the model asks to see as floors (a second one is kept in `leftover`), and the labels of its floors. */
  network: HintNetwork | null;
  floors: HintFloor[];
  /** The conversation the model asks to see as bubbles, its named places, and the number measured for each turn. */
  points: HintPoints | null;
  markers: HintMarker[];
  measure: HintMeasure | null;
  /** Lines the panel did not understand, kept as they are. */
  leftover: string[];
}

export function emptyHintDoc(): HintDoc {
  return { base: [], look: false, off: false, classes: [], water: null, riverWhere: null, riverLabel: null, places: [], about: null, shows: [], scenarios: [], counts: [], reference: null, tints: [], lines: [], haze: null, caption: null, agents: null, extent: null, labels: null, network: null, floors: [], points: null, markers: [], measure: null, leftover: [] };
}

const NAME = /^[a-z0-9_?!*<>=-]+$/i;
const COLOR = /^#[0-9a-f]{6}$/i;

const NETWORK_KEYS = ["of", "floors", "height", "weight", "size", "order", "top"];
const readerName = (s: string) => NAME.test(s) && isReader(s);

/** The network a line's words say, or null when any word is not understood (an unknown or repeated key, a command word, a number out of range). */
export function parseNetwork(w: string[]): HintNetwork | null {
  const kv = new Map<string, string>();
  for (const x of w) {
    const i = x.indexOf("=");
    if (i < 1 || !NETWORK_KEYS.includes(x.slice(0, i)) || kv.has(x.slice(0, i))) return null;
    kv.set(x.slice(0, i), x.slice(i + 1));
  }
  for (const k of ["of", "height", "weight", "size"]) { const v = kv.get(k); if (v !== undefined && !readerName(v)) return null; }
  const floors = kv.get("floors");
  if (floors !== undefined && floors !== "breed" && !readerName(floors)) return null;
  const order = kv.get("order");
  if (order !== undefined && !(FLOOR_ORDERS as readonly string[]).includes(order)) return null;
  const topText = kv.get("top");
  const top = topText === undefined ? null : /^\d+$/.test(topText) ? Number(topText) : NaN;
  if (top !== null && !(top >= 1 && top <= 5000)) return null;
  return { of: kv.get("of") ?? null, floors: floors ?? null, height: kv.get("height") ?? null, weight: kv.get("weight") ?? null, size: kv.get("size") ?? null, order: (order as FloorOrder | undefined) ?? null, top };
}

const POINTS_KEYS = ["x", "y", "z", "group", "label", "keep", "open"];

/** The conversation a line's words say, or null when any word is not understood (a breed or other bare word, an unknown or repeated key, a command word, a missing x or y, `open=space` without a z). */
export function parsePoints(w: string[]): HintPoints | null {
  const kv = new Map<string, string>();
  for (const x of w) {
    const i = x.indexOf("=");
    if (i < 1 || !POINTS_KEYS.includes(x.slice(0, i)) || kv.has(x.slice(0, i))) return null;
    kv.set(x.slice(0, i), x.slice(i + 1));
  }
  if (!kv.has("x") || !kv.has("y")) return null;
  for (const k of ["x", "y", "z", "group", "label"]) { const v = kv.get(k); if (v !== undefined && !readerName(v)) return null; }
  const keepText = kv.get("keep");
  if (keepText !== undefined && !(/^\d+$/.test(keepText) && Number(keepText) <= 100000)) return null;
  const open = kv.get("open");
  if (open !== undefined && open !== "time" && !(open === "space" && kv.has("z"))) return null;
  return { x: kv.get("x")!, y: kv.get("y")!, z: kv.get("z") ?? null, group: kv.get("group") ?? null, label: kv.get("label") ?? null, keep: keepText === undefined ? null : Number(keepText), open: (open as "time" | "space" | undefined) ?? null };
}

/** The floor a line's words say: value, label, then an optional color and an optional group word. */
export function parseFloor(w: string[]): HintFloor | null {
  if (!w[0]?.trim() || !w[1]?.trim()) return null;
  let color: string | null = null, group: string | null = null;
  if (w[2] !== undefined) {
    if (COLOR.test(w[2])) { color = w[2].toLowerCase(); group = w[3] ?? null; }
    else if (w[3] === undefined) group = w[2];
    else return null;
  }
  if (group !== null && !NAME.test(group)) return null;
  if (w.length > 4) return null;
  return { value: w[0], label: w[1], color, group };
}

/** The hints in a model's code. Lines that are not understood are kept in `leftover`. */
export function parseHintDoc(code: string): HintDoc {
  const d = emptyHintDoc();
  for (const raw of code.split("\n")) {
    const line = raw.replace(/\r$/, "");
    if (!MANAGED.test(line)) continue;
    const rest = line.trimStart().replace(/^;+\s*/, "");
    const tag = /^@(?:logos:)?view3d(-[a-z]+)?(?=\s|$)/.exec(rest)!;
    const w = words(rest.slice(tag[0].length).trim());
    const bad = () => { d.leftover.push(line); };
    switch (tag[1] ?? "") {
      case "": {
        const flags = w.map((x) => x.toLowerCase());
        if (flags.length === 1 && flags[0] === "look=natural") d.look = true;
        else if (flags.length === 1 && flags[0] === "off" && !d.off) d.off = true;
        else if (w.length && w.every((x) => /^(height|color|look|edges|relief)=/i.test(x))) d.base.push(line);
        else bad();
        break;
      }
      case "-class": {
        const value = Number(w[1]);
        const style = (w[3] ?? "ground").toLowerCase();
        if (NAME.test(w[0] ?? "") && w[1] !== undefined && Number.isFinite(value) && w[2] !== undefined && (style === "ground" || style === "water" || COLOR.test(style))) d.classes.push({ variable: w[0], value, label: w[2], style });
        else bad();
        break;
      }
      case "-water": {
        const kv = new Map<string, string>();
        let ok = w.length > 0;
        for (const x of w) { const i = x.indexOf("="); if (i < 1) { ok = false; break; } kv.set(x.slice(0, i), x.slice(i + 1)); }
        const above = Number(kv.get("above") ?? 0);
        const names = (k: string) => { const v = kv.get(k); return v && NAME.test(v) ? v : null; };
        if (ok && !d.water) d.water = { river: names("river"), above: Number.isFinite(above) && above > 0 && above < 1 ? above : 0, canal: names("canal"), order: names("order"), flow: names("flow"), names: names("names") };
        else bad();
        break;
      }
      case "-river":
        if (!d.riverWhere && isReader(w[0]) && (w[1] === undefined || compassVector(w[1]))) d.riverWhere = { reporter: w[0], dir: w[1] ?? null };
        else bad();
        break;
      case "-label":
        if ((w[0] ?? "").toLowerCase() === "river" && w[1] && d.riverLabel === null) d.riverLabel = w[1];
        else bad();
        break;
      case "-place": {
        const x = Number(w[0]), y = Number(w[1]);
        if (Number.isFinite(x) && Number.isFinite(y) && w[2]) d.places.push({ x, y, label: w[2], note: w[3] ?? null });
        else bad();
        break;
      }
      case "-about":
        if (w[0] && d.about === null) d.about = w[0];
        else bad();
        break;
      case "-caption":
        if (w[0] && d.caption === null) d.caption = w[0];
        else bad();
        break;
      case "-extent": {
        const n = w.map(Number);
        if (n.length === 4 && n.every((x) => Number.isFinite(x)) && n[0] < n[1] && n[2] < n[3] && !d.extent) d.extent = [n[0], n[1], n[2], n[3]];
        else bad();
        break;
      }
      case "-labels":
        if (isLabelsPath(w[0]) && d.labels === null) d.labels = w[0];
        else bad();
        break;
      case "-agents":
        if (w[0] && d.agents === null) d.agents = w[0];
        else bad();
        break;
      case "-tint":
        if (isReader(w[0]) && COLOR.test(w[1] ?? "") && w[2]) d.tints.push({ reporter: w[0], color: w[1].toLowerCase(), label: w[2] });
        else bad();
        break;
      case "-lines":
        if (NAME.test(w[0] ?? "") && COLOR.test(w[1] ?? "") && w[2]) d.lines.push({ variable: w[0], color: w[1].toLowerCase(), label: w[2] });
        else bad();
        break;
      case "-haze":
        if (isReader(w[0]) && COLOR.test(w[1] ?? "") && w[2] && !d.haze) d.haze = { reporter: w[0], color: w[1].toLowerCase(), label: w[2] };
        else bad();
        break;
      case "-show":
        if (NAME.test(w[0] ?? "") && w[1]) d.shows.push({ name: w[0], label: w[1], note: w[2] ?? null });
        else bad();
        break;
      case "-scenario": {
        const value = Number(w[2]);
        if (NAME.test(w[0] ?? "") && ["<", "<=", ">", ">=", "="].includes(w[1]) && Number.isFinite(value) && w[3]) d.scenarios.push({ name: w[0], op: w[1], value, label: w[3] });
        else bad();
        break;
      }
      case "-count":
        if (w[0] && isReader(w[1]) && isReader(w[2])) d.counts.push({ label: w[0], part: w[1], whole: w[2] });
        else bad();
        break;
      case "-network": {
        const n = parseNetwork(w);
        if (n && !d.network) d.network = n;
        else bad();
        break;
      }
      case "-floor": {
        const f = parseFloor(w);
        if (f) { const i = d.floors.findIndex((x) => x.value === f.value); if (i < 0) d.floors.push(f); else d.floors[i] = f; }
        else bad();
        break;
      }
      case "-points": {
        const p = parsePoints(w);
        if (p && !d.points) d.points = p;
        else bad();
        break;
      }
      case "-marker":
        if ((w.length === 3 || w.length === 4) && w[0].trim() && w.slice(1).every(readerName)) d.markers.push({ label: w[0], x: w[1], y: w[2], z: w[3] ?? null });
        else bad();
        break;
      case "-measure":
        if (w.length === 2 && w[1].trim() && readerName(w[0]) && !d.measure) d.measure = { reporter: w[0], label: w[1] };
        else bad();
        break;
      case "-reference":
        if (w[0] && w[1] && w[2] && refWord(w[2])?.kind === "setting" && !d.reference) d.reference = { label: w[0], folder: w[1], scenario: w[2], others: w.slice(3).filter((x) => refWord(x) !== null) };
        else bad();
        break;
      default:
        bad();
    }
  }
  return d;
}

/** A phrase as one word of a hint line: in quotes, with any quote mark inside turned into an apostrophe (the line has no way to hold one). */
const q = (s: string) => `"${s.replace(/"/g, "'")}"`;

const num = (n: number) => String(Number.isInteger(n) ? n : Number(n.toPrecision(12)));

/** The hints the 3D tab reads: the model's own lines, then the hint lines of its included files (read only: `leftover` of a doc made this way
 *  must not be written back to the model's code, and a kind the model has once wins over the file's). */
export function parseHintDocWithIncludes(code: string, includedLines: readonly string[] | undefined): HintDoc {
  return parseHintDoc(includedLines?.length ? code + "\n" + includedLines.join("\n") : code);
}

/** The lines for a document, in a fixed order. A document made from lines gives lines that read back as the same document. */
export function hintLines(d: HintDoc): string[] {
  const out: string[] = [...d.base];
  if (d.look) out.push("; @view3d look=natural");
  if (d.off) out.push("; @view3d off");
  for (const c of d.classes) out.push(`; @view3d-class ${c.variable} ${num(c.value)} ${q(c.label)} ${c.style}`);
  for (const t of d.tints) out.push(`; @view3d-tint ${q(t.reporter)} ${t.color} ${q(t.label)}`);
  for (const l of d.lines) out.push(`; @view3d-lines ${l.variable} ${l.color} ${q(l.label)}`);
  if (d.haze) out.push(`; @view3d-haze ${q(d.haze.reporter)} ${d.haze.color} ${q(d.haze.label)}`);
  if (d.water) {
    const w = d.water;
    const parts = [w.river && `river=${w.river}`, w.above > 0 ? `above=${num(w.above)}` : null, w.canal && `canal=${w.canal}`, w.order && `order=${w.order}`, w.flow && `flow=${w.flow}`, w.names && `names=${w.names}`].filter(Boolean);
    if (parts.length) out.push(`; @view3d-water ${parts.join(" ")}`);
  }
  if (d.riverWhere) out.push(`; @view3d-river ${q(d.riverWhere.reporter)}${d.riverWhere.dir ? ` ${d.riverWhere.dir}` : ""}`);
  if (d.riverLabel) out.push(`; @view3d-label river ${q(d.riverLabel)}`);
  for (const p of d.places) out.push(`; @view3d-place ${num(p.x)} ${num(p.y)} ${q(p.label)}${p.note ? ` ${q(p.note)}` : ""}`);
  for (const c of d.counts) out.push(`; @view3d-count ${q(c.label)} ${q(c.part)} ${q(c.whole)}`);
  if (d.about) out.push(`; @view3d-about ${q(d.about)}`);
  if (d.caption) out.push(`; @view3d-caption ${q(d.caption)}`);
  if (d.agents) out.push(`; @view3d-agents ${q(d.agents)}`);
  if (d.extent) out.push(`; @view3d-extent ${d.extent.map(num).join(" ")}`);
  if (d.labels) out.push(`; @view3d-labels ${d.labels}`);
  for (const s of d.shows) out.push(`; @view3d-show ${s.name} ${q(s.label)}${s.note ? ` ${q(s.note)}` : ""}`);
  if (d.network) {
    const n = d.network;
    const parts = [n.of && `of=${n.of}`, n.floors && `floors=${n.floors}`, n.height && `height=${n.height}`, n.weight && `weight=${n.weight}`, n.size && `size=${n.size}`, n.order && `order=${n.order}`, n.top !== null && `top=${n.top}`].filter(Boolean);
    out.push(parts.length ? `; @view3d-network ${parts.join(" ")}` : "; @view3d-network");
  }
  for (const f of d.floors) out.push(`; @view3d-floor ${/[\s"]/.test(f.value) ? q(f.value) : f.value} ${q(f.label)}${f.color ? ` ${f.color}` : ""}${f.group ? ` ${f.group}` : ""}`);
  if (d.points) {
    const p = d.points;
    out.push(`; @view3d-points x=${p.x} y=${p.y}${p.z ? ` z=${p.z}` : ""}${p.group ? ` group=${p.group}` : ""}${p.label ? ` label=${p.label}` : ""}${p.keep !== null ? ` keep=${p.keep}` : ""}${p.open ? ` open=${p.open}` : ""}`);
  }
  for (const k of d.markers) out.push(`; @view3d-marker ${q(k.label)} ${k.x} ${k.y}${k.z ? ` ${k.z}` : ""}`);
  if (d.measure) out.push(`; @view3d-measure ${d.measure.reporter} ${q(d.measure.label)}`);
  if (d.reference) out.push(`; @view3d-reference ${q(d.reference.label)} ${d.reference.folder} ${[d.reference.scenario, ...d.reference.others].join(" ")}`);
  for (const s of d.scenarios) out.push(`; @view3d-scenario ${s.name} ${s.op} ${num(s.value)} ${q(s.label)}`);
  out.push(...d.leftover);
  return out;
}

/** The code with every hint line taken out: what the compiler sees, and what a panel edit must leave exactly as it was. */
export function stripHints(code: string): string {
  return code.split("\n").filter((l) => !MANAGED.test(l)).join("\n");
}

/**
 * The code with its hint lines replaced by those of `d`. They go where the first hint line was (or at the top when the code has none);
 * every other line is untouched, and the file's line endings are kept.
 */
export function writeHints(code: string, d: HintDoc): string {
  const crlf = code.includes("\r\n");
  const lines = code.split("\n");
  const first = lines.findIndex((l) => MANAGED.test(l));
  const kept = lines.filter((l) => !MANAGED.test(l));
  const at = first < 0 ? 0 : first;
  const block = hintLines(d).map((l) => (crlf ? `${l}\r` : l));
  if (!block.length && first < 0) return code;
  // A code that is empty or has no lines of its own gets the block alone, ending in a line break.
  if (kept.length === 1 && kept[0] === "" && first < 0) return block.join("\n") + "\n";
  return [...kept.slice(0, at), ...block, ...kept.slice(at)].join("\n");
}

/** The distinct values a class variable takes, for the panel's rows: whole numbers in order, up to `limit`; null when it takes more or is not whole numbers. */
export function classValues(grid: ArrayLike<number>, limit = 24): number[] | null {
  const seen = new Set<number>();
  for (let i = 0; i < grid.length; i++) {
    const v = grid[i];
    if (!Number.isFinite(v)) continue;
    if (!Number.isInteger(v)) return null;
    seen.add(v);
    if (seen.size > limit) return null;
  }
  return [...seen].sort((a, b) => a - b);
}
