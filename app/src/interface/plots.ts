// Plot data from the bridge: every plot once with `full`, then the changes as runs and
// commands add points. Kept outside the widget list so a run's points never touch the model
// document.

import { signal } from "@preact/signals";

export interface PlotPen {
  name: string; color: number; mode: number; interval: number; hidden: boolean;
  inLegend: boolean; temporary: boolean; reset: boolean;
  /** x, y, pen down, ARGB color. */
  points: [number, number, boolean, number][];
}

export interface PlotData {
  name: string; xMin: number; xMax: number; yMin: number; yMax: number;
  autoPlotX?: boolean; autoPlotY?: boolean; legend?: boolean;
  pens: PlotPen[];
  removedPens?: string[];
}

/** Plots by name, for the open model. Replaced (not mutated) on each change. */
export const plotData = signal<Map<string, PlotData>>(new Map());

/** Applies a `model-plots` event: everything (`full`) or the changes since the last one. */
export function applyPlots(current: Map<string, PlotData>, full: boolean, plots: PlotData[]): Map<string, PlotData> {
  if (full) return new Map(plots.map((p) => [p.name, { ...p, pens: p.pens.map((pen) => ({ ...pen })) }]));
  const next = new Map(current);
  for (const change of plots) {
    const before = next.get(change.name);
    const pens = new Map((before?.pens ?? []).map((p) => [p.name, p]));
    for (const name of change.removedPens ?? []) pens.delete(name);
    for (const pen of change.pens) {
      const old = pens.get(pen.name);
      const points = pen.reset || !old ? pen.points : old.points.concat(pen.points);
      pens.set(pen.name, { ...pen, points });
    }
    next.set(change.name, {
      ...(before ?? { name: change.name, pens: [] }),
      xMin: change.xMin, xMax: change.xMax, yMin: change.yMin, yMax: change.yMax,
      pens: [...pens.values()],
    });
  }
  return next;
}

export function clearPlots() {
  plotData.value = new Map();
}

/**
 * What an empty plot says so it does not look broken: the engine may not know the plot yet (a plot added to a model that is
 * open is drawn after Apply gives the model its plots), or knows it and has no point yet (the first tick adds one).
 */
export function plotWaitingText(data: PlotData | undefined): string | null {
  if (!data) return "Click Apply to draw this plot";
  if (data.pens.every((p) => p.points.length === 0)) return "Waiting for the first tick";
  return null;
}

/** "#rrggbb" for an ARGB color. */
export function penColor(argb: number): string {
  return `#${((argb >>> 0) & 0xffffff).toString(16).padStart(6, "0")}`;
}

/** Draws a plot's pens into the plotting area (x0, y0)-(x1, y1) of a canvas: lines, bars or
 * points, as NetLogo's pen modes 0, 1 and 2. */
export function drawPens(ctx: CanvasRenderingContext2D, p: PlotData, x0: number, y0: number, x1: number, y1: number) {
  const sx = (x: number) => x0 + ((x - p.xMin) / (p.xMax - p.xMin || 1)) * (x1 - x0);
  const sy = (y: number) => y1 - ((y - p.yMin) / (p.yMax - p.yMin || 1)) * (y1 - y0);
  ctx.save();
  ctx.beginPath();
  ctx.rect(x0, y0, x1 - x0, y1 - y0);
  ctx.clip();
  for (const pen of p.pens) {
    if (pen.hidden || pen.points.length === 0) continue;
    if (pen.mode === 1) {
      const w = Math.max(1, Math.abs(sx(p.xMin + pen.interval) - sx(p.xMin)));
      let color = -1;
      for (const [x, y, down, c] of pen.points) {
        if (!down) continue;
        if (c !== color) { color = c; ctx.fillStyle = penColor(c); }
        const top = Math.min(sy(y), sy(0)), h = Math.abs(sy(y) - sy(0));
        ctx.fillRect(sx(x), top, w, Math.max(1, h));
      }
    } else if (pen.mode === 2) {
      let color = -1;
      for (const [x, y, down, c] of pen.points) {
        if (!down) continue;
        if (c !== color) { color = c; ctx.fillStyle = penColor(c); }
        ctx.fillRect(sx(x) - 1, sy(y) - 1, 2, 2);
      }
    } else {
      ctx.lineWidth = 1;
      drawLine(ctx, pen.points, sx, sy);
    }
  }
  ctx.restore();
}

/** Draws a line pen: a segment ends at each point whose pen is down, in that point's color.
 * Segments of one color go in one path, stroked once. Where several points fall in one pixel
 * column, the path goes through the column's lowest and highest points and its last one, so a
 * long run draws in time that follows the plot's width, not its number of points, and looks
 * the same. The points themselves are all kept (export, the plot's data). */
export function drawLine(
  ctx: CanvasRenderingContext2D,
  points: PlotPen["points"],
  sx: (x: number) => number,
  sy: (y: number) => number,
) {
  let color = -1;
  let open = false; // a path has been begun and not stroked
  let column = NaN; // the pixel column points are gathered in
  let lo = 0, hi = 0, lastX = 0, lastY = 0; // that column's lowest, highest and last point
  let gathered = 0; // points gathered in it since the path's last vertex
  let prevX = NaN, prevY = NaN;
  const flush = () => {
    if (gathered > 1) {
      // Lowest and highest first (screen y grows downward), then the last point.
      ctx.lineTo(lastX, hi);
      ctx.lineTo(lastX, lo);
      ctx.lineTo(lastX, lastY);
    } else if (gathered === 1) {
      ctx.lineTo(lastX, lastY);
    }
    gathered = 0;
  };
  const stroke = () => {
    flush();
    if (open) ctx.stroke();
    open = false;
  };
  for (const [x, y, down, c] of points) {
    const px = sx(x), py = sy(y);
    if (!down || Number.isNaN(prevX)) {
      // The pen moved without drawing (or this is the first point): the next segment starts here.
      flush();
      if (open) ctx.moveTo(px, py);
      prevX = px; prevY = py; column = NaN;
      continue;
    }
    if (c !== color || !open) {
      stroke();
      color = c;
      ctx.strokeStyle = penColor(c);
      ctx.beginPath();
      ctx.moveTo(prevX, prevY);
      open = true;
      column = NaN;
    }
    const col = Math.floor(px);
    if (col !== column) {
      flush();
      column = col;
      lo = hi = py;
    } else {
      if (py > lo) lo = py;
      if (py < hi) hi = py;
    }
    lastX = px; lastY = py;
    gathered++;
    prevX = px; prevY = py;
  }
  stroke();
}
