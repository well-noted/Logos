// Concept charts in the Flowchart: the kinds of block, their
// shapes, the chart's settings and the user's defaults, edge paths, the legend, and where a
// new block goes. Kept free of the page so it can be tested on its own; the drawing and
// editing are in concept.tsx and tab.tsx. The file format is
// logos_project::flow::concept.

export type ConceptKind = "natural" | "social" | "state" | "decision" | "agent" | "note";
export type Shape = "rectangle" | "rounded" | "ellipse" | "diamond" | "hexagon" | "parallelogram" | "titled" | "note";
export type Direction = "down" | "right";
export type ConceptEdgeKind = "leadsTo" | "yes" | "no" | "outcome" | "influences";
export type Sign = "+" | "-";

export interface ChartSettings {
  timeUnit: string;
  direction: Direction;
  shapes: Partial<Record<ConceptKind, Shape>>;
  colors?: Partial<Record<ConceptKind, string>>;
  /** Whether an influence's rate and a decision's threshold are sliders when their edge
   * doesn't say; left out, they are values set in setup. */
  rateSliders?: boolean;
}

/** What a chart can mark on a block or edge: a value that is a slider on the
 * Interface, and a process that varies at random. */
export type ConceptMark = "slider" | "random";

export const MARK_LABEL: Record<ConceptMark, string> = { slider: "Slider on the Interface", random: "Varies at random" };

export const CONCEPT_KINDS: ConceptKind[] = ["natural", "social", "decision", "state", "agent", "note"];

export const CONCEPT_LABEL: Record<ConceptKind, string> = {
  natural: "Natural process", social: "Social process", state: "State", decision: "Decision", agent: "Agent type", note: "Note",
};

/** The key that picks each kind when adding a block. */
export const KIND_KEY: Record<ConceptKind, string> = { natural: "N", social: "S", decision: "D", state: "V", agent: "A", note: "T" };

export const SHAPES: Shape[] = ["rectangle", "rounded", "ellipse", "diamond", "hexagon", "parallelogram", "titled", "note"];

export const SHAPE_LABEL: Record<Shape, string> = {
  rectangle: "Rectangle", rounded: "Rounded box", ellipse: "Ellipse", diamond: "Diamond", hexagon: "Hexagon",
  parallelogram: "Parallelogram", titled: "Title bar box", note: "Note sheet",
};

/** The suggested shapes, as `Shape::default_for` in Rust. */
export const DEFAULT_SHAPES: Record<ConceptKind, Shape> = {
  natural: "ellipse", social: "rectangle", state: "rounded", decision: "diamond", agent: "titled", note: "note",
};

export const CONCEPT_EDGE_LABEL: Record<ConceptEdgeKind, string> = { leadsTo: "Leads to", yes: "Yes", no: "No", outcome: "Outcome", influences: "Influences" };

export const isConceptEdge = (k: string): k is ConceptEdgeKind => k === "leadsTo" || k === "yes" || k === "no" || k === "outcome" || k === "influences";

/** A decision's branch: yes, no, or an outcome (one answer of a choice with more than two). */
export const isBranch = (k: string) => k === "yes" || k === "no" || k === "outcome";

/** The label a decision's next outcome gets, "outcome <n>", one its outcomes don't have
 * (`concept::check_branch` in Rust). */
export function nextOutcomeLabel(labels: string[]): string {
  for (let n = labels.length + 1; ; n++) if (!labels.includes(`outcome ${n}`)) return `outcome ${n}`;
}

/** Sizes from logos_project::flow. */
export const CONCEPT_WIDTH = 180;
export const CONCEPT_HEIGHT = 56;
export const DIAMOND_HEIGHT = 84;
/** Where a new block goes from the one before it. */
const STEP = 120;
const LANE = CONCEPT_WIDTH + 60;

export function defaultChart(): ChartSettings {
  return { timeUnit: "year", direction: "down", shapes: { ...DEFAULT_SHAPES } };
}

/** Chart settings from a value that may be anything (the user's settings file); what isn't
 * valid gets its default. */
export function chartFrom(v: unknown): ChartSettings {
  const out = defaultChart();
  if (!v || typeof v !== "object") return out;
  const o = v as Record<string, unknown>;
  if (typeof o.timeUnit === "string" && o.timeUnit.trim()) out.timeUnit = o.timeUnit.trim();
  if (o.direction === "down" || o.direction === "right") out.direction = o.direction;
  const shapes = (o.shapes ?? {}) as Record<string, unknown>;
  for (const k of CONCEPT_KINDS) {
    const s = shapes[k];
    if (typeof s === "string" && (SHAPES as string[]).includes(s)) out.shapes[k] = s as Shape;
  }
  const colors = (o.colors ?? {}) as Record<string, unknown>;
  for (const k of CONCEPT_KINDS) {
    const c = colors[k];
    if (typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c)) (out.colors ??= {})[k] = c;
  }
  if (o.rateSliders === true) out.rateSliders = true;
  return out;
}

export const shapeOf = (c: ChartSettings, k: ConceptKind): Shape => c.shapes[k] ?? DEFAULT_SHAPES[k];

export const shapeHeight = (s: Shape) => (s === "diamond" ? DIAMOND_HEIGHT : CONCEPT_HEIGHT);

export const isConcept = (id: string) => id.startsWith("concept:");

/** The concept kind of a block, from its kind and role. */
export function conceptKindOf(b: { id: string; kind: string; role?: string | null }): ConceptKind | null {
  if (!isConcept(b.id)) return null;
  switch (b.kind) {
    case "process": return b.role === "natural" ? "natural" : "social";
    case "state": return "state";
    case "decision": return "decision";
    case "agent": return "agent";
    case "note": return "note";
    default: return null;
  }
}

/** The mark a concept block shows: a slider for a state's starting value or an agent type's
 * count, or random variation for a process. */
export function blockMark(b: { id: string; kind: string; role?: string | null; slider?: boolean; conventions?: string[] }): ConceptMark | null {
  const k = conceptKindOf(b);
  if ((k === "state" || k === "agent") && b.slider) return "slider";
  if ((k === "natural" || k === "social") && b.conventions?.includes("random")) return "random";
  return null;
}

/** What value an influence gives Build code, which the chart can make a slider: a process's
 * rate on a state, a decision's threshold for a state, or the effect of one state on another;
 * none for a state acting on a process. */
export function edgeValue(kindOf: (id: string) => ConceptKind | null, e: { from: string; to: string; kind: string }): "rate" | "threshold" | "effect" | null {
  if (e.kind !== "influences") return null;
  const a = kindOf(e.from), b = kindOf(e.to);
  if (b === "state") return a === "state" ? "effect" : a === "natural" || a === "social" ? "rate" : null;
  if (a === "state" && b === "decision") return "threshold";
  return null;
}

/** Whether an influence's value is a slider: its own mark, or the chart's default. */
export const edgeSlider = (e: { slider?: boolean | null }, c: ChartSettings): boolean => e.slider ?? !!c.rateSliders;

/** The block kind and role a concept kind is stored as. */
export function storedAs(k: ConceptKind): { kind: string; role: "natural" | "social" | null } {
  switch (k) {
    case "natural": return { kind: "process", role: "natural" };
    case "social": return { kind: "process", role: "social" };
    default: return { kind: k, role: null };
  }
}

/** The first unused `concept:<n>` id. */
export function nextConceptId(ids: Iterable<string>): string {
  let n = 0;
  for (const id of ids) {
    const m = /^concept:(\d+)$/.exec(id);
    if (m) n = Math.max(n, Number(m[1]));
  }
  return `concept:${n + 1}`;
}

/** The outline of a shape `w` wide and `h` tall, as SVG path data. */
export function shapePath(s: Shape, w: number, h: number): string {
  // Corners and slants scale down for the small marks in the legend.
  const r = Math.min(12, h / 3), k = Math.min(16, w / 5), f = Math.min(14, h / 2, w / 4), m = h / 2;
  switch (s) {
    case "rectangle":
    case "titled": return `M0 0H${w}V${h}H0Z`;
    case "rounded": return `M${r} 0H${w - r}A${r} ${r} 0 0 1 ${w} ${r}V${h - r}A${r} ${r} 0 0 1 ${w - r} ${h}H${r}A${r} ${r} 0 0 1 0 ${h - r}V${r}A${r} ${r} 0 0 1 ${r} 0Z`;
    case "ellipse": return `M0 ${m}A${w / 2} ${m} 0 1 1 ${w} ${m}A${w / 2} ${m} 0 1 1 0 ${m}Z`;
    case "diamond": return `M${w / 2} 0L${w} ${m}L${w / 2} ${h}L0 ${m}Z`;
    case "hexagon": return `M${k} 0H${w - k}L${w} ${m}L${w - k} ${h}H${k}L0 ${m}Z`;
    case "parallelogram": return `M${k} 0H${w}L${w - k} ${h}H0Z`;
    case "note": return `M0 0H${w - f}L${w} ${f}V${h}H0Z`;
  }
}

/** Height of the title bar of a `titled` block. */
export const TITLE_BAR = 24;

/** How many characters of a name fit on one line inside a shape. */
export function charsPerLine(s: Shape): number {
  switch (s) {
    case "diamond": return 15;
    case "ellipse": case "hexagon": return 20;
    case "parallelogram": return 21;
    default: return 24;
  }
}

/** A name broken into at most `lines` lines of `per` characters, at spaces where it can be;
 * the last line ends in "…" when the name doesn't fit. */
export function wrapLabel(text: string, per: number, lines = 2): string[] {
  const words = text.trim().split(/\s+/).filter(Boolean);
  const out: string[] = [];
  let cur = "";
  for (let i = 0; i < words.length; i++) {
    let w = words[i];
    while (w.length > per) {
      // A word longer than a line is cut.
      if (cur) { out.push(cur); cur = ""; }
      out.push(w.slice(0, per));
      w = w.slice(per);
    }
    if (!cur) cur = w;
    else if (cur.length + 1 + w.length <= per) cur += " " + w;
    else { out.push(cur); cur = w; }
  }
  if (cur) out.push(cur);
  if (out.length <= lines) return out;
  const kept = out.slice(0, lines);
  const last = kept[lines - 1];
  kept[lines - 1] = (last.length >= per ? last.slice(0, per - 1) : last) + "…";
  return kept;
}

/** The baselines of `n` lines of text centered in a block `h` tall. */
export function lineBaselines(h: number, n: number): number[] {
  const step = 14;
  const top = h / 2 - (n * step) / 2 + 10;
  return Array.from({ length: n }, (_, i) => top + i * step);
}

export interface Rect { x: number; y: number; w: number; h: number }

export interface EdgeGeometry {
  d: string;
  /** Near the start, for a decision's "yes" or "no". */
  start: { x: number; y: number };
  /** Near the end, for an influence's sign. */
  end: { x: number; y: number };
}

function cubic(p0: number[], p1: number[], p2: number[], p3: number[], t: number) {
  const u = 1 - t;
  const f = (i: number) => u * u * u * p0[i] + 3 * u * u * t * p1[i] + 3 * u * t * t * p2[i] + t * t * t * p3[i];
  return { x: f(0), y: f(1) };
}

/** An edge of a concept chart: from the bottom of one block to the top of the next when the
 * chart runs down, from side to side when it runs right or the blocks are beside each other,
 * and around the side for an edge back to an earlier step. A decision's branch (`branch`) to
 * a block below and to the right leaves from the decision's side. */
export function conceptEdge(a: Rect, b: Rect, dir: Direction, branch = false): EdgeGeometry {
  const acx = a.x + a.w / 2, acy = a.y + a.h / 2, bcx = b.x + b.w / 2, bcy = b.y + b.h / 2;
  const below = b.y >= a.y + a.h, above = b.y + b.h <= a.y;
  const right = b.x >= a.x + a.w, left = b.x + b.w <= a.x;
  let p0: number[], p1: number[], p2: number[], p3: number[];
  const vertical = (below || above) && (dir === "down" || !(right || left));
  if (dir === "down" && above && !(right || left)) {
    // Back up the sequence: out of the right side and around.
    const x = Math.max(a.x + a.w, b.x + b.w) + 50;
    p0 = [a.x + a.w, acy]; p1 = [x, acy]; p2 = [x, bcy]; p3 = [b.x + b.w, bcy];
  } else if (dir === "right" && left && !(below || above)) {
    // Back along the sequence: out of the bottom and around.
    const y = Math.max(a.y + a.h, b.y + b.h) + 50;
    p0 = [acx, a.y + a.h]; p1 = [acx, y]; p2 = [bcx, y]; p3 = [bcx, b.y + b.h];
  } else if (branch && dir === "down" && below && right) {
    // Below and to the right (a decision's second branch): out of the side, down into the top.
    p0 = [a.x + a.w, acy]; p1 = [bcx, acy]; p2 = [bcx, acy]; p3 = [bcx, b.y];
  } else if (branch && dir === "right" && right && below) {
    // To the right and below: out of the bottom, across into the side.
    p0 = [acx, a.y + a.h]; p1 = [acx, bcy]; p2 = [acx, bcy]; p3 = [b.x, bcy];
  } else if (branch && dir === "down" && below && !(right || left) && b.y - (a.y + a.h) > 80) {
    // A branch that skips the steps between, further down the same column: out of the side,
    // past them, into the side, so it isn't drawn through them.
    const x = Math.max(a.x + a.w, b.x + b.w) + 48;
    p0 = [a.x + a.w, acy]; p1 = [x, acy]; p2 = [x, bcy]; p3 = [b.x + b.w, bcy];
  } else if (branch && dir === "right" && right && !(below || above) && b.x - (a.x + a.w) > 80) {
    // The same across the page: out of the bottom, under them, into the bottom.
    const y = Math.max(a.y + a.h, b.y + b.h) + 48;
    p0 = [acx, a.y + a.h]; p1 = [acx, y]; p2 = [bcx, y]; p3 = [bcx, b.y + b.h];
  } else if (vertical) {
    const y0 = below ? a.y + a.h : a.y, y1 = below ? b.y : b.y + b.h;
    const c = Math.max(24, Math.abs(y1 - y0) / 2) * (below ? 1 : -1);
    p0 = [acx, y0]; p1 = [acx, y0 + c]; p2 = [bcx, y1 - c]; p3 = [bcx, y1];
  } else if (right || left) {
    const x0 = right ? a.x + a.w : a.x, x1 = right ? b.x : b.x + b.w;
    const c = Math.max(24, Math.abs(x1 - x0) / 2) * (right ? 1 : -1);
    p0 = [x0, acy]; p1 = [x0 + c, acy]; p2 = [x1 - c, bcy]; p3 = [x1, bcy];
  } else {
    // Overlapping blocks: a loop out of the right sides.
    const x = Math.max(a.x + a.w, b.x + b.w) + 40;
    p0 = [a.x + a.w, acy]; p1 = [x, acy]; p2 = [x, bcy]; p3 = [b.x + b.w, bcy];
  }
  return {
    d: `M${p0[0]} ${p0[1]}C${p1[0]} ${p1[1]} ${p2[0]} ${p2[1]} ${p3[0]} ${p3[1]}`,
    start: cubic(p0, p1, p2, p3, 0.22),
    end: cubic(p0, p1, p2, p3, 0.82),
  };
}

/** A side of a block, where a line of the concept chart joins it when the user chose one
 * (Ctrl and a drag of the line's end). */
export type Side = "top" | "right" | "bottom" | "left";
export const SIDES: Side[] = ["top", "right", "bottom", "left"];

/** The middle of a block's side, and the way out of the block there. */
export function sidePoint(r: Rect, side: Side): { x: number; y: number; nx: number; ny: number } {
  switch (side) {
    case "top": return { x: r.x + r.w / 2, y: r.y, nx: 0, ny: -1 };
    case "right": return { x: r.x + r.w, y: r.y + r.h / 2, nx: 1, ny: 0 };
    case "bottom": return { x: r.x + r.w / 2, y: r.y + r.h, nx: 0, ny: 1 };
    default: return { x: r.x, y: r.y + r.h / 2, nx: -1, ny: 0 };
  }
}

/** The side of `r` facing a point. */
export function facing(r: Rect, p: { x: number; y: number }): Side {
  const dx = (p.x - (r.x + r.w / 2)) / Math.max(1, r.w), dy = (p.y - (r.y + r.h / 2)) / Math.max(1, r.h);
  return Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? "right" : "left") : dy > 0 ? "bottom" : "top";
}

/** The side whose middle is nearest a point, within `reach`; none farther. */
export function nearestSide(r: Rect, p: { x: number; y: number }, reach: number): Side | null {
  let best: Side | null = null, dist = reach;
  for (const s of SIDES) {
    const q = sidePoint(r, s), dd = Math.hypot(q.x - p.x, q.y - p.y);
    if (dd <= dist) { best = s; dist = dd; }
  }
  return best;
}

/** A line joined at the sides chosen: out of `from`'s side and into `to`'s, each leaving
 * straight out of its side. A side not chosen is the one facing the other end. */
export function sidedEdge(a: Rect, b: Rect, from?: Side | null, to?: Side | null): EdgeGeometry {
  const ac = { x: a.x + a.w / 2, y: a.y + a.h / 2 }, bc = { x: b.x + b.w / 2, y: b.y + b.h / 2 };
  const s0 = sidePoint(a, from ?? facing(a, to ? sidePoint(b, to) : bc));
  const s1 = sidePoint(b, to ?? facing(b, from ? sidePoint(a, from) : ac));
  const c = Math.max(30, Math.hypot(s1.x - s0.x, s1.y - s0.y) / 3);
  const p0 = [s0.x, s0.y], p1 = [s0.x + s0.nx * c, s0.y + s0.ny * c], p2 = [s1.x + s1.nx * c, s1.y + s1.ny * c], p3 = [s1.x, s1.y];
  return {
    d: `M${p0[0]} ${p0[1]}C${p1[0]} ${p1[1]} ${p2[0]} ${p2[1]} ${p3[0]} ${p3[1]}`,
    start: cubic(p0, p1, p2, p3, 0.22),
    end: cubic(p0, p1, p2, p3, 0.82),
  };
}

/** A path's first and last points: where a line leaves and where it arrives. */
export function pathEnds(d: string): { from: { x: number; y: number }; to: { x: number; y: number } } | null {
  const n = (d.match(/-?\d+(?:\.\d+)?(?:e-?\d+)?/g) ?? []).map(Number);
  return n.length >= 4 ? { from: { x: n[0], y: n[1] }, to: { x: n[n.length - 2], y: n[n.length - 1] } } : null;
}

/** On a path of straight segments, the point `back` before its end along its last segment
 * (at most halfway along it). */
export function beforeEnd(d: string, back: number): { x: number; y: number } | null {
  const n = (d.match(/-?\d+(?:\.\d+)?(?:e-?\d+)?/g) ?? []).map(Number);
  if (n.length < 4) return null;
  const [x0, y0, x1, y1] = n.slice(-4);
  const len = Math.hypot(x1 - x0, y1 - y0);
  if (!len) return { x: x1, y: y1 };
  const t = Math.min(back, len / 2) / len;
  return { x: x1 - (x1 - x0) * t, y: y1 - (y1 - y0) * t };
}

function overlaps(a: Rect, b: Rect) {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

/** Where the block after `from` goes: one step on in the chart's direction, moved to the side
 * (a decision's second branch beside its first) until it is clear of the other blocks. */
export function nextPlace(from: Rect, h: number, dir: Direction, others: Rect[]): { x: number; y: number } {
  const pad = 8;
  let x = dir === "down" ? from.x : from.x + LANE;
  let y = dir === "down" ? from.y + STEP : from.y;
  for (let i = 0; i < 50; i++) {
    const r = { x: x - pad, y: y - pad, w: CONCEPT_WIDTH + 2 * pad, h: h + 2 * pad };
    if (!others.some((o) => overlaps(r, o))) break;
    if (dir === "down") x += LANE; else y += STEP;
  }
  return { x: Math.round(x / 8) * 8, y: Math.round(y / 8) * 8 };
}

export type LegendMark =
  | { shape: Shape; kind: ConceptKind }
  | { edge: ConceptEdgeKind }
  /** A block kind of a diagram read from code, drawn as a small box in its color. */
  | { code: string }
  /** A line between the lanes (route.ts): a step changing a state, or a value used. */
  | { route: "write" | "read" }
  /** A dashed line: only when a condition holds. */
  | { dashed: true }
  /** A mark on a block or edge of a concept chart. */
  | { glyph: ConceptMark };

export interface LegendItem { mark: LegendMark; label: string; x: number; y: number }

/** Width of a legend item: its mark, its label at about 6.3 px a character, and a gap. */
const itemWidth = (label: string) => 30 + Math.ceil(label.length * 6.3) + 14;
export const LEGEND_ROW = 20;

/** Places legend items in rows no wider than `maxWidth`. */
export function layoutLegend(marks: { mark: LegendMark; label: string }[], maxWidth = 640): { items: LegendItem[]; width: number; height: number } {
  const items: LegendItem[] = [];
  let x = 0, y = 0, width = 0;
  for (const m of marks) {
    const w = itemWidth(m.label);
    if (x > 0 && x + w > maxWidth) { x = 0; y += LEGEND_ROW; }
    items.push({ ...m, x, y });
    x += w;
    width = Math.max(width, x);
  }
  return { items, width, height: items.length ? y + LEGEND_ROW : 0 };
}

/** The legend marks of a concept chart: the shapes of the kinds it uses (every kind when it
 * has none yet) labeled by what they mean, then its kinds of edge, then the marks it uses. */
export function conceptLegend(c: ChartSettings, kinds: Set<ConceptKind>, edges: Set<ConceptEdgeKind>, used: Set<ConceptMark> = new Set()): { mark: LegendMark; label: string }[] {
  const marks: { mark: LegendMark; label: string }[] = [];
  for (const k of CONCEPT_KINDS) {
    if (kinds.size > 0 && !kinds.has(k)) continue;
    marks.push({ mark: { shape: shapeOf(c, k), kind: k }, label: CONCEPT_LABEL[k] });
  }
  const unit = c.timeUnit.trim() || "year";
  const edgeLabel: Record<ConceptEdgeKind, string> = {
    leadsTo: `Leads to (within a ${unit})`, yes: "Yes", no: "No", outcome: "Outcome (the answer on its line)", influences: "Influences (+ more, − less)",
  };
  for (const e of ["leadsTo", "yes", "no", "outcome", "influences"] as ConceptEdgeKind[]) {
    if (edges.has(e)) marks.push({ mark: { edge: e }, label: edgeLabel[e] });
  }
  for (const m of ["slider", "random"] as ConceptMark[]) {
    if (used.has(m)) marks.push({ mark: { glyph: m }, label: MARK_LABEL[m] });
  }
  return marks;
}

// ---- names Build code gives ----------------------------------------------------

/** The NetLogo name Build code derives from a block's name (`logos_project::flow::build`). */
export function nameFrom(label: string): string {
  const lower = label.trim().toLowerCase();
  let out = "";
  for (const c of lower) {
    if (/[\p{L}\p{N}_]/u.test(c)) out += c;
    else if (c === "'" || c === "\u2019") continue;
    else if (out && !out.endsWith("-")) out += "-";
  }
  out = out.replace(/^-+|-+$/g, "");
  if (/^[0-9]/.test(out)) out = `n-${out}`;
  return lower.endsWith("?") && out ? `${out}?` : out;
}

/** The singular Build code derives from a breed's plural (`logos_project::flow::build`). */
export function singularOf(plural: string): string {
  const irregular: Record<string, string> = { people: "person", children: "child", men: "man", women: "woman", mice: "mouse", geese: "goose" };
  for (const [p, s] of Object.entries(irregular)) {
    if (plural === p) return s;
    if (plural.endsWith(`-${p}`)) return plural.slice(0, -p.length) + s;
  }
  const n = plural.length;
  if (n > 3 && plural.endsWith("ies")) return `${plural.slice(0, -3)}y`;
  if (n > 3 && plural.endsWith("ves")) return `${plural.slice(0, -3)}f`;
  if (["sses", "shes", "ches", "xes", "zes"].some((e) => plural.endsWith(e))) return plural.slice(0, -2);
  if (n > 1 && plural.endsWith("s") && !plural.endsWith("ss")) return plural.slice(0, -1);
  return `a-${plural}`;
}
