// Plot data a full set, then changes that add points, reset a pen or remove one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { applyPlots, drawLine, drawPens, penColor, type PlotData, type PlotPen } from "../src/interface/plots";

const pen = (name: string, points: [number, number][], reset = false): PlotPen => ({
  name, color: 0xffd73229, mode: 0, interval: 1, hidden: false, inLegend: true, temporary: false, reset,
  points: points.map(([x, y]) => [x, y, true, 0xffd73229] as [number, number, boolean, number]),
});
const plot = (pens: PlotPen[], extra: Partial<PlotData> = {}): PlotData =>
  ({ name: "Noise", xMin: 0, xMax: 10, yMin: 0, yMax: 100, pens, ...extra });

test("changes add points to what is there", () => {
  let p = applyPlots(new Map(), true, [plot([pen("a", [[0, 1]])])]);
  p = applyPlots(p, false, [plot([pen("a", [[1, 2], [2, 3]])], { removedPens: [] })]);
  assert.deepEqual(p.get("Noise")!.pens[0].points.map((q) => q[1]), [1, 2, 3]);
});

test("a reset pen starts again, and removed pens go", () => {
  let p = applyPlots(new Map(), true, [plot([pen("a", [[0, 1], [1, 2]]), pen("temp", [[0, 5]])])]);
  p = applyPlots(p, false, [plot([pen("a", [], true)], { yMax: 50, removedPens: ["temp"] })]);
  const n = p.get("Noise")!;
  assert.equal(n.pens.length, 1);
  assert.deepEqual(n.pens[0].points, []);
  assert.equal(n.yMax, 50);
});

test("the earlier map is left as it was", () => {
  const first = applyPlots(new Map(), true, [plot([pen("a", [[0, 1]])])]);
  applyPlots(first, false, [plot([pen("a", [[1, 2]])], { removedPens: [] })]);
  assert.equal(first.get("Noise")!.pens[0].points.length, 1);
});

test("pen colors drop the alpha byte", () => {
  assert.equal(penColor(0xffd73229), "#d73229");
  assert.equal(penColor(0xff000000), "#000000");
});

// Drawing a long run: a line pen is one path per color with at most a few vertices per pixel, so a
// long run's plot does not slow the page (a stroke per segment, or every point redrawn on each
// update, would).
type Op = [string, ...number[]];
function recorder() {
  const ops: Op[] = [];
  const ctx = new Proxy({} as Record<string, unknown>, {
    get: (_t, k: string) => (...a: number[]) => { ops.push([k, ...a]); },
    set: (_t, k: string, v) => { ops.push([`set ${k}=${v}` as string]); return true; },
  }) as unknown as CanvasRenderingContext2D;
  return { ctx, ops, count: (k: string) => ops.filter((o) => o[0] === k).length };
}
const line = (n: number, f: (i: number) => [number, boolean, number]) =>
  Array.from({ length: n }, (_, i) => { const [y, down, c] = f(i); return [i, y, down, c] as [number, number, boolean, number]; });

test("a long line pen is one stroke, with vertices bounded by the plot's width", () => {
  const r = recorder();
  const width = 300;
  const n = 100_000;
  const pts = line(n, (i) => [Math.sin(i / 50) * 40 + 50, true, 0xff0000ff]);
  drawLine(r.ctx, pts, (x) => (x / n) * width, (y) => 100 - y);
  assert.equal(r.count("stroke"), 1);
  assert.equal(r.count("beginPath"), 1);
  assert.ok(r.count("lineTo") <= 3 * (width + 1), `lineTo ${r.count("lineTo")}`);
  // The column's extremes are kept: the path reaches the top and bottom of the sine.
  const ys = r.ops.filter((o) => o[0] === "lineTo").map((o) => o[2]);
  assert.ok(Math.min(...ys) < 10.5 && Math.max(...ys) > 89.5);
});

test("short pens draw every segment, colored by the point it ends at", () => {
  const r = recorder();
  const pts = line(4, (i) => [i, true, i < 2 ? 0xffff0000 : 0xff00ff00]);
  drawLine(r.ctx, pts, (x) => x * 10, (y) => y * 10);
  // Point 0 starts; 1 in red; 2 and 3 in green, each a path of its own color starting where the last ended.
  assert.deepEqual(r.ops.filter((o) => o[0] !== "set strokeStyle=#ff0000" && o[0] !== "set strokeStyle=#00ff00"), [
    ["beginPath"], ["moveTo", 0, 0], ["lineTo", 10, 10], ["stroke"],
    ["beginPath"], ["moveTo", 10, 10], ["lineTo", 20, 20], ["lineTo", 30, 30], ["stroke"],
  ]);
  assert.equal(r.count("set strokeStyle=#ff0000"), 1);
  assert.equal(r.count("set strokeStyle=#00ff00"), 1);
});

test("a pen lifted leaves a gap and keeps one path", () => {
  const r = recorder();
  const pts = line(5, (i) => [0, i !== 2, 0xff000000]);
  drawLine(r.ctx, pts, (x) => x * 10, (y) => y);
  assert.deepEqual(r.ops.filter((o) => !o[0].startsWith("set ")), [
    ["beginPath"], ["moveTo", 0, 0], ["lineTo", 10, 0], ["moveTo", 20, 0], ["lineTo", 30, 0], ["lineTo", 40, 0], ["stroke"],
  ]);
});

test("drawPens on a plot with 100,000 points per pen strokes once per pen", () => {
  const r = recorder();
  const many = (name: string, c: number): PlotPen => ({ ...pen(name, []), color: c, points: line(100_000, (i) => [i % 97, true, c]) });
  drawPens(r.ctx, plot([many("sheep", 0xff00ff00), many("wolves", 0xffff0000)], { xMax: 100_000 }), 0, 0, 400, 200);
  assert.equal(r.count("stroke"), 2);
  assert.ok(r.count("lineTo") <= 2 * 3 * 402);
});

test("drawing leaves a long run's plot data complete and unchanged", () => {
  // 200,000 ticks in update-sized pieces, as a long Wolf Sheep run sends them; drawn after each.
  const all: [number, number, boolean, number][] = [];
  let p = applyPlots(new Map(), true, [plot([pen("sheep", [])], { xMax: 200_000 })]);
  const r = recorder();
  for (let start = 0; start < 200_000; start += 5_000) {
    const chunk = line(5_000, (i) => [((start + i) * 7919) % 1000, (start + i) % 13 !== 0, 0xff00ff00 + ((start + i) % 3)])
      .map(([x, y, d, c]) => [x + start, y, d, c] as [number, number, boolean, number]);
    all.push(...chunk.map((q) => [...q] as [number, number, boolean, number]));
    p = applyPlots(p, false, [plot([{ ...pen("sheep", []), points: chunk }], { xMax: 200_000, removedPens: [] })]);
    drawPens(r.ctx, p.get("Noise")!, 0, 0, 400, 200);
  }
  assert.deepEqual(p.get("Noise")!.pens[0].points, all);
});

test("an empty plot says why: the engine does not know it yet, or no tick has added a point", async () => {
  const { plotWaitingText } = await import("../src/interface/plots");
  assert.match(plotWaitingText(undefined)!, /Click Apply/);
  assert.equal(plotWaitingText(plot([pen("a", [])])), "Waiting for the first tick");
  assert.equal(plotWaitingText(plot([pen("a", [[0, 1]])])), null);
});
