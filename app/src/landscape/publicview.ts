// The public look of the Landscape tab: a view a stranger can read at once.
// Everything a model says about itself comes from comment lines in its code, in the same way as
// `; @view3d height=... color=...`, so any landscape model can use it and nothing here names a place:
//
//   ; @view3d look=natural
//   ; @view3d-class land-cover 0 "Open desert" ground
//   ; @view3d-class land-cover 1 "Field, dry" #b69a4a
//   ; @view3d-class land-cover 5 "Canal carrying water" water
//   ; @view3d-water river=accum above=0.2 canal=canal order=canal-order flow=canal-flow
//   ; @view3d-river "ifelse-value (member? self river) [1] [0]" west   (the model's own river, in place of the flow-accumulation variable above, and the way it runs)
//   ; @view3d-place 408475 3699946 "S'edav Va'aki (platform mound)"
//   ; @view3d-label river "Salt River"
//   ; @view3d-place 408475 3699946 "S'edav Va'aki (platform mound)" "A platform mound is a raised earthen platform for important buildings."
//   ; @view3d-reference "A usual year" reference/usual-year river-flow seepage field-need   (a recording the model ships, and the settings that must match it)
//   ; @view3d-count "fields watered" "count patches with [land-cover = 3]" "count patches with [land-cover >= 1 and land-cover <= 3]"
//   ; @view3d-about "Irrigated fields along a river. Water runs from the river through canals to the fields."
//   ; @view3d-show river-flow "River flow" "8 is a usual year; 4 or less is a dry one"
//   ; @view3d-scenario river-flow <= 4 "A dry year"
//
// A comment is all NetLogo sees, so these change no number. Pure logic: runs under node's test runner.

import { isNoData } from "./logic";
import { isLabelsPath } from "../map/featurelabels";

export type Rgb = [number, number, number];

/** What one value of a class variable looks like: left as the ground, drawn as water, or in a color. */
export interface ClassDef { value: number; label: string; kind: "ground" | "water" | "color"; color: Rgb | null }

export interface WaterMeta {
  /** A patch variable that is high where the river is (flow accumulation, or 1 on river patches). */
  river: string | null;
  /** The share of the variable's largest value from which a patch counts as river (0 when any non-zero value does). */
  above: number;
  /** The canal's number on a canal patch (0 elsewhere), its place along the canal from the head gate, and the water passing. */
  canal: string | null; order: string | null; flow: string | null;
  /** A global that is the list of the canals' names, in the order of their numbers from 1. */
  names: string | null;
}

export interface PublicMeta {
  /** Whether the model asks for the natural look from the start. */
  natural: boolean;
  /** `edges=sharp`: kinds of land end at a line (parcels, fields) instead of fading into one another. */
  sharp: boolean;
  /** `relief=N`: how many times taller than true the land is drawn (the view says so); null for the view's own gentle scale. */
  relief: number | null;
  /** Lines drawn where a patch variable changes from one patch to the next (survey sections, say), in a color and with a name for the key. */
  lines: { variable: string; color: Rgb; label: string }[];
  /** Class names and colors, by the patch variable they describe (lower case). */
  classes: Map<string, ClassDef[]>;
  water: WaterMeta | null;
  /** Named places in the world's coordinates. */
  places: { x: number; y: number; label: string; /** A line shown when the name is hovered or tapped. */ note: string | null }[];
  /** Counts to show under the title as "X of Y label": two NetLogo reporters (read only) and the words. */
  counts: { label: string; part: string; whole: string }[];
  /** A name for the river. */
  riverLabel: string | null;
  /** A recording of a run the model ships (`logos landscape export --recording`), its folder from the model's own, the setting that names the scenario and the other settings it must match. */
  reference: { label: string; folder: string; scenario: string; others: string[]; /** The scenario setting's name, and whether the line gives its value itself (`soil-conservation?=true`). */ scenarioName: string; scenarioFixed: boolean; /** The other settings that must match: those that are plain names (a `name=value` is part of what the recording is). */ compare: string[]; /** Whether the line has more than names (values, steps, a seed): the panel then leaves it to the model's own line. */ extended: boolean } | null;
  /** A reporter, run for every patch, that is above 0 on the patches the model counts as river; it replaces the water hint's `river` variable. */
  riverWhere: string | null;
  /** The way the river runs (a unit vector in patch units, x east and y south), when the model says: its ripples drift that way. */
  riverFlow: [number, number] | null;
  /** A sentence or two in plain words about what the picture shows. */
  about: string | null;
  /** Plain words for the line under the picture about what is real and what is not (the ground's age, what is drawn to fit). */
  caption: string | null;
  /** Where the world lies when the model sets no GIS envelope (`; @view3d-extent minx maxx miny maxy`), in its places' units. */
  extent?: [number, number, number, number] | null;
  /** The model's file of names for its map (`; @view3d-labels data/feature-labels.csv`), relative to its folder; see docs/feature-labels.md. */
  labels?: string | null;
  /** A name for the turtles' symbol in the key ("A farm family"), when the model has turtles worth a row. */
  agents: string | null;
  /** Globals (sliders, say) whose current values are shown under the title, so a picture says which setting it is. */
  shows: { name: string; label: string; note: string | null }[];
  /** Names for the settings, the first that fits: `<`, `<=`, `>`, `>=` or `=` a number, then the name. */
  scenarios: { name: string; op: string; value: number; label: string }[];
  /** Soil or ground that changes by degrees: a reporter, run for every patch, that gives 0 to 1, how far the patch is pulled toward a color (worn soil toward pale sand). */
  tints: { reporter: string; color: Rgb; label: string }[];
  /** Something in the air over the whole picture: a reporter that gives one number from 0 to 1 (the dust of a storm month), the color it turns the picture toward, and a name for it. */
  haze: { reporter: string; color: Rgb; label: string } | null;
}

const hex = (s: string): Rgb | null => {
  const m = /^#([0-9a-f]{6})$/i.exec(s);
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};

/** Whether a hint's NetLogo text is a reporter that only reads: no commands, and no way to end the expression and start another. */
export function isReader(text: string | undefined): text is string {
  if (!text || !text.trim() || /[;\n]/.test(text)) return false;
  return !/\b(ask|set|create|crt|die|clear|setup|go|move|hatch|sprout|fd|forward|bk|rt|lt|tick|reset|import|export|file|user|run|runresult|let|carefully|every|loop|while|repeat|stop|report|to|end)\b/i.test(text);
}

/** "12 of 40 fields watered" from the two numbers a model's reporters gave, or null when either is not a plain count. */
export function countText(label: string, part: string, whole: string): string | null {
  const a = Number(part), b = Number(whole);
  if (!Number.isFinite(a) || !Number.isFinite(b) || a < 0 || b < 0) return null;
  return `${Math.round(a).toLocaleString("en-US")} of ${Math.round(b).toLocaleString("en-US")} ${label}`;
}

/** A direction named by a compass word (north, northeast, ... west) or in degrees clockwise from north, as a unit vector in patch units (x east, y south); null for anything else. */
export function compassVector(word: string | undefined): [number, number] | null {
  if (!word) return null;
  const names: Record<string, number> = { north: 0, northeast: 45, east: 90, southeast: 135, south: 180, southwest: 225, west: 270, northwest: 315 };
  const deg = word.toLowerCase() in names ? names[word.toLowerCase()] : /^-?\d+(\.\d+)?$/.test(word) ? Number(word) : NaN;
  if (!Number.isFinite(deg)) return null;
  const a = (deg * Math.PI) / 180;
  return [Math.round(Math.sin(a) * 1e9) / 1e9 || 0, Math.round(-Math.cos(a) * 1e9) / 1e9 || 0];
}

/** Splits the rest of a hint line into words, keeping a quoted phrase whole. */
/** One word of a reference line after the folder: a setting, a setting with the value the recording sets, or how long (`steps:120`) and from what seed (`seed:1935`). */
export type RefWord = { kind: "setting"; name: string; fixed: number | boolean | null } | { kind: "steps"; n: number } | { kind: "seed"; n: number };

const SETTING_NAME = /^[a-z0-9_?!*<>=-]+$/i;

export function refWord(w: string): RefWord | null {
  let m = /^steps:(\d+)$/.exec(w);
  if (m) return Number(m[1]) >= 1 && Number(m[1]) <= 100000 ? { kind: "steps", n: Number(m[1]) } : null;
  m = /^seed:(-?\d+)$/.exec(w);
  if (m) return { kind: "seed", n: Number(m[1]) };
  const i = w.lastIndexOf("=");
  if (i > 0 && SETTING_NAME.test(w.slice(0, i))) {
    const v = w.slice(i + 1);
    if (v === "true" || v === "false") return { kind: "setting", name: w.slice(0, i), fixed: v === "true" };
    if (v !== "" && Number.isFinite(Number(v))) return { kind: "setting", name: w.slice(0, i), fixed: Number(v) };
  }
  return SETTING_NAME.test(w) ? { kind: "setting", name: w, fixed: null } : null;
}

/** A setting's value as a number: a switch's true is 1 and false 0, so a recording and the live model compare the same way. NaN when it is neither. */
export function settingNumber(text: string): number {
  const t = text.trim();
  return t === "true" ? 1 : t === "false" ? 0 : t === "" ? NaN : Number(t);
}

export function words(rest: string): string[] {
  const out: string[] = [];
  const re = /"([^"]*)"|(\S+)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(rest))) out.push(m[1] !== undefined ? m[1] : m[2]);
  return out;
}

/** Reads the public-view hints out of a model's code. A variable that is not one of the model's patch variables is passed over. */
export function parsePublicMeta(code: string, names: readonly string[]): PublicMeta {
  const meta: PublicMeta = { natural: false, sharp: false, relief: null, lines: [], classes: new Map(), water: null, places: [], counts: [], riverLabel: null, riverWhere: null, riverFlow: null, reference: null, about: null, caption: null, agents: null, shows: [], scenarios: [], tints: [], haze: null };
  const find = (v: string | undefined) => names.find((n) => n.toLowerCase() === (v ?? "").toLowerCase()) ?? null;
  for (const line of code.split("\n")) {
    const t = line.trimStart();
    if (!t.startsWith(";")) continue;
    const rest = t.replace(/^;+\s*/, "");
    const tag = /^@(?:logos:)?view3d(-[a-z]+)?(?=\s|$)/.exec(rest);
    if (!tag) continue;
    const args = rest.slice(tag[0].length).trim();
    const w = words(args);
    switch (tag[1] ?? "") {
      case "":
        if (w.some((x) => x.toLowerCase() === "look=natural")) meta.natural = true;
        if (w.some((x) => x.toLowerCase() === "edges=sharp")) meta.sharp = true;
        for (const x of w) {
          const m = /^relief=(\d+(?:\.\d+)?)$/i.exec(x);
          if (m && Number(m[1]) > 0 && Number(m[1]) <= 1000) meta.relief = Number(m[1]);
        }
        break;
      case "-lines": {
        const v = find(w[0]);
        const color = hex(w[1] ?? "");
        if (v && color && w[2]) meta.lines.push({ variable: v, color, label: w[2] });
        break;
      }
      case "-class": {
        const v = find(w[0]);
        const value = Number(w[1]);
        if (!v || !Number.isFinite(value) || w[2] === undefined) break;
        const style = (w[3] ?? "ground").toLowerCase();
        const def: ClassDef = style === "water" ? { value, label: w[2], kind: "water", color: null }
          : style === "ground" ? { value, label: w[2], kind: "ground", color: null }
          : { value, label: w[2], kind: "color", color: hex(style) };
        if (def.kind === "color" && !def.color) break;
        const key = v.toLowerCase();
        meta.classes.set(key, [...(meta.classes.get(key) ?? []).filter((c) => c.value !== value), def].sort((a, b) => a.value - b.value));
        break;
      }
      case "-water": {
        const kv = new Map(w.map((x) => x.split("=", 2) as [string, string]));
        const above = Number(kv.get("above") ?? 0);
        meta.water = {
          river: find(kv.get("river")), above: Number.isFinite(above) && above > 0 && above < 1 ? above : 0,
          canal: find(kv.get("canal")), order: find(kv.get("order")), flow: find(kv.get("flow")),
          names: /^[a-z0-9_?!*<>=-]+$/i.test(kv.get("names") ?? "") ? kv.get("names")! : null,
        };
        break;
      }
      case "-place": {
        const x = Number(w[0]), y = Number(w[1]);
        if (Number.isFinite(x) && Number.isFinite(y) && w[2]) meta.places.push({ x, y, label: w[2], note: w[3] ?? null });
        break;
      }
      case "-label":
        if ((w[0] ?? "").toLowerCase() === "river" && w[1]) meta.riverLabel = w[1];
        break;
      case "-reference":
        if (w[0] && w[1] && w[2] && refWord(w[2])?.kind === "setting") {
          const others = w.slice(3).filter((x) => refWord(x) !== null);
          const first = refWord(w[2]) as Extract<RefWord, { kind: "setting" }>;
          const parsed = others.map(refWord);
          meta.reference = {
            label: w[0], folder: w[1], scenario: w[2], others,
            scenarioName: first.name, scenarioFixed: first.fixed !== null,
            compare: parsed.flatMap((r) => (r && r.kind === "setting" && r.fixed === null ? [r.name] : [])),
            extended: first.fixed !== null || parsed.some((r) => r && (r.kind !== "setting" || r.fixed !== null)),
          };
        }
        break;
      case "-river":
        if (isReader(w[0])) { meta.riverWhere = w[0]; meta.riverFlow = compassVector(w[1]); }
        break;
      case "-count":
        if (w[0] && isReader(w[1]) && isReader(w[2])) meta.counts.push({ label: w[0], part: w[1], whole: w[2] });
        break;
      case "-about":
        if (w[0]) meta.about = w[0];
        break;
      case "-caption":
        if (w[0]) meta.caption = w[0];
        break;
      case "-extent": {
        const n = w.map(Number);
        if (n.length === 4 && n.every((x) => Number.isFinite(x)) && n[0] < n[1] && n[2] < n[3]) meta.extent = [n[0], n[1], n[2], n[3]];
        break;
      }
      case "-labels":
        if (isLabelsPath(w[0])) meta.labels = w[0];
        break;
      case "-agents":
        if (w[0]) meta.agents = w[0];
        break;
      case "-show":
        if (/^[a-z0-9_?!*<>=-]+$/i.test(w[0] ?? "") && w[1]) meta.shows.push({ name: w[0], label: w[1], note: w[2] ?? null });
        break;
      case "-tint": {
        const color = hex(w[1] ?? "");
        if (isReader(w[0]) && color && w[2]) meta.tints.push({ reporter: w[0], color, label: w[2] });
        break;
      }
      case "-haze": {
        const color = hex(w[1] ?? "");
        if (isReader(w[0]) && color && w[2]) meta.haze = { reporter: w[0], color, label: w[2] };
        break;
      }
      case "-scenario": {
        const value = Number(w[2]);
        if (/^[a-z0-9_?!*<>=-]+$/i.test(w[0] ?? "") && ["<", "<=", ">", ">=", "="].includes(w[1]) && Number.isFinite(value) && w[3]) meta.scenarios.push({ name: w[0], op: w[1], value, label: w[3] });
        break;
      }
    }
  }
  return meta;
}

/** The settings among `names` whose value now is not the value the recording was made with (numbers; a switch is 1 or 0; a setting the recording lacks counts as different). */
export function settingsDiffer(recorded: Readonly<Record<string, number>>, now: ReadonlyMap<string, number>, names: readonly string[]): string[] {
  return names.filter((n) => {
    const a = recorded[n], b = now.get(n);
    return a === undefined || b === undefined || Math.abs(a - b) > 1e-9 * Math.max(1, Math.abs(a));
  });
}

/** What to say under a recording when other settings differ from the ones it was made with, or null when none do. */
export function referenceNote(differ: readonly string[]): string | null {
  if (!differ.length) return null;
  return `Other settings (${differ.join(", ")}) are not what this recording was made with, so it is only roughly comparable.`;
}

/** The model's name for the setting it is at now ("A dry year"), or null when it names none that fits. `values` are the settings' current numbers by name. */
export function scenarioOf(scenarios: readonly PublicMeta["scenarios"][number][], values: ReadonlyMap<string, number>): string | null {
  for (const s of scenarios) {
    const v = values.get(s.name);
    if (v === undefined || !Number.isFinite(v)) continue;
    const ok = s.op === "<" ? v < s.value : s.op === "<=" ? v <= s.value : s.op === ">" ? v > s.value : s.op === ">=" ? v >= s.value : Math.abs(v - s.value) < 1e-9;
    if (ok) return s.label;
  }
  return null;
}

/** The first whole sentences of a model's own words that fit in `max` characters (the first one always), and the rest, or null when it all fits. */
export function aboutShort(text: string, max = 190): { short: string; rest: string | null } {
  const sentences = text.match(/[^.!?]+[.!?]+(\s+|$)|[^.!?]+$/g) ?? [text];
  let short = "";
  let used = 0;
  for (const s of sentences) {
    if (used > 0 && (short + s).trim().length > max) break;
    short += s;
    used++;
  }
  const rest = sentences.slice(used).join("").trim();
  return { short: short.trim(), rest: rest ? rest : null };
}

/** The legend a model's own class names make: one entry for each class it named, or none when it named none. */
export function classLegend(defs: readonly ClassDef[] | undefined, ground: Rgb, water: Rgb): { label: string; color: Rgb }[] {
  return (defs ?? []).map((d) => ({ label: d.label, color: d.kind === "ground" ? ground : d.kind === "water" ? water : d.color! }));
}

// ---- the ground -------------------------------------------------------------------------------

export const GROUND_LOW: Rgb = [233, 214, 172];
export const GROUND_HIGH: Rgb = [196, 166, 118];
export const WATER_COLOR: Rgb = [46, 120, 196];
export const WATER_PALE: Rgb = [128, 184, 226];

/** The tan of the ground at a height between the terrain's low and high (the highest ground is a little darker). */
export function groundColor(z: number, lo: number, hi: number): Rgb {
  const t = hi > lo ? Math.min(1, Math.max(0, (z - lo) / (hi - lo))) : 0;
  return [0, 1, 2].map((k) => Math.round(GROUND_LOW[k] + (GROUND_HIGH[k] - GROUND_LOW[k]) * t)) as Rgb;
}

/** The value below which a share `p` (0 to 1) of the data lies. */
export function quantile(values: Float32Array, p: number): number | null {
  const v: number[] = [];
  for (let i = 0; i < values.length; i++) if (!isNoData(values[i])) v.push(values[i]);
  if (!v.length) return null;
  v.sort((a, b) => a - b);
  return v[Math.min(v.length - 1, Math.max(0, Math.round(p * (v.length - 1))))];
}

/**
 * The heights for drawing: a few steep buttes no longer stretch the scale into needles (anything above the 97th
 * percentile is squeezed to a third of its excess), and `smooth` removes lone straight cuts (0 none, 1 light, 2 strong:
 * a 3 by 3 median, once or twice, then a gentle blur). Only the picture changes: the model's heights are as they were.
 */
export function displayHeights(heights: Float32Array, w: number, h: number, smooth: 0 | 1 | 2): Float32Array {
  let out: Float32Array = Float32Array.from(heights);
  const q = quantile(heights, 0.97);
  if (q !== null) for (let i = 0; i < out.length; i++) if (!isNoData(out[i]) && out[i] > q) out[i] = q + (out[i] - q) / 3;
  for (let pass = 0; pass < smooth; pass++) out = median3(out, w, h);
  if (smooth > 0) out = blur(out, w, h, smooth === 2 ? 2 : 1);
  return out;
}

function median3(a: Float32Array, w: number, h: number): Float32Array {
  const o: Float32Array = Float32Array.from(a);
  const win: number[] = [];
  for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
    if (isNoData(a[j * w + i])) continue;
    win.length = 0;
    for (let dj = -1; dj <= 1; dj++) for (let di = -1; di <= 1; di++) {
      const x = i + di, y = j + dj;
      if (x < 0 || y < 0 || x >= w || y >= h) continue;
      const v = a[y * w + x];
      if (!isNoData(v)) win.push(v);
    }
    win.sort((p, q) => p - q);
    o[j * w + i] = win[win.length >> 1];
  }
  return o;
}

function blur(a: Float32Array, w: number, h: number, times: number): Float32Array {
  let cur: Float32Array = a;
  for (let n = 0; n < times; n++) {
    const o: Float32Array = Float32Array.from(cur);
    for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
      if (isNoData(cur[j * w + i])) continue;
      let s = 0, c = 0;
      for (let dj = -1; dj <= 1; dj++) for (let di = -1; di <= 1; di++) {
        const x = i + di, y = j + dj;
        if (x < 0 || y < 0 || x >= w || y >= h) continue;
        const v = cur[y * w + x];
        if (isNoData(v)) continue;
        const wt = (di === 0 ? 2 : 1) * (dj === 0 ? 2 : 1);
        s += v * wt; c += wt;
      }
      o[j * w + i] = s / c;
    }
    cur = o;
  }
  return cur;
}

// ---- the picture --------------------------------------------------------------------------------

/** A value between patch centers, read between the four around it (clamped at the edges); NaN when one has no data. */
export function bilinear(a: Float32Array, w: number, h: number, px: number, py: number): number {
  const x = Math.min(w - 1, Math.max(0, px)), y = Math.min(h - 1, Math.max(0, py));
  const x0 = Math.floor(x), y0 = Math.floor(y), x1 = Math.min(w - 1, x0 + 1), y1 = Math.min(h - 1, y0 + 1);
  const p = a[y0 * w + x0], q = a[y0 * w + x1], r = a[y1 * w + x0], s = a[y1 * w + x1];
  if (isNoData(p) || isNoData(q) || isNoData(r) || isNoData(s)) return NaN;
  const tx = x - x0, ty = y - y0;
  return (p * (1 - tx) + q * tx) * (1 - ty) + (r * (1 - tx) + s * tx) * ty;
}

const smooth01 = (a: number, b: number, v: number) => { const t = Math.min(1, Math.max(0, (v - a) / (b - a))); return t * t * (3 - 2 * t); };

/**
 * How much a patch is river, 0 to 1. What the model counts as river (from `above` of the variable's largest value) is drawn strong and
 * gets stronger with more water; weaker flows below that are faint threads, so a modern ditch is not mistaken for the river's main stream.
 */
export function riverness(values: Float32Array, above: number): Float32Array {
  let max = 0;
  for (let i = 0; i < values.length; i++) if (!isNoData(values[i]) && values[i] > max) max = values[i];
  const out = new Float32Array(values.length);
  if (!(max > 0)) return out;
  for (let i = 0; i < values.length; i++) {
    const v = values[i];
    if (isNoData(v) || v <= 0) continue;
    const share = v / max;
    out[i] = above <= 0 ? 1 : share >= above ? 0.65 + 0.35 * Math.sqrt(smooth01(above, 1, share)) : 0.12 * smooth01(above * 0.5, above, share);
  }
  return out;
}

/**
 * A river is wider than the line of patches that finds it: each strong river patch spreads to its neighbors, two patches out
 * for the strongest and one for the rest, a little weaker with each step, so the band reads as a river on the screen.
 * Faint threads are left as they are.
 */
export function widenRiver(r: Float32Array, w: number, h: number): Float32Array {
  const out = Float32Array.from(r);
  for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
    const s = r[j * w + i];
    if (!(s >= 0.65)) continue;
    const reach = s >= 0.85 ? 2 : 1;
    for (let dj = -reach; dj <= reach; dj++) for (let di = -reach; di <= reach; di++) {
      const x = i + di, y = j + dj;
      if (x < 0 || y < 0 || x >= w || y >= h) continue;
      const v = s * (1 - 0.14 * Math.hypot(di, dj));
      if (v > out[y * w + x]) out[y * w + x] = v;
    }
  }
  return out;
}

export interface NaturalInput {
  /** The heights for drawing and the grid's size in patches. */
  heights: Float32Array; w: number; h: number;
  /** Texels along a patch's side. */
  k: number;
  /** The class variable's values and the model's names for them (nothing: the ground alone). */
  classValues: Float32Array | null; classes: readonly ClassDef[];
  /** How much of each patch is river, 0 to 1 (see `riverness`). */
  river: Float32Array | null;
  /** How far each patch is pulled toward a color, 0 to 1 (worn soil toward pale sand), one grid for each tint. */
  tints?: { values: Float32Array; color: Rgb }[];
  /** How thick the haze over the whole picture is, 0 to 1, and its color. */
  haze?: { amount: number; color: Rgb } | null;
  /** Kinds of land end at a line rather than fading. */
  sharp?: boolean;
  /** Lines where a variable's value changes from one patch to the next, one grid for each. */
  lines?: { values: Float32Array; color: Rgb }[];
}

/**
 * The terrain's picture: tan ground tinted by height, classes painted over it with soft edges, and the river in blue.
 * One texel in k by k for each patch, read smoothly between patch centers so no patch shows as a square.
 */
export function naturalImage(inp: NaturalInput): { w: number; h: number; rgba: Uint8ClampedArray } {
  const { heights, w, h, k } = inp;
  const W = w * k, H = h * k;
  const rgba = new Uint8ClampedArray(W * H * 4);
  const lo = quantile(heights, 0.03) ?? 0, hi = quantile(heights, 0.97) ?? 1;
  const painted = inp.classes.filter((c) => c.kind !== "ground");
  const raw = painted.map((c) => {
    const m = new Float32Array(w * h);
    if (inp.classValues) for (let i = 0; i < m.length; i++) m[i] = inp.classValues[i] === c.value ? 1 : 0;
    return m;
  });
  // Where the classes cover the ground (rounded corners, so a field does not show its patches as squares) and, wider, how much of each
  // is near: watered fields fade into dry ones over a few patches instead of ending at a line.
  const cover = new Float32Array(w * h);
  for (const m of raw) for (let i = 0; i < m.length; i++) cover[i] = Math.min(1, cover[i] + m[i]);
  const covered = blur(cover, w, h, 1);
  const near = raw.map((m) => blur(m, w, h, 2));
  const colors = painted.map((c) => (c.kind === "water" ? WATER_COLOR : c.color!));
  const colorOfValue = new Map<number, Rgb>();
  for (const c of painted) colorOfValue.set(c.value, c.kind === "water" ? WATER_COLOR : c.color!);
  for (let y = 0; y < H; y++) {
    const py = (y + 0.5) / k - 0.5;
    for (let x = 0; x < W; x++) {
      const px = (x + 0.5) / k - 0.5;
      const z = bilinear(heights, w, h, px, py);
      const c: number[] = Number.isNaN(z) ? [200, 200, 200] : groundColor(z, lo, hi);
      if (painted.length && inp.sharp) {
        // Kinds of land end at the patch's edge (a parcel is a rectangle); the ground between shows through where a kind is left as ground.
        const ix = Math.min(w - 1, Math.max(0, Math.round(px))), iy = Math.min(h - 1, Math.max(0, Math.round(py)));
        const col = inp.classValues ? colorOfValue.get(inp.classValues[iy * w + ix]) : undefined;
        if (col) for (let q = 0; q < 3; q++) c[q] = c[q] * 0.1 + col[q] * 0.9;
      } else if (painted.length) {
        const a = smooth01(0.14, 0.4, bilinear(covered, w, h, px, py));
        if (a > 0) {
          let tot = 0;
          const mix = [0, 0, 0];
          painted.forEach((_, n) => {
            const wt = bilinear(near[n], w, h, px, py);
            if (!(wt > 0)) return;
            tot += wt;
            for (let q = 0; q < 3; q++) mix[q] += wt * colors[n][q];
          });
          if (tot > 1e-6) for (let q = 0; q < 3; q++) c[q] = c[q] * (1 - 0.88 * a) + (mix[q] / tot) * 0.88 * a;
        }
      }
      if (inp.tints) {
        const nx = Math.min(w - 1, Math.max(0, Math.round(px))), ny = Math.min(h - 1, Math.max(0, Math.round(py)));
        for (const t of inp.tints) {
          // With sharp edges a patch is pulled toward its color as a whole, like the parcels it lies on.
          const v = inp.sharp ? t.values[ny * w + nx] : bilinear(t.values, w, h, px, py);
          if (!(v > 0)) continue;
          const a = Math.min(1, v) * (inp.sharp ? 0.95 : 0.8);
          for (let q = 0; q < 3; q++) c[q] = c[q] * (1 - a) + t.color[q] * a;
        }
      }
      if (inp.lines && inp.lines.length) {
        const gx = x / k, gy = y / k; // the texel's place among the patches (patch i spans i to i + 1)
        const ix = Math.min(w - 1, Math.floor(gx)), iy = Math.min(h - 1, Math.floor(gy));
        const fx = gx - ix, fy = gy - iy, half = 0.5 / k * 1.1;
        for (const ln of inp.lines) {
          const v = ln.values, here = v[iy * w + ix];
          const west = ix > 0 && fx < half && v[iy * w + ix - 1] !== here;
          const east = ix < w - 1 && fx > 1 - half && v[iy * w + ix + 1] !== here;
          const north = iy > 0 && fy < half && v[(iy - 1) * w + ix] !== here;
          const south = iy < h - 1 && fy > 1 - half && v[(iy + 1) * w + ix] !== here;
          if (west || east || north || south) for (let q = 0; q < 3; q++) c[q] = c[q] * 0.55 + ln.color[q] * 0.45;
        }
      }
      if (inp.river) {
        const r = bilinear(inp.river, w, h, px, py);
        if (r > 0.02) {
          const a = Math.min(1, r) * 0.92;
          const col = [0, 1, 2].map((q) => WATER_PALE[q] + (WATER_COLOR[q] - WATER_PALE[q]) * Math.min(1, r));
          for (let q = 0; q < 3; q++) c[q] = c[q] * (1 - a) + col[q] * a;
        }
      }
      if (inp.haze && inp.haze.amount > 0) {
        const a = Math.min(1, inp.haze.amount) * 0.3;
        for (let q = 0; q < 3; q++) c[q] = c[q] * (1 - a) + inp.haze.color[q] * a;
      }
      const o = (y * W + x) * 4;
      rgba[o] = c[0]; rgba[o + 1] = c[1]; rgba[o + 2] = c[2]; rgba[o + 3] = 255;
    }
  }
  return { w: W, h: H, rgba };
}

// ---- the honest caption ------------------------------------------------------------------------

/** What `landscape_world_info` reports about a landscape model's world (its logos.toml). */
export interface WorldInfo {
  name: string | null; eraLabel: string | null;
  layers: { name: string; kind: string; basis: string | null; confidence: number | null; description: string | null }[];
}

const cap = (t: string) => t.charAt(0).toUpperCase() + t.slice(1);

/** How sure a layer's maker is, in words (a number from 0 to 1 means nothing to most people). */
export function confidenceWords(c: number | null): string {
  if (c === null) return "not certain";
  return c < 0.34 ? "a rough estimate, not certain" : c < 0.67 ? "a fair estimate" : "a good estimate";
}

/** One sentence per layer that is not the real thing, in plain words, for the line under the view. */
export function honestyCaption(info: WorldInfo | null, opts: { riverFromGround?: boolean; relief?: number | null; own?: string | null } = {}): string | null {
  if (!info) return null;
  const parts: string[] = [];
  const standInGround = info.layers.some((l) => l.kind === "relief" && l.basis === "stand-in");
  for (const l of info.layers) {
    const stand = l.basis === "stand-in", rec = l.basis === "reconstructed";
    if (l.kind === "relief" && stand) parts.push(`The land is today's ground${info.eraLabel ? `, used as a stand-in for ${info.eraLabel}` : ""}, so modern roads and ditches show on it`);
    else if (l.kind === "relief" && rec) parts.push("The land is a reconstruction");
    else if (stand) parts.push(`${cap(l.name)}: a stand-in (${confidenceWords(l.confidence)})`);
    else if (rec) parts.push(`${cap(l.name)}: reconstructed (${confidenceWords(l.confidence)})`);
  }
  // A river worked out from the ground follows whatever channels the ground has, today's ditches and canals included.
  if (opts.riverFromGround && standInGround) parts.push("The river is worked out from the ground, so it also follows modern channels and ditches");
  // What the model says in its own words, then how tall the land is drawn when that is not true to scale.
  if (opts.own) parts.push(opts.own.replace(/[.\s]+$/, ""));
  if (opts.relief && opts.relief > 1) parts.push(`The land is drawn ${Number.isInteger(opts.relief) ? opts.relief : opts.relief.toFixed(1)} times taller than it is, so gentle slopes show`);
  return parts.length ? parts.join(". ") + "." : null;
}

/** The first lines of a layer dictionary's description, for the caption when a model gives no plainer words. */
export function titleOf(info: WorldInfo | null): string | null {
  if (!info?.name) return null;
  return info.name;
}

/** The strings in a NetLogo list as it prints (`["a" "b c"]`), for a global that holds names. */
export function listOfStrings(text: string): string[] {
  const out: string[] = [];
  const re = /"((?:[^"\\]|\\.)*)"/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) out.push(m[1].replace(/\\(.)/g, "$1"));
  return out;
}

/**
 * The patch where the river's name goes: a cell the model counts as river (0.65 or more), among the strongest, nearest the middle of those
 * and at least `clear` patches from every point in `avoid` (the canals), so the name is not read as a canal's. Nothing when there is no river.
 */
export function riverLabelSpot(river: Float32Array, w: number, avoid: readonly [number, number][] = [], clear = 3): [number, number] | null {
  let top = 0;
  for (let i = 0; i < river.length; i++) if (river[i] > top) top = river[i];
  if (!(top >= 0.65)) return null;
  const pick = (cells: number[]): [number, number] | null => {
    if (!cells.length) return null;
    let sx = 0, sy = 0;
    for (const i of cells) { sx += i % w; sy += Math.floor(i / w); }
    const cx = sx / cells.length, cy = sy / cells.length;
    let best = cells[0], bd = Infinity;
    for (const i of cells) {
      const d = Math.hypot((i % w) - cx, Math.floor(i / w) - cy);
      if (d < bd) { bd = d; best = i; }
    }
    return [best % w, Math.floor(best / w)];
  };
  const tiers = [0.95, 0.85, 0.7, 0].map((share) => Math.max(0.65, top * share));
  for (const min of tiers) {
    const free: number[] = [];
    for (let i = 0; i < river.length; i++) {
      if (!(river[i] >= min)) continue;
      const x = i % w, y = Math.floor(i / w);
      if (avoid.every(([ax, ay]) => Math.hypot(ax - x, ay - y) >= clear)) free.push(i);
    }
    const spot = pick(free);
    if (spot) return spot;
  }
  // Every river cell is beside a canal: the name goes with the strongest.
  const strongest: number[] = [];
  for (let i = 0; i < river.length; i++) if (river[i] >= top * 0.95) strongest.push(i);
  return pick(strongest);
}
