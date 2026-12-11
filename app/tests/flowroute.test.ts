// Right-angle routing between the Flowchart's lanes: tracks in the channel, changes and uses apart, both directions.
import { test } from "node:test";
import assert from "node:assert/strict";
import { type Box, feedbackRoutes, outcomeEdges, routeEdges, shownEdges } from "../src/flow/route";
import { conceptLegend, nextOutcomeLabel } from "../src/flow/shapes";

const box = (x: number, y: number, w = 180, h = 36): Box => ({ x, y, w, h });
/** The corners of a path. */
const points = (d: string) => [...d.matchAll(/[ML](-?[\d.]+) (-?[\d.]+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
const rightAngles = (d: string) => points(d).every((p, i, ps) => i === 0 || p[0] === ps[i - 1][0] || p[1] === ps[i - 1][1]);

test("down the page: a step's changes and its uses run on tracks of their own in the channel", () => {
  const step = box(0, 100), later = box(0, 300), row = box(600, 140, 180, 22);
  const r = routeEdges([
    { key: "w", from: step, to: row, fromLane: "step", toLane: "state", step: "s" },
    { key: "r", from: row, to: step, fromLane: "state", toLane: "step", step: "s" },
    { key: "w2", from: later, to: row, fromLane: "step", toLane: "state", step: "t" },
  ], false, { from: 180, to: 600 });
  const w = points(r.get("w")!.d), u = points(r.get("r")!.d), w2 = points(r.get("w2")!.d);
  // A change leaves the step's side and ends on the row's near side, where its arrow is.
  assert.deepEqual(w[0], [180, 113]);
  assert.deepEqual(w[w.length - 1], [600, 151]);
  assert.equal(r.get("w")!.write, true);
  // A use runs the other way, so its arrow is at the step, and it isn't a change.
  assert.deepEqual(u[u.length - 1], [180, 123]);
  assert.equal(r.get("r")!.write, false);
  // Three tracks, in the order of the steps, apart from each other.
  const tracks = new Set([w[1][0], u[1][0], w2[1][0]]);
  assert.equal(tracks.size, 3);
  assert.ok(w[1][0] < w2[1][0]);
  for (const k of ["w", "r", "w2"]) assert.ok(rightAngles(r.get(k)!.d), k);
});

test("rows to outputs and inputs to steps are right-angle hops across the gap", () => {
  const r = routeEdges([
    { key: "o", from: box(600, 140, 180, 22), to: box(870, 300), fromLane: "state", toLane: "output" },
    { key: "i", from: box(-540, 0), to: box(0, 200), fromLane: "input", toLane: "step" },
    { key: "s", from: box(600, 140, 180, 22), to: box(600, 400, 180, 22), fromLane: "state", toLane: "state" },
  ], false, { from: 180, to: 600 });
  assert.deepEqual(points(r.get("o")!.d)[0], [780, 151]);
  assert.deepEqual(points(r.get("o")!.d).at(-1), [870, 318]);
  assert.deepEqual(points(r.get("i")!.d).at(-1), [0, 218]);
  // A state acting on another loops past the blocks' far side.
  assert.ok(points(r.get("s")!.d).some(([x]) => x > 780));
  for (const k of ["o", "i", "s"]) assert.ok(rightAngles(r.get(k)!.d), k);
});

test("across the page the routes are turned, and a row is reached from beside its block", () => {
  // Steps along the top, state blocks below them past the channel.
  const step = box(0, 0), row = box(400, 300, 180, 22);
  const r = routeEdges([{ key: "w", from: step, to: row, fromLane: "step", toLane: "state", step: "s" }], true, { from: 36, to: 300 });
  const p = points(r.get("w")!.d);
  assert.deepEqual(p[0], [85, 36]); // out of the step's bottom, a little before its middle
  assert.deepEqual(p.at(-1), [400, 311]); // into the row's left end
  assert.ok(p.some(([x]) => x === 392), "comes down beside the block");
  assert.ok(rightAngles(r.get("w")!.d));
});

test("lines to built steps and states are drawn to the chart's blocks, without doubling the chart's own", () => {
  const b = (id: string, kind: string, code?: string) => ({ id, kind, name: id, state: "bound", x: 0, y: 0, width: 180, height: 36, code } as unknown as import("../src/flow/types").Block);
  const e = (from: string, to: string, kind: string) => ({ from, to, kind, count: 1 } as import("../src/flow/types").Edge);
  const d = {
    blocks: [
      b("proc:GO", "process"), b("proc:WEATHER", "process"), b("concept:1", "process", "proc:WEATHER"),
      b("var:OBSERVER:RAIN", "variable"), b("concept:2", "state", "var:OBSERVER:RAIN"), b("metric:monitor:rain", "metric"),
    ],
    edges: [
      e("proc:GO", "proc:WEATHER", "calls"),
      e("proc:WEATHER", "var:OBSERVER:RAIN", "writes"),
      e("metric:monitor:rain", "var:OBSERVER:RAIN", "reads"),
      e("concept:1", "concept:2", "influences"),
    ],
    schedules: [], missing: [],
  };
  const shown = shownEdges(d).map((x) => `${x.from}>${x.to}:${x.kind}`);
  assert.deepEqual(shown, [
    "proc:GO>concept:1:calls",
    "metric:monitor:rain>concept:2:reads",
    "concept:1>concept:2:influences",
  ]);
});

test("a decision's outcomes leave from points of their own around the diamond, in the order of their blocks", () => {
  const dia = { x: 240, y: 0, w: 180, h: 84 };
  // Four outcomes in four lanes below, given out of order, and one back up the sequence.
  const to = [box(480, 200), box(0, 200), box(720, 200), box(240, 200), box(240, -300)];
  const g = outcomeEdges(dia, to.map((t, i) => ({ key: `k${i}`, to: t })), "down");
  assert.equal(g.get("k4"), null);
  const starts = ["k1", "k3", "k0", "k2"].map((k) => g.get(k)!.start);
  // Left to right as their blocks are, apart, and on the diamond's lower half.
  for (let i = 1; i < starts.length; i++) assert.ok(starts[i].x > starts[i - 1].x + 20, JSON.stringify(starts));
  for (const s of starts) assert.ok(s.y > dia.y + dia.h / 2, JSON.stringify(s));
  // Each ends at the top middle of its block.
  assert.deepEqual(g.get("k0")!.end, { x: 570, y: 200 });
  // Across the page: down the right half, top to bottom, into the blocks' left sides.
  const r = outcomeEdges(dia, [{ key: "a", to: box(600, 200) }, { key: "b", to: box(600, -100) }], "right");
  assert.ok(r.get("b")!.start.y < r.get("a")!.start.y);
  assert.ok(r.get("a")!.start.x > dia.x + dia.w / 2);
  assert.deepEqual(r.get("a")!.end, { x: 600, y: 218 });
});

test("outcomes are numbered past a decision's other answers, and the legend names them", () => {
  assert.equal(nextOutcomeLabel(["yes", "no"]), "outcome 3");
  assert.equal(nextOutcomeLabel(["expand", "outcome 3", "hold"]), "outcome 4");
  const marks = conceptLegend({ timeUnit: "year", direction: "down", shapes: {} }, new Set(["decision"]), new Set(["outcome"]));
  assert.ok(marks.some((m) => "edge" in m.mark && m.mark.edge === "outcome" && m.label.startsWith("Outcome")));
});

test("a step's influence on an earlier one runs back on its own track beside the flow", () => {
  const erosion = { x: 0, y: 100, w: 100, h: 40 };
  const between = { x: -30, y: 200, w: 160, h: 40 };
  const plow = { x: 0, y: 400, w: 100, h: 40 }, grass = { x: 200, y: 400, w: 100, h: 40 };
  const later = { x: 0, y: 600, w: 100, h: 40 };
  // Each line has its own copy of the step's box, as the chart gives them.
  const r = feedbackRoutes([
    { key: "grass", from: grass, to: { ...erosion } }, { key: "plow", from: plow, to: { ...erosion } }, { key: "down", from: erosion, to: later },
  ], [erosion, between, plow, grass, later], false);
  assert.ok(!r.has("down"), "a line on down the flow is drawn as before");
  const pts = (k: string) => [...r.get(k)!.d.matchAll(/[ML](-?[\d.]+) (-?[\d.]+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
  const [p, g] = [pts("plow"), pts("grass")];
  // Out of the bottom of its step, back beside everything it passes, into the earlier step's side.
  assert.deepEqual(p[0], [50, 440]);
  assert.deepEqual(g[0], [250, 440]);
  assert.ok(p[2][0] < -30 && g[2][0] < p[2][0], "the right-hand step's track is outside the other's");
  assert.ok(g[1][1] > p[1][1], "and passes under it");
  assert.ok(g[4][1] < p[4][1], "and comes in above it");
  assert.equal(p[4][0], 0);
  assert.deepEqual(r.get("plow")!.end, { x: 0, y: p[4][1] });
  // The signs stand on the lines' own tracks, one under another.
  const [mp, mg] = [r.get("plow")!.mark!, r.get("grass")!.mark!];
  assert.equal(mp.x, p[2][0]);
  assert.equal(mg.x, g[2][0]);
  assert.ok(Math.abs(mp.y - mg.y) >= 16);
});
