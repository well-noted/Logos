// The 3D landscape view's data work: reading the host's patch
// grids, choosing the heights and colors, how much detail to draw, and the history of grids the
// slider scrubs. Nothing here touches WebGL, so it runs under node's test runner.

import type { LinkInput, LinkMarks } from "./links";

/** One reply of the host's `model_patch_grid`: a column of values per requested reporter. */
export interface PatchGrid {
  ticks: number | null;
  /** The number of patches in each column. */
  n: number;
  /** Per column, why it could not be read, or null. */
  errors: (string | null)[];
  columns: Float32Array[];
}

/** Reads the bytes `landscape::encode` (crates/logos-app/src/landscape.rs) writes. */
export function decodeGrid(buf: ArrayBuffer): PatchGrid {
  const v = new DataView(buf);
  const descLen = v.getUint32(0, true), count = v.getUint32(4, true), n = v.getUint32(8, true);
  const desc = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 12, descLen))) as { ticks: number | null; errors: (string | null)[] };
  const columns: Float32Array[] = [];
  const at = 12 + descLen;
  for (let c = 0; c < count; c++) {
    // Copy: the column's offset is a multiple of 4 here, but a copy keeps each column on its own buffer.
    columns.push(new Float32Array(buf.slice(at + c * n * 4, at + (c + 1) * n * 4)));
  }
  return { ticks: desc.ticks, n, errors: desc.errors, columns };
}

/** Values that mean "no data": NaN, and the -9999 sentinel GIS rasters use. */
export const isNoData = (v: number) => !(v > -9998.5);

// ---- which variables to offer ----------------------------------------------------------------

/** The height that is the same everywhere, as the expression the host reads for it. */
export const FLAT = "0";

/**
 * The height and color the view chooses by itself from the model's own patch variables. `unfit` names variables found to
 * hold something other than numbers (see `unfitReporter`): they are passed over. With none left the ground is flat and
 * shows the patches' own colors.
 */
export function automaticChoice(own: readonly string[], unfit: ReadonlySet<string>): { height: string; color: string } {
  const fit = own.filter((n) => !unfit.has(n));
  const height = defaultHeightVariable(fit) ?? fit[0] ?? FLAT;
  return { height, color: defaultColorVariable(fit, defaultHeightVariable(fit)) };
}

/**
 * Asks whether a patch variable can't be drawn as a number: some patch holds a list (an RGB color, say), or no patch
 * holds a number. A variable with numbers in some patches and nothing in others is fine; those patches have no data.
 */
export const unfitReporter = (name: string): string =>
  `(any? patches with [ is-list? ${name} ]) or (not any? patches with [ is-number? ${name} ])`;

/** How many patches have no value to draw. */
export function countNoData(values: Float32Array): number {
  let n = 0;
  for (let i = 0; i < values.length; i++) if (isNoData(values[i])) n++;
  return n;
}

/** The patch variable to start with as the height: a name that usually means elevation. */
export function defaultHeightVariable(names: readonly string[]): string | null {
  for (const want of ["elevation", "elev", "altitude", "height", "z", "dem", "terrain"]) {
    const hit = names.find((n) => n.toLowerCase() === want);
    if (hit) return hit;
  }
  const part = names.find((n) => /elev|altitude|height|dem/i.test(n));
  return part ?? null;
}

/** The patch variable to start with as the color: land cover or the like, else the first other one. */
export function defaultColorVariable(names: readonly string[], height: string | null): string {
  for (const re of [/land.?cover|landuse|land.?use|cover|class|veg/i, /./]) {
    const hit = names.find((n) => n !== height && re.test(n));
    if (hit) return hit;
  }
  return "pcolor";
}

/**
 * The first height and color a model's code asks the 3D view for, with a comment line
 * `; @view3d height=<patch variable> color=<patch variable>` (`@logos:view3d` is the older spelling, still read) (either part may be left
 * out; the first such line counts). A name that is not one of the model's patch variables is
 * passed over, so the view falls back on its own choice. NetLogo keeps the line as a comment.
 */
export function declaredView3d(code: string, names: readonly string[]): { height: string | null; color: string | null } {
  const TAGS = ["@view3d", "@logos:view3d"];
  const out: { height: string | null; color: string | null } = { height: null, color: null };
  for (const line of code.split("\n")) {
    const t = line.trimStart();
    if (!t.startsWith(";")) continue;
    const rest = t.replace(/^;+\s*/, "");
    const TAG = TAGS.find((x) => rest.startsWith(x) && /^\s/.test(rest.slice(x.length)));
    if (!TAG) continue;
    for (const part of rest.slice(TAG.length).trim().split(/\s+/)) {
      const [key, value] = part.split("=", 2);
      const name = names.find((n) => n.toLowerCase() === (value ?? "").toLowerCase()) ?? null;
      if (key === "height") out.height = name;
      else if (key === "color") out.color = name;
    }
    return out;
  }
  return out;
}

/** The reporters a model offers for patches: its own variables, then the built-in ones. */
export function patchVariables(own: readonly string[]): string[] {
  const builtin = ["pcolor", "pxcor", "pycor"];
  return [...own, ...builtin.filter((b) => !own.includes(b))];
}

// ---- color ramps -------------------------------------------------------------------------------

export type RampKind = "sequential" | "diverging" | "categorical";

type Rgb = [number, number, number];

const SEQUENTIAL: Rgb[] = [[68, 1, 84], [70, 50, 126], [54, 92, 141], [39, 127, 142], [31, 161, 135], [74, 194, 109], [159, 218, 58], [253, 231, 37]];
const DIVERGING: Rgb[] = [[43, 131, 186], [100, 171, 176], [171, 221, 164], [230, 245, 152], [255, 255, 191], [254, 224, 139], [253, 174, 97], [215, 25, 28]];
const CATEGORICAL: Rgb[] = [[31, 119, 180], [255, 127, 14], [44, 160, 44], [214, 39, 40], [148, 103, 189], [140, 86, 75], [227, 119, 194], [127, 127, 127], [188, 189, 34], [23, 190, 207]];

/** The ramp's colors, light and dark themes differing only in the no-data color that fades into the background. */
export function rampStops(kind: RampKind): Rgb[] {
  return kind === "sequential" ? SEQUENTIAL : kind === "diverging" ? DIVERGING : CATEGORICAL;
}

/** The color of a value `t` (0 to 1) along a continuous ramp. */
export function rampColor(kind: Exclude<RampKind, "categorical">, t: number): Rgb {
  const s = rampStops(kind);
  const x = Math.min(1, Math.max(0, t)) * (s.length - 1);
  const i = Math.min(s.length - 2, Math.floor(x)), f = x - i;
  return [0, 1, 2].map((k) => Math.round(s[i][k] + (s[i + 1][k] - s[i][k]) * f)) as Rgb;
}

/** Whether a column looks like classes: whole numbers, and few of them. */
export function looksCategorical(values: Float32Array, maxClasses = 12): boolean {
  const seen = new Set<number>();
  for (let i = 0; i < values.length; i++) {
    const v = values[i];
    if (isNoData(v)) continue;
    if (!Number.isInteger(v)) return false;
    seen.add(v);
    if (seen.size > maxClasses) return false;
  }
  return seen.size > 0;
}

/** The smallest and largest value that is data; null when there is none. */
export function valueRange(values: Float32Array): [number, number] | null {
  let lo = Infinity, hi = -Infinity;
  for (let i = 0; i < values.length; i++) {
    const v = values[i];
    if (isNoData(v)) continue;
    if (v < lo) lo = v;
    if (v > hi) hi = v;
  }
  return lo <= hi ? [lo, hi] : null;
}

export interface ColorScale { kind: RampKind; min: number; max: number; classes?: number[] }

/** A scale for a column: classes get the categorical ramp, anything else the sequential one. */
export function scaleFor(values: Float32Array, kind?: RampKind): ColorScale | null {
  const r = valueRange(values);
  if (!r) return null;
  const k = kind ?? (looksCategorical(values) ? "categorical" : "sequential");
  if (k !== "categorical") return { kind: k, min: r[0], max: r[1] };
  const classes = [...new Set(Array.from(values).filter((v) => !isNoData(v)))].sort((a, b) => a - b);
  return { kind: k, min: r[0], max: r[1], classes };
}

/**
 * The scale again, with a color for any class of a categorical scale that has not been seen yet:
 * a model whose land cover gains a class after the first tick (a field that is watered, a canal
 * with water in it) would otherwise draw it in the color of the first class. A class keeps the
 * color it had; a new one takes the next. When the new values are not whole numbers, or are more
 * than there are colors, the variable was not classes and the scale is made again from the grid.
 * Any other kind of scale is returned as it is.
 */
export function widenScale(scale: ColorScale | null, values: Float32Array): ColorScale | null {
  if (!scale || scale.kind !== "categorical" || !scale.classes) return scale;
  const known = new Set(scale.classes);
  const added = [...new Set(Array.from(values).filter((v) => !isNoData(v) && !known.has(v)))].sort((a, b) => a - b);
  if (!added.length) return scale;
  // Not classes after all (a variable that was the same whole number everywhere at the start, such
  // as topsoil at 1, and has since worn into fractions): a scale from the grid as it is now.
  if (added.some((v) => !Number.isInteger(v)) || scale.classes.length + added.length > CATEGORICAL.length) return scaleFor(values) ?? scale;
  const classes = [...scale.classes, ...added];
  return { ...scale, min: Math.min(scale.min, ...added), max: Math.max(scale.max, ...added), classes };
}

/** The color of one value under a scale. */
export function colorOf(scale: ColorScale, v: number): Rgb {
  if (scale.kind === "categorical") {
    const i = scale.classes ? scale.classes.indexOf(v) : Math.round(v - scale.min);
    return CATEGORICAL[(i < 0 ? 0 : i) % CATEGORICAL.length];
  }
  return rampColor(scale.kind, scale.max > scale.min ? (v - scale.min) / (scale.max - scale.min) : 0.5);
}

/**
 * One color per patch, for a texture with a texel for each patch (drawn with no blending, so each
 * patch is one flat color, as in NetLogo's view). `out` has four bytes per patch, in view order; a
 * no-data patch gets `noData`.
 */
export function colorTexels(values: Float32Array, scale: ColorScale | null, noData: Rgb, out: Uint8Array): void {
  for (let i = 0; i < values.length; i++) {
    const v = values[i];
    const c = scale === null || isNoData(v) ? noData : colorOf(scale, v);
    out[i * 4] = c[0]; out[i * 4 + 1] = c[1]; out[i * 4 + 2] = c[2]; out[i * 4 + 3] = 255;
  }
}

/**
 * Where each vertex of the lattice reads the patch-color texture: the middle of its patch, so a
 * patch's texel is drawn as a square about that vertex whatever the level of detail.
 */
export function textureCoords(grid: Lattice): Float32Array {
  const uv = new Float32Array(grid.cols * grid.rows * 2);
  for (let j = 0; j < grid.rows; j++) {
    for (let i = 0; i < grid.cols; i++) {
      const k = (j * grid.cols + i) * 2;
      uv[k] = (grid.px(i) + 0.5) / grid.w;
      uv[k + 1] = (grid.py(j) + 0.5) / grid.h;
    }
  }
  return uv;
}

/** The legend's entries: a few labeled colors. */
export function legendEntries(scale: ColorScale): { label: string; color: Rgb }[] {
  if (scale.kind === "categorical") {
    return (scale.classes ?? []).slice(0, CATEGORICAL.length).map((c) => ({ label: String(c), color: colorOf(scale, c) })).sort((a, b) => Number(a.label) - Number(b.label));
  }
  return [0, 0.25, 0.5, 0.75, 1].map((t) => {
    const v = scale.min + (scale.max - scale.min) * t;
    return { label: formatValue(v), color: colorOf(scale, v) };
  });
}

export function formatValue(v: number): string {
  if (Number.isInteger(v)) return String(v);
  return Math.abs(v) >= 100 ? v.toFixed(0) : Math.abs(v) >= 1 ? v.toFixed(1) : v.toPrecision(2);
}

// ---- level of detail ---------------------------------------------------------------------------

/** How much of the grid to draw (the "Detail" setting). */
export type Detail = "auto" | "full" | "balanced" | "fast";
export const DETAILS: { id: Detail; label: string; hint: string }[] = [
  { id: "auto", label: "Automatic", hint: "Picks from the size of the grid and how smoothly it draws" },
  { id: "full", label: "Full", hint: "Every patch" },
  { id: "balanced", label: "Balanced", hint: "Every second patch each way (a quarter of the cells)" },
  { id: "fast", label: "Fast", hint: "Every fourth patch each way (a sixteenth of the cells)" },
];

/** A stored setting as a detail choice: Automatic when unset or unknown. */
export function detailOf(setting: unknown): Detail {
  return setting === "full" || setting === "balanced" || setting === "fast" ? setting : "auto";
}

/** The most cells Automatic starts with; more than this and a laptop GPU drops below 60 frames a second. */
export const AUTO_CELL_BUDGET = 1_500_000;
export const MAX_STEP = 16;

/** The spacing (in patches) between drawn vertices that a fixed choice means. */
export function fixedStep(d: Exclude<Detail, "auto">): number {
  return d === "full" ? 1 : d === "balanced" ? 2 : 4;
}

/** Automatic's first choice: the smallest spacing whose cells fit the budget. */
export function autoStart(w: number, h: number, budget = AUTO_CELL_BUDGET): number {
  let step = 1;
  while (cellsAt(w, h, step) > budget && step < MAX_STEP) step *= 2;
  return step;
}

/**
 * Automatic's next choice from the frame rate it saw: coarser when it falls under 24 frames a
 * second, finer again (never finer than its first choice) when it holds over 50.
 */
export function autoAdjust(step: number, start: number, fps: number): number {
  if (fps < 24 && step < MAX_STEP) return step * 2;
  if (fps > 50 && step > start) return step / 2;
  return step;
}

/** The vertices along one side when every `step`th patch is drawn (the last patch is always drawn). */
export function sideAt(n: number, step: number): number {
  return n <= 1 ? n : Math.ceil((n - 1) / step) + 1;
}

/** The cells (squares of two triangles) drawn at a spacing. */
export function cellsAt(w: number, h: number, step: number): number {
  return Math.max(0, sideAt(w, step) - 1) * Math.max(0, sideAt(h, step) - 1);
}

/** "172,000 of 390,060 cells" for the view's caption; "all 11,236 patches" when nothing is thinned (a cell lies between four patch centers, so the cell count is smaller than the patch count). */
export function cellsText(drawn: number, total: number, patches?: number): string {
  const f = (n: number) => n.toLocaleString("en-US");
  if (patches !== undefined && drawn >= total) return `All ${f(patches)} patches drawn`;
  return `${f(drawn)} of ${f(total)} cells`;
}

// ---- the mesh --------------------------------------------------------------------------------

/** The vertices drawn: every `step`th patch along each side, and the last. */
export class Lattice {
  readonly cols: number;
  readonly rows: number;
  constructor(readonly w: number, readonly h: number, readonly step: number) {
    this.cols = sideAt(w, step);
    this.rows = sideAt(h, step);
  }
  /** The patch column of vertex `i`. */
  px(i: number) { return Math.min(this.w - 1, i * this.step); }
  /** The patch row (from the top, as the 2D view lists patches) of vertex `j`. */
  py(j: number) { return Math.min(this.h - 1, j * this.step); }
  patchOf(i: number, j: number) { return this.py(j) * this.w + this.px(i); }
}

export interface Mesh {
  positions: Float32Array;
  /** Triangles, three vertex numbers each; none touches a no-data vertex. */
  indices: Uint32Array;
  cells: number;
}

/**
 * The height field: x east, z south, y up, in world units of one patch (`cell`) per patch.
 * `heights` is the chosen patch variable in view order; no-data vertices are put at the lowest
 * height and their cells are left out. `exaggeration` scales heights against the patch size.
 */
export function buildMesh(heights: Float32Array, grid: Lattice, cell: number, exaggeration: number, low: number): Mesh {
  const { cols, rows } = grid;
  const positions = new Float32Array(cols * rows * 3);
  const good = new Uint8Array(cols * rows);
  for (let j = 0; j < rows; j++) {
    for (let i = 0; i < cols; i++) {
      const v = heights[grid.patchOf(i, j)];
      const k = j * cols + i, ok = !isNoData(v);
      good[k] = ok ? 1 : 0;
      positions[k * 3] = (grid.px(i) - (grid.w - 1) / 2) * cell;
      positions[k * 3 + 1] = ((ok ? v : low) - low) * exaggeration;
      positions[k * 3 + 2] = (grid.py(j) - (grid.h - 1) / 2) * cell;
    }
  }
  const indices = new Uint32Array(Math.max(0, cols - 1) * Math.max(0, rows - 1) * 6);
  let n = 0, cells = 0;
  for (let j = 0; j < rows - 1; j++) {
    for (let i = 0; i < cols - 1; i++) {
      const a = j * cols + i, b = a + 1, c = a + cols, d = c + 1;
      if (!(good[a] && good[b] && good[c] && good[d])) continue;
      indices[n++] = a; indices[n++] = c; indices[n++] = b;
      indices[n++] = b; indices[n++] = c; indices[n++] = d;
      cells++;
    }
  }
  return { positions, indices: indices.subarray(0, n), cells };
}

// ---- history ---------------------------------------------------------------------------------

/**
 * The grids seen so far, by tick, within a memory limit: the oldest are dropped first, and
 * a tick seen again replaces its grid. The slider scrubs these; the view records one as each
 * tick arrives while it is open.
 */
export class GridHistory {
  private items: { tick: number; values: Float32Array }[] = [];
  constructor(readonly limitBytes = 256 * 1024 * 1024) {}

  add(tick: number, values: Float32Array): void {
    const i = this.items.findIndex((x) => x.tick === tick);
    if (i >= 0) this.items[i] = { tick, values };
    else {
      this.items.push({ tick, values });
      this.items.sort((a, b) => a.tick - b.tick);
    }
    while (this.items.length > 1 && this.bytes() > this.limitBytes) this.items.shift();
  }

  bytes(): number { return this.items.reduce((s, x) => s + x.values.byteLength, 0); }
  ticks(): number[] { return this.items.map((x) => x.tick); }
  get length(): number { return this.items.length; }
  clear(): void { this.items = []; }

  /** The grid recorded at `tick`, or at the nearest earlier tick. */
  at(tick: number): { tick: number; values: Float32Array } | null {
    let best: { tick: number; values: Float32Array } | null = null;
    for (const x of this.items) if (x.tick <= tick) best = x;
    return best ?? this.items[0] ?? null;
  }
}

/** A tick as the slider labels it: the year when the model counts years from `startYear`, else the tick. */
export function tickLabel(tick: number, startYear: number | null): string {
  return startYear === null ? `Tick ${tick}` : `Year ${startYear + tick}`;
}

// ---- turtles (the host's agent state) -------------------------------------------------------------

/** The turtles as the engine holds them: one entry per turtle in each column (`landscape::encode_agents`). */
export interface Agents {
  ticks: number | null;
  sequence: number;
  n: number;
  who: Float64Array;
  xcor: Float64Array;
  ycor: Float64Array;
  heading: ArrayLike<number>;
  size: ArrayLike<number>;
  /** R, G, B, A a turtle. */
  color: Uint8Array;
  /** Index into the model's shapes (`model_turtle_shapes`). */
  shape: Uint16Array;
  breed: Uint16Array;
  hidden: Uint8Array;
}

/** Reads the bytes `landscape::encode_agents` (crates/logos-app/src/landscape.rs) writes. */
export function decodeAgents(buf: ArrayBuffer): Agents & { links: LinkInput } {
  const v = new DataView(buf);
  const descLen = v.getUint32(0, true), n = v.getUint32(4, true);
  const desc = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 8, descLen))) as { ticks: number | null; sequence: number };
  let at = 8 + descLen;
  if (buf.byteLength < at + n * 41 + 4) throw new Error("The agent state came back short.");
  const take = <T extends Float64Array | Float32Array | Uint8Array | Uint16Array>(ctor: { new (b: ArrayBuffer): T }, bytes: number): T => {
    const out = new ctor(buf.slice(at, at + n * bytes));
    at += n * bytes;
    return out;
  };
  const who = take(Float64Array, 8), xcor = take(Float64Array, 8), ycor = take(Float64Array, 8);
  const heading = take(Float32Array, 4), size = take(Float32Array, 4);
  const color = take(Uint8Array, 4), shape = take(Uint16Array, 2), breed = take(Uint16Array, 2), hidden = take(Uint8Array, 1);
  const links = v.getUint32(at, true);
  at += 4;
  if (buf.byteLength < at + links * 26) throw new Error("The agent state came back short.");
  const column = <T>(ctor: { new (b: ArrayBuffer): T }, bytes: number): T => {
    const out = new ctor(buf.slice(at, at + links * bytes));
    at += links * bytes;
    return out;
  };
  const end1 = column(Float64Array, 8), end2 = column(Float64Array, 8), thickness = column(Float32Array, 4);
  const linkColor = column(Uint8Array, 4), linkHidden = column(Uint8Array, 1), directed = column(Uint8Array, 1);
  return {
    ticks: desc.ticks, sequence: desc.sequence, n, who, xcor, ycor, heading, size, color, shape, breed, hidden,
    links: { n: links, end1, end2, thickness, color: linkColor, hidden: linkHidden, directed },
  };
}

/** The turtles to draw: where each stands in patch units from the terrain's top-left corner, its look and size. */
export interface Markers {
  count: number;
  who: Float64Array;
  /** Column and row (from the top, as patches are listed) of each, fractional. */
  px: Float32Array;
  py: Float32Array;
  rgb: Uint8Array;
  size: Float32Array;
  /** Degrees clockwise from north. */
  heading: Float32Array;
  /** Index into the model's shapes. */
  shape: Uint16Array;
  /** The links between them; none for a recording, which keeps only turtles. */
  links?: LinkMarks | null;
}

/** The world's corner: the patch coordinates at the left and the top of the terrain. */
export interface WorldCorner { minPxcor: number; maxPycor: number }

/** The turtles to draw from the agent state; hidden turtles and ones with no position are left out. */
export function readAgents(a: Agents, corner: WorldCorner): Markers {
  const keep: number[] = [];
  for (let i = 0; i < a.n; i++) if (!a.hidden[i] && Number.isFinite(a.xcor[i]) && Number.isFinite(a.ycor[i])) keep.push(i);
  const m: Markers = {
    count: keep.length, who: new Float64Array(keep.length), px: new Float32Array(keep.length), py: new Float32Array(keep.length),
    rgb: new Uint8Array(keep.length * 3), size: new Float32Array(keep.length), heading: new Float32Array(keep.length), shape: new Uint16Array(keep.length),
  };
  keep.forEach((i, k) => {
    m.who[k] = a.who[i];
    m.px[k] = a.xcor[i] - corner.minPxcor;
    m.py[k] = corner.maxPycor - a.ycor[i];
    m.rgb[k * 3] = a.color[i * 4];
    m.rgb[k * 3 + 1] = a.color[i * 4 + 1];
    m.rgb[k * 3 + 2] = a.color[i * 4 + 2];
    m.size[k] = Number.isFinite(a.size[i]) && a.size[i] > 0 ? a.size[i] : 1;
    m.heading[k] = Number.isFinite(a.heading[i]) ? a.heading[i] : 0;
    m.shape[k] = a.shape[i];
  });
  return m;
}

/**
 * How a turtle is drawn from this far away: as its solid shape while it covers at least `pixels` of the
 * screen, else as a simple marker. `distance` is from the camera, `sizeUnits` the turtle's width in the
 * scene, `pixelsPerUnitAtOne` the screen pixels one unit covers at distance one.
 */
export function drawAsShape(sizeUnits: number, distance: number, pixelsPerUnitAtOne: number, pixels = 7): boolean {
  if (!(distance > 0)) return true;
  return (sizeUnits * pixelsPerUnitAtOne) / distance >= pixels;
}

/** The ways to draw turtles. */
export type TurtleStyle = "shapes" | "spheres";

export const TURTLE_STYLES: { id: TurtleStyle; label: string; hint: string }[] = [
  { id: "shapes", label: "Shapes", hint: "Each turtle as a solid of its shape; far away ones become plain markers" },
  { id: "spheres", label: "Spheres", hint: "Every turtle as a sphere (fastest)" },
];

/** The height under a point, from the nearest patch (a turtle's marker stands on its patch's height); null where there is no data. */
export function heightAt(heights: Float32Array, w: number, h: number, px: number, py: number): number | null {
  const i = Math.min(w - 1, Math.max(0, Math.round(px))), j = Math.min(h - 1, Math.max(0, Math.round(py)));
  const v = heights[j * w + i];
  return isNoData(v) ? null : v;
}

// ---- real coordinates (the gis extension) --------------------------------------------------------

/** Where the world sits in the GIS dataset's coordinates (the `gis` extension's world envelope). */
export interface Georef {
  minX: number; maxX: number; minY: number; maxY: number;
  /** The size of one patch in the dataset's units. */
  cellW: number; cellH: number;
  /** Whether the coordinates are degrees (an envelope within the longitude and latitude ranges) rather than meters. */
  geographic: boolean;
}

/** Reads `gis:world-envelope`'s text, `[min-x max-x min-y max-y]`. */
export function parseEnvelope(text: string): [number, number, number, number] | null {
  const nums = text.match(/-?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?/g)?.map(Number);
  if (!nums || nums.length !== 4 || nums.some((n) => !Number.isFinite(n))) return null;
  return [nums[0], nums[1], nums[2], nums[3]];
}

/** The georeference of a `w` by `h` patch world with that envelope; null for an empty or backwards one. */
export function georefFor(env: [number, number, number, number] | null, w: number, h: number): Georef | null {
  if (!env || w < 1 || h < 1) return null;
  const [minX, maxX, minY, maxY] = env;
  if (!(maxX > minX) || !(maxY > minY)) return null;
  return {
    minX, maxX, minY, maxY, cellW: (maxX - minX) / w, cellH: (maxY - minY) / h,
    // Degrees: within the longitude and latitude ranges, with up to a degree of slack (a world that covers the globe is padded by half a patch).
    geographic: minX >= -181 && maxX <= 361 && minY >= -91 && maxY <= 91 && maxX - minX <= 361,
  };
}

/** The dataset coordinates of the middle of the patch at column `px` and row `py` (from the top), fractions allowed. */
export function coordAt(g: Georef, px: number, py: number): [number, number] {
  return [g.minX + (px + 0.5) * g.cellW, g.maxY - (py + 0.5) * g.cellH];
}

/** A coordinate pair for the readout. */
export function formatCoord(g: Georef, x: number, y: number): string {
  if (g.geographic) return `${Math.abs(y).toFixed(5)}° ${y < 0 ? "S" : "N"}, ${Math.abs(x).toFixed(5)}° ${x < 0 ? "W" : "E"}`;
  const f = (v: number) => Math.round(v).toLocaleString("en-US");
  return `E ${f(x)}, N ${f(y)}`;
}

/** The largest 1, 2 or 5 times a power of ten that is no more than `max`. */
export function niceLength(max: number): number {
  if (!(max > 0)) return 0;
  const p = 10 ** Math.floor(Math.log10(max));
  for (const m of [5, 2, 1]) if (m * p <= max) return m * p;
  return p;
}

/** A length in meters as a scale bar says it. */
export function formatLength(m: number): string {
  return m >= 1000 ? `${+(m / 1000).toPrecision(3)} km` : `${+m.toPrecision(3)} m`;
}

/** The size of the terrain, for its caption: "6.6 km by 5.9 km, 10 m patches". */
export function extentText(g: Georef): string {
  if (g.geographic) return `${+(g.maxX - g.minX).toPrecision(4)}° by ${+(g.maxY - g.minY).toPrecision(4)}°, ${+g.cellW.toPrecision(3)}° patches`;
  return `${formatLength(g.maxX - g.minX)} by ${formatLength(g.maxY - g.minY)}, ${formatLength(g.cellW)} patches`;
}

// ---- map backgrounds -----------------------------------

/** How the terrain's background is chosen: nothing, relief shaded from the heights, or a picture or grid the user picks. */
export type BackgroundKind = "none" | "relief" | "image";

export const BACKGROUNDS: { id: BackgroundKind; label: string; hint: string }[] = [
  { id: "none", label: "None", hint: "Only the patch colors" },
  { id: "relief", label: "Shaded relief", hint: "Light and shadow computed from the heights; needs no file" },
  { id: "image", label: "Image or grid…", hint: "A picture with a world file, or an ASCII grid drawn as relief; read from this computer, nothing is sent anywhere" },
];

/** A background as the page holds it: pixels over the whole terrain, row by row from the top. */
export interface Background { w: number; h: number; rgba: Uint8Array }

/** Reads the bytes `background::encode` (crates/logos-app/src/background.rs) writes: width, height (u32, little endian), then RGBA. */
export function decodeBackground(buf: ArrayBuffer): Background {
  const v = new DataView(buf);
  const w = v.getUint32(0, true), h = v.getUint32(4, true);
  if (buf.byteLength !== 8 + w * h * 4) throw new Error("The background came back the wrong size.");
  return { w, h, rgba: new Uint8Array(buf.slice(8)) };
}

/** The size to resample a picture to for a `w` by `h` world: up to `perPatch` pixels a patch each way, at most `maxSide` a side, keeping the world's shape. */
export function backgroundSize(w: number, h: number, perPatch = 4, maxSide = 2048): { w: number; h: number } {
  const k = Math.min(perPatch, maxSide / Math.max(w, h, 1));
  return { w: Math.max(1, Math.round(w * k)), h: Math.max(1, Math.round(h * k)) };
}

/**
 * Light and shadow from the heights: the sun in the north-west at 45 degrees, the height drawn
 * as `exaggeration` times its true size (patches are one unit across). A no-data patch is transparent.
 */
export function shadedRelief(heights: Float32Array, w: number, h: number, exaggeration = 1): Background {
  const rgba = new Uint8Array(w * h * 4);
  const z = (c: number, r: number, mid: number) => {
    const v = heights[Math.min(h - 1, Math.max(0, r)) * w + Math.min(w - 1, Math.max(0, c))];
    return isNoData(v) ? mid : v * exaggeration;
  };
  const az = (315 * Math.PI) / 180, alt = Math.PI / 4;
  for (let r = 0; r < h; r++) {
    for (let c = 0; c < w; c++) {
      const mid = heights[r * w + c];
      if (isNoData(mid)) continue;
      const m = mid * exaggeration;
      const dx = (z(c + 1, r - 1, m) + 2 * z(c + 1, r, m) + z(c + 1, r + 1, m) - z(c - 1, r - 1, m) - 2 * z(c - 1, r, m) - z(c - 1, r + 1, m)) / 8;
      const dy = (z(c - 1, r + 1, m) + 2 * z(c, r + 1, m) + z(c + 1, r + 1, m) - z(c - 1, r - 1, m) - 2 * z(c, r - 1, m) - z(c + 1, r - 1, m)) / 8;
      const slope = Math.atan(Math.hypot(dx, dy)), aspect = Math.atan2(dy, -dx);
      const s = Math.sin(alt) * Math.cos(slope) + Math.cos(alt) * Math.sin(slope) * Math.cos(az - aspect);
      const v = Math.round(Math.min(1, Math.max(0, s)) * 255);
      const i = (r * w + c) * 4;
      rgba[i] = rgba[i + 1] = rgba[i + 2] = v;
      rgba[i + 3] = 255;
    }
  }
  return { w, h, rgba };
}

/** The size of the mixed texture for a `pw` by `ph` world: up to 4 texels a patch each way, at most 2,048 a side (one a patch for a larger world). */
export function mixSize(pw: number, ph: number): { w: number; h: number } {
  const k = Math.max(1, Math.min(4, Math.floor(2048 / Math.max(pw, ph, 1))));
  return { w: pw * k, h: ph * k };
}

/** The background's color at a point of the texture (u and v from 0 to 1), smoothly between its own pixels. */
function bgAt(bg: Background, u: number, v: number, out: number[]): void {
  const fx = Math.min(bg.w - 1, Math.max(0, u * bg.w - 0.5)), fy = Math.min(bg.h - 1, Math.max(0, v * bg.h - 0.5));
  const x0 = Math.floor(fx), y0 = Math.floor(fy), x1 = Math.min(bg.w - 1, x0 + 1), y1 = Math.min(bg.h - 1, y0 + 1);
  const tx = fx - x0, ty = fy - y0;
  for (let k = 0; k < 4; k++) {
    const top = bg.rgba[(y0 * bg.w + x0) * 4 + k] * (1 - tx) + bg.rgba[(y0 * bg.w + x1) * 4 + k] * tx;
    const bottom = bg.rgba[(y1 * bg.w + x0) * 4 + k] * (1 - tx) + bg.rgba[(y1 * bg.w + x1) * 4 + k] * tx;
    out[k] = top * (1 - ty) + bottom * ty;
  }
}

/**
 * Puts the patch colors over a background: `out` (`ow` by `oh` texels, four bytes each; the
 * background's own size when not given) gets, for each texel, the background's color (smooth between
 * its pixels) mixed toward the color of the patch under the texel by `opacity` (0 shows only the
 * background, 1 only the patches). Each patch's color is taken whole, never blended with its
 * neighbors', so the patch boundaries stay crisp when the texture is drawn without smoothing. Where the
 * background is transparent the patch color shows alone.
 */
export function compositeTexels(patches: Uint8Array, pw: number, ph: number, bg: Background, opacity: number, out: Uint8Array, ow = bg.w, oh = bg.h): void {
  const a = Math.min(1, Math.max(0, opacity));
  const c = [0, 0, 0, 0];
  for (let y = 0; y < oh; y++) {
    const py = Math.min(ph - 1, Math.floor(((y + 0.5) / oh) * ph));
    for (let x = 0; x < ow; x++) {
      const px = Math.min(pw - 1, Math.floor(((x + 0.5) / ow) * pw));
      const p = (py * pw + px) * 4, o = (y * ow + x) * 4;
      bgAt(bg, (x + 0.5) / ow, (y + 0.5) / oh, c);
      const keep = (c[3] / 255) * (1 - a); // the share of the background in the result
      for (let k = 0; k < 3; k++) out[o + k] = Math.round(patches[p + k] * (1 - keep) + c[k] * keep);
      out[o + 3] = 255;
    }
  }
}

/** The world as `[min x, max x, min y, max y]`, the order the host command takes; null without real coordinates. */
export function worldBox(g: Georef | null): [number, number, number, number] | null {
  return g ? [g.minX, g.maxX, g.minY, g.maxY] : null;
}

/** What to say about where a picture was placed, so the user sees which coordinate system was taken. */
export function placementText(g: Georef | null, prj: string | null): string {
  if (!g) return "The model has no real coordinates, so the picture is stretched over the whole terrain.";
  return prj
    ? `Placed with the world's coordinate system from ${prj}.`
    : "Placed assuming the picture is in the same coordinate system as the model's world; pick a .prj file if it is not.";
}

/** Meters along a parallel in one degree of longitude at a latitude (a sphere of the WGS 84 equatorial radius). */
export function metersPerDegreeLon(lat: number): number {
  return 111319.49 * Math.cos((Math.max(-89.9, Math.min(89.9, lat)) * Math.PI) / 180);
}

/**
 * Ground meters across one patch for a scale bar, or null when no bar should show: for a world in meters the patch size,
 * for one in degrees the true distance along the parallel at the world's middle latitude, and none when the world is
 * more than 20 degrees tall (the scale changes too much across it to give one number).
 */
export function patchGroundMeters(g: Georef): number | null {
  if (!g.geographic) return g.cellW;
  if (g.maxY - g.minY > 20) return null;
  return g.cellW * metersPerDegreeLon((g.minY + g.maxY) / 2);
}
