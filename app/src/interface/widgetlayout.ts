// Tidying the interface and finding a free place for a new widget.
// Pure functions over rectangles, so they can be tested without the app. The view never moves.
// The app has no layout grid (snap.ts only snaps edges while Shift-dragging), so the layout uses
// one margin and one gap, and every widget keeps its size.

export interface LayoutWidget { index: number; kind: string; x: number; y: number; width: number; height: number }
export interface Move { index: number; x: number; y: number }
export interface Box { x: number; y: number; width: number; height: number }

export const MARGIN = 10;
export const GAP = 10;
/** The least width of the left column, so two monitors fit side by side. */
export const MIN_COLUMN = 210;
/** How many of the widest plot fit across the plot area. */
export const PLOT_COLUMNS = 2;

export type Group = "control" | "monitor" | "plot" | "text" | "fixed";

const CONTROL_RANK: Record<string, number> = { button: 0, switch: 1, slider: 2, chooser: 3, input: 4 };
const TEXT_RANK: Record<string, number> = { output: 0, note: 1 };

/** The sizes the host gives a new widget (crates/logos-nlogox/src/widgets.rs, new_widget_xml). */
export const DEFAULT_SIZE: Record<string, { width: number; height: number }> = {
  button: { width: 90, height: 40 }, slider: { width: 170, height: 50 }, switch: { width: 150, height: 40 },
  chooser: { width: 150, height: 60 }, input: { width: 170, height: 60 }, monitor: { width: 100, height: 60 },
  plot: { width: 230, height: 160 }, output: { width: 250, height: 120 }, note: { width: 150, height: 40 },
};

/** The column a kind of widget belongs to. The view and kinds this module doesn't know stay where they are. */
export function groupOf(kind: string): Group {
  if (kind in CONTROL_RANK) return "control";
  if (kind === "monitor") return "monitor";
  if (kind === "plot") return "plot";
  if (kind in TEXT_RANK) return "text";
  return "fixed";
}

const right = (b: Box) => b.x + b.width;
const bottom = (b: Box) => b.y + b.height;
export const overlaps = (a: Box, b: Box) => a.x < right(b) && b.x < right(a) && a.y < bottom(b) && b.y < bottom(a);
const box = (w: LayoutWidget): Box => ({ x: w.x, y: w.y, width: w.width, height: w.height });
const rank = (w: LayoutWidget) => (groupOf(w.kind) === "control" ? CONTROL_RANK[w.kind] : groupOf(w.kind) === "text" ? TEXT_RANK[w.kind] : 0);
const byPlace = (a: LayoutWidget, b: LayoutWidget) => rank(a) - rank(b) || a.y - b.y || a.x - b.x || a.index - b.index;

interface Flow {
  x: number; y: number; maxRight: number;
  /** True when `next` should start a new row. */
  breaks?: (prev: LayoutWidget, next: LayoutWidget) => boolean;
}

/** Places `items` left to right in rows from (x, y), a new row when the next doesn't fit before
 * `maxRight` or `breaks` says so, sliding right of, then dropping below, anything in `blocked`. A
 * widget wider than the area still goes at its start. Each placed box is added to `blocked`. Every
 * drop goes strictly below a blocker or the row, so the loop ends. */
function flow(items: LayoutWidget[], f: Flow, blocked: Box[], out: Map<number, Move>) {
  const x0 = Math.max(0, Math.round(f.x));
  let cx = x0, cy = Math.max(0, Math.round(f.y)), rowBottom = cy, rowHas = false, slidBottom = cy;
  let prev: LayoutWidget | null = null;
  const newRow = (y: number) => { cx = x0; cy = y; rowBottom = y; slidBottom = y; rowHas = false; };
  const nextRowY = () => Math.max(rowBottom, slidBottom) + GAP;
  for (const it of items) {
    if (rowHas && prev && f.breaks?.(prev, it)) newRow(nextRowY());
    for (;;) {
      if (cx > x0 && cx + it.width > f.maxRight) { newRow(nextRowY()); continue; }
      const r = { x: cx, y: cy, width: it.width, height: it.height };
      const b = blocked.find((o) => overlaps(r, o));
      if (!b) break;
      slidBottom = Math.max(slidBottom, bottom(b));
      const nx = right(b) + GAP;
      if (nx + it.width <= f.maxRight) { cx = nx; continue; }
      newRow(Math.max(bottom(b), rowHas ? rowBottom : cy) + GAP);
    }
    blocked.push({ x: cx, y: cy, width: it.width, height: it.height });
    out.set(it.index, { index: it.index, x: cx, y: cy });
    cx += it.width + GAP;
    rowBottom = Math.max(rowBottom, cy + it.height);
    rowHas = true;
    prev = it;
  }
}

/** The new positions that tidy the widgets: the ones whose position changes. With a non-empty
 * `selection` only those widgets move (the others stay as obstacles); otherwise all but the view. */
export function tidy(widgets: LayoutWidget[], selection?: ReadonlySet<number> | null): Move[] {
  const sub = !!selection && selection.size > 0;
  const movable = widgets.filter((w) => groupOf(w.kind) !== "fixed" && (!sub || selection!.has(w.index)));
  if (!movable.length) return [];
  const still = widgets.filter((w) => !movable.includes(w));
  const blocked: Box[] = still.map(box);
  const view = widgets.find((w) => w.kind === "view");
  const of = (g: Group) => movable.filter((w) => groupOf(w.kind) === g).sort(byPlace);
  const stillOf = (g: Group) => still.filter((w) => groupOf(w.kind) === g);
  const leftOf = (g: Group, dflt: number) => Math.max(0, Math.min(dflt, ...stillOf(g).map((w) => w.x)));
  const out = new Map<number, Move>();

  const controls = of("control"), monitors = of("monitor"), plots = of("plot"), texts = of("text");
  // The left column: as wide as its widest control, never narrower than two monitors.
  const colX = leftOf("control", MARGIN);
  const widest = Math.max(MIN_COLUMN, ...[...controls, ...stillOf("control")].map((w) => w.width));
  // Beside a view that starts to its right, the column stops short of it; a wider control overflows from its start.
  const colW = view && view.x > colX + MIN_COLUMN ? Math.min(widest, view.x - GAP - colX) : widest;
  const inColumn = (w: LayoutWidget) => w.x < colX + colW && w.x + w.width > colX;
  flow(controls, { x: colX, y: MARGIN, maxRight: colX + colW, breaks: (a, b) => a.kind !== b.kind }, blocked, out);
  // Widgets left where they are count only when they are in the column (one far away must not push the rest off).
  const placedBottom = (ws: LayoutWidget[], base: number) => Math.max(base, ...ws.filter((w) => out.has(w.index) || inColumn(w))
    .map((w) => { const m = out.get(w.index); return (m ? m.y : w.y) + w.height; }));
  const columnBottom = placedBottom([...controls, ...stillOf("control")], MARGIN - GAP) + GAP;
  const monX = leftOf("monitor", colX);
  flow(monitors, { x: monX, y: columnBottom, maxRight: monX + colW }, blocked, out);
  const leftBottom = placedBottom([...monitors, ...stillOf("monitor")], columnBottom - GAP) + GAP;

  // Plots: right of the view, top level with it; with no view, right of the column.
  const plotStart = view ? right(view) + GAP : colX + colW + GAP;
  const plotX = Math.max(0, Math.min(plotStart, ...stillOf("plot").filter((w) => w.x >= plotStart - GAP).map((w) => w.x)));
  const plotW = Math.max(0, ...[...plots, ...stillOf("plot")].map((w) => w.width));
  flow(plots, { x: plotX, y: view ? view.y : MARGIN, maxRight: plotX + PLOT_COLUMNS * plotW + (PLOT_COLUMNS - 1) * GAP }, blocked, out);

  // Output and notes: under the view, within its width; with no view, under the left column.
  const textX = view ? view.x : colX;
  const textW = view ? view.width : colW;
  flow(texts, { x: textX, y: view ? bottom(view) + GAP : leftBottom, maxRight: textX + textW }, blocked, out);

  return movable.flatMap((w) => { const m = out.get(w.index); return m && (m.x !== w.x || m.y !== w.y) ? [m] : []; });
}

/** Where a new widget of `kind` goes: below the last widget of its group, else beside the group,
 * else the first free spot; inside `visible` when it can be; never over another widget. */
export function defaultPosition(kind: string, widgets: LayoutWidget[], visible?: Box | null, size?: { width: number; height: number }): { x: number; y: number } {
  const s = size ?? DEFAULT_SIZE[kind] ?? { width: 100, height: 50 };
  const g = groupOf(kind);
  const blocked = widgets.map(box);
  const view = widgets.find((w) => w.kind === "view");
  const members = widgets.filter((w) => groupOf(w.kind) === g);
  const lowest = (ws: LayoutWidget[]) => ws.reduce<LayoutWidget | null>((a, w) => (!a || bottom(w) > bottom(a) || (bottom(w) === bottom(a) && w.x > a.x) ? w : a), null);
  const cands: { x: number; y: number }[] = [];
  const last = lowest(members);
  if (last) {
    cands.push({ x: last.x, y: bottom(last) + GAP });
    cands.push({ x: Math.max(...members.map(right)) + GAP, y: Math.min(...members.map((w) => w.y)) });
  } else if (g === "control") {
    cands.push({ x: MARGIN, y: MARGIN });
  } else if (g === "monitor") {
    const controls = widgets.filter((w) => groupOf(w.kind) === "control");
    cands.push({ x: controls.length ? Math.min(...controls.map((w) => w.x)) : MARGIN, y: controls.length ? Math.max(...controls.map(bottom)) + GAP : MARGIN });
  } else if (g === "plot") {
    cands.push(view ? { x: right(view) + GAP, y: view.y } : { x: MARGIN, y: MARGIN });
  } else if (g === "text") {
    cands.push(view ? { x: view.x, y: bottom(view) + GAP } : { x: MARGIN, y: widgets.length ? Math.max(...widgets.map(bottom)) + GAP : MARGIN });
  }
  // First free spots in reading order: the corner, then beside and below every widget.
  const seeds = [{ x: MARGIN, y: MARGIN }, ...(visible ? [{ x: visible.x + MARGIN, y: visible.y + MARGIN }] : [])];
  const scan = [...seeds, ...widgets.flatMap((w) => [{ x: right(w) + GAP, y: w.y }, { x: w.x, y: bottom(w) + GAP },
    ...(visible ? [{ x: right(w) + GAP, y: visible.y + MARGIN }, { x: visible.x + MARGIN, y: bottom(w) + GAP }] : [])])]
    .map((p) => ({ x: Math.round(p.x), y: Math.round(p.y) }))
    .sort((a, b) => a.y - b.y || a.x - b.x);
  const free = (p: { x: number; y: number }) => !blocked.some((o) => overlaps({ x: p.x, y: p.y, ...s }, o));
  const inside = (p: { x: number; y: number }) => !visible || (p.x >= visible.x && p.y >= visible.y && p.x + s.width <= right(visible) && p.y + s.height <= bottom(visible));
  const all = [...cands, ...scan].map((p) => ({ x: Math.round(p.x), y: Math.round(p.y) })).filter((p) => p.x >= 0 && p.y >= 0);
  return all.find((p) => free(p) && inside(p)) ?? all.find(free)
    ?? { x: MARGIN, y: Math.round(widgets.length ? Math.max(...widgets.map(bottom)) : 0) + GAP };
}
