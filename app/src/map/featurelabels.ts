// Names on the map (docs/feature-labels.md): a model's own file of names for its canals, rivers and places,
// named by `; @view3d-labels data/feature-labels.csv`, drawn over the 2D view and the 3D tab.
// They are read from the file only: nothing here asks the model anything or changes it, its stamp or its numbers.

/** One name from the file. */
export interface FeatureLabel {
  name: string;
  /** canal, river, place, or another word the file uses (drawn like a place). */
  kind: string;
  /** Where the name goes, in patch coordinates: beside its feature, off the water. */
  x: number;
  y: number;
  /** What it names, for the outline on hover: a canal's number (the model's canal variable), "river", or null. */
  feature: number | "river" | null;
  note: string;
  source: string;
  /** The file's line, for messages. */
  line: number;
}

export interface FeatureLabelFile {
  labels: FeatureLabel[];
  /** What was wrong with lines that were skipped, by line. */
  problems: { line: number; message: string }[];
}

/** A labels file: a .csv path inside the model's folder, forward slashes, no `..`, no drive or leading slash. */
export function isLabelsPath(p: string | undefined): p is string {
  return !!p && /^[\w.-]+(\/[\w.-]+)*\.csv$/i.test(p) && !p.split("/").some((x) => x === ".." || x === ".");
}

/** The rows of a CSV text: commas, double quotes around a field that has commas or quotes ("" for a quote), any line ending. */
export function csvRows(text: string): { cells: string[]; line: number }[] {
  const rows: { cells: string[]; line: number }[] = [];
  let cells: string[] = [], cell = "", quoted = false, line = 1, start = 1, any = false;
  const t = text.charCodeAt(0) === 0xfeff ? text.slice(1) : text;
  for (let i = 0; i < t.length; i++) {
    const c = t[i];
    if (quoted) {
      if (c === '"' && t[i + 1] === '"') { cell += '"'; i++; }
      else if (c === '"') quoted = false;
      else { if (c === "\n") line++; cell += c; }
      continue;
    }
    if (c === '"') { quoted = true; any = true; }
    else if (c === ",") { cells.push(cell); cell = ""; any = true; }
    else if (c === "\r" || c === "\n") {
      if (c === "\r" && t[i + 1] === "\n") i++;
      cells.push(cell);
      if (any || cells.some((x) => x.trim() !== "")) rows.push({ cells, line: start });
      cells = []; cell = ""; any = false; line++; start = line;
    } else { cell += c; any = true; }
  }
  cells.push(cell);
  if (any || cells.some((x) => x.trim() !== "")) rows.push({ cells, line: start });
  return rows;
}

/**
 * Reads the file: a header row naming the columns (name, kind, x, y, feature, note, source; any order, any case; name, x and y
 * are needed), then a name a row. A row without a name or with x or y that is not a number is skipped and said; other
 * columns may be empty. Columns the reader does not know are ignored, so a column added later does not break it.
 */
export function parseFeatureLabels(text: string): FeatureLabelFile {
  const rows = csvRows(text);
  const problems: FeatureLabelFile["problems"] = [];
  if (!rows.length) return { labels: [], problems: [{ line: 1, message: "The file is empty." }] };
  const head = rows[0].cells.map((c) => c.trim().toLowerCase());
  const col = (n: string) => head.indexOf(n);
  const need = ["name", "x", "y"].filter((n) => col(n) < 0);
  if (need.length) return { labels: [], problems: [{ line: rows[0].line, message: `The first line must name the columns; ${need.join(", ")} ${need.length > 1 ? "are" : "is"} missing.` }] };
  const get = (cells: string[], n: string) => (col(n) >= 0 ? (cells[col(n)] ?? "").trim() : "");
  const labels: FeatureLabel[] = [];
  for (const r of rows.slice(1)) {
    const name = get(r.cells, "name");
    const x = Number(get(r.cells, "x")), y = Number(get(r.cells, "y"));
    if (!name) { problems.push({ line: r.line, message: "No name." }); continue; }
    if (get(r.cells, "x") === "" || get(r.cells, "y") === "" || !Number.isFinite(x) || !Number.isFinite(y)) {
      problems.push({ line: r.line, message: `${name}: x and y must be numbers (patch coordinates).` });
      continue;
    }
    const kind = (get(r.cells, "kind") || "place").toLowerCase();
    const f = get(r.cells, "feature").toLowerCase();
    // A river's name with no feature of its own names the river.
    let feature: FeatureLabel["feature"] = null;
    if (f === "river" || (f === "" && kind === "river")) feature = "river";
    else if (f !== "") {
      const n = Number(f);
      if (Number.isFinite(n)) feature = n;
      else problems.push({ line: r.line, message: `${name}: feature must be a canal's number, "river", or empty; "${f}" is drawn without an outline.` });
    }
    labels.push({ name, kind, x, y, feature, note: get(r.cells, "note"), source: get(r.cells, "source"), line: r.line });
  }
  return { labels, problems };
}

/** The world's size in patches and where its top-left patch is, as the patch grids are laid out (top row first). */
export interface GridShape { w: number; h: number; minPxcor: number; maxPycor: number }

/** The index of patch (px, py) in a patch grid, or -1 off the world. */
export function cellIndex(g: GridShape, px: number, py: number): number {
  const i = Math.round(px) - g.minPxcor, j = g.maxPycor - Math.round(py);
  return i < 0 || j < 0 || i >= g.w || j >= g.h ? -1 : j * g.w + i;
}

/** The cells a label's outline covers: the canal with that number, or the river (cells at or over `riverAt`). */
export function featureCells(feature: FeatureLabel["feature"], canal: Float32Array | null, river: Float32Array | null, riverAt = 0.5): Uint8Array | null {
  const src = feature === "river" ? river : typeof feature === "number" ? canal : null;
  if (!src) return null;
  const out = new Uint8Array(src.length);
  let any = false;
  for (let i = 0; i < src.length; i++) {
    const on = feature === "river" ? src[i] >= riverAt : src[i] === feature;
    if (on) { out[i] = 1; any = true; }
  }
  return any ? out : null;
}

/**
 * The outline of a set of cells as line segments along their edges, in patch coordinates (each cell spans x-0.5 to x+0.5),
 * one segment for each edge between a cell in the set and one outside it.
 */
export function cellOutline(cells: Uint8Array, g: GridShape): [number, number, number, number][] {
  const out: [number, number, number, number][] = [];
  const on = (i: number, j: number) => i >= 0 && j >= 0 && i < g.w && j < g.h && cells[j * g.w + i] === 1;
  for (let j = 0; j < g.h; j++) for (let i = 0; i < g.w; i++) {
    if (!on(i, j)) continue;
    const x0 = g.minPxcor + i - 0.5, x1 = x0 + 1, yt = g.maxPycor - j + 0.5, yb = yt - 1;
    if (!on(i, j - 1)) out.push([x0, yt, x1, yt]);
    if (!on(i, j + 1)) out.push([x0, yb, x1, yb]);
    if (!on(i - 1, j)) out.push([x0, yt, x0, yb]);
    if (!on(i + 1, j)) out.push([x1, yt, x1, yb]);
  }
  return out;
}

/** The cell of a set nearest (px, py), in patch coordinates, for the tick from a name to its feature; null if the set is empty. */
export function nearestCell(cells: Uint8Array, g: GridShape, px: number, py: number): [number, number] | null {
  let best: [number, number] | null = null, bd = Infinity;
  for (let j = 0; j < g.h; j++) for (let i = 0; i < g.w; i++) {
    if (cells[j * g.w + i] !== 1) continue;
    const x = g.minPxcor + i, y = g.maxPycor - j, d = (x - px) ** 2 + (y - py) ** 2;
    if (d < bd) { bd = d; best = [x, y]; }
  }
  return best;
}

/**
 * Where a name goes: at its anchor when that is open ground, or else the nearest open patch within `reach` patches (closest first,
 * then the one nearer the anchor's side away from its feature), so a name never sits on water or on a canal. `busy` marks the
 * cells a name must not cover. The file's anchor is kept when nothing is open nearby.
 */
export function labelSpot(l: FeatureLabel, busy: Uint8Array | null, g: GridShape, reach = 4): [number, number] {
  if (!busy) return [l.x, l.y];
  const free = (x: number, y: number) => { const k = cellIndex(g, x, y); return k >= 0 && busy[k] !== 1; };
  if (free(l.x, l.y)) return [l.x, l.y];
  for (let r = 1; r <= reach; r++) {
    let best: [number, number] | null = null, bd = Infinity;
    for (let dy = -r; dy <= r; dy++) for (let dx = -r; dx <= r; dx++) {
      if (Math.max(Math.abs(dx), Math.abs(dy)) !== r) continue;
      const x = l.x + dx, y = l.y + dy;
      if (!free(x, y)) continue;
      const d = dx * dx + dy * dy;
      if (d < bd) { bd = d; best = [x, y]; }
    }
    if (best) return best;
  }
  return [l.x, l.y];
}

/**
 * The cells the turtles cover, each out to half its size, for keeping names off the marks a model draws (a village, say).
 * Hidden turtles are left out. Only a still picture's turtles are meant: those that move would make the names jump.
 */
export function markCells(xs: ArrayLike<number>, ys: ArrayLike<number>, sizes: ArrayLike<number>, hidden: ArrayLike<number>, n: number, g: GridShape): Uint8Array {
  const out = new Uint8Array(g.w * g.h);
  for (let i = 0; i < n; i++) {
    if (hidden[i]) continue;
    const r = Math.max(0, Math.round((sizes[i] || 1) / 2 - 0.25));
    for (let dy = -r; dy <= r; dy++) for (let dx = -r; dx <= r; dx++) {
      const k = cellIndex(g, xs[i] + dx, ys[i] + dy);
      if (k >= 0) out[k] = 1;
    }
  }
  return out;
}

/** A box on the screen, in pixels: left, top, right, bottom. */
export type Box = [number, number, number, number];

/**
 * Where the card of the name pointed at goes: above or below the name, centered on it or shifted a third of its width either
 * way, inside the picture, covering as little as it can of the other names and panels (`avoid`) and, when it can, on the side
 * of the name away from what it names (`preferUp`). Returns the card's center x, its top, and whether it is above.
 */
export function cardSpot(name: Box, card: { w: number; h: number }, area: { w: number; h: number }, avoid: readonly Box[], preferUp: boolean, gap = 6): { x: number; top: number; up: boolean } {
  const cx = (name[0] + name[2]) / 2;
  const overlap = (a: Box, b: Box) => Math.max(0, Math.min(a[2], b[2]) - Math.max(a[0], b[0])) * Math.max(0, Math.min(a[3], b[3]) - Math.max(a[1], b[1]));
  let best: { x: number; top: number; up: boolean; score: number } | null = null;
  for (const up of [preferUp, !preferUp]) {
    for (const shift of [0, -card.w / 3, card.w / 3]) {
      const x = Math.max(card.w / 2, Math.min(area.w - card.w / 2, cx + shift));
      const top = up ? name[1] - gap - card.h : name[3] + gap;
      const b: Box = [x - card.w / 2, top, x + card.w / 2, top + card.h];
      const outside = Math.max(0, -b[1]) + Math.max(0, b[3] - area.h);
      const covered = avoid.reduce((s, a) => s + overlap(a, b), 0);
      const score = covered + outside * card.w * 4 + (up === preferUp ? 0 : 400) + Math.abs(shift);
      if (!best || score < best.score) best = { x, top, up, score };
    }
  }
  return { x: best!.x, top: best!.top, up: best!.up };
}

/** The card's size before it is drawn: up to 260 pixels wide, a line for each 40 or so characters of its note, and the source. */
export function cardSize(l: FeatureLabel): { w: number; h: number } {
  const lines = Math.max(1, Math.ceil(l.note.length / 40)) + (l.source ? Math.ceil(`Source: ${l.source}`.length / 44) : 0);
  return { w: Math.min(260, Math.max(140, Math.max(l.note.length, l.source.length + 8) * 6.6 + 20)), h: 12 + lines * 18 };
}

/** The hover card's one line: the note, then where it comes from. */
export function cardText(l: FeatureLabel): { note: string; source: string } {
  return { note: l.note, source: l.source ? `Source: ${l.source}` : "" };
}

/** A setup press: which model, and whether it has finished (the world exists and has been drawn once). */
export interface SetupMark { model: number; done: boolean }

/**
 * Whether the world is ready for its names: a model that calls `reset-ticks` has a tick count (null before it), so a count
 * means setup has run; a model that never does has none, so its names wait for a setup press to finish.
 */
export function worldReady(tickCount: number | null | undefined, mark: SetupMark | null, model: number | null): boolean {
  if (tickCount !== null && tickCount !== undefined) return true;
  return !!mark && model !== null && mark.model === model && mark.done;
}

/** Whether a command clears the world (`clear-all`, `ca`, `clear-patches`, `cp`): the world is then empty until setup runs again. */
export function clearsWorld(source: string): boolean {
  return /(^|[\s\[(])(clear-all|ca|clear-patches|cp)(?=$|[\s\])])/i.test(source.split("\n").map((l) => l.replace(/;.*/, "")).join("\n"));
}
