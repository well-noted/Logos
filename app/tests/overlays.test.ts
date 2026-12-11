// View overlays as the host sends them (overlay.rs, encode), decoded by frames.ts, and the
// particles that draw a vector overlay (overlays.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { decode } from "../src/view2d/frames";
import { BLEND, type Field, MotionGate, STILL_AFTER, VectorLayer, maxMagnitude, numberOption, particleCount, sampleField } from "../src/map/overlays";

/** The host's layout: a world of `bounds`, a description, and f32 columns. */
function overlayMessage(bounds: [number, number, number, number], description: object, columns: number[][]): ArrayBuffer {
  const bytes: number[] = [];
  const push = (n: number, f: (d: DataView) => void) => { const b = new DataView(new ArrayBuffer(n)); f(b); bytes.push(...new Uint8Array(b.buffer)); };
  bytes.push(3, 0, 0, 0, 0, 0, 0, 0);
  push(8, (d) => d.setBigUint64(0, 5n, true));
  push(8, (d) => d.setFloat64(0, 12, true));
  push(8, (d) => d.setFloat64(0, 0, true));
  for (const v of bounds) push(4, (d) => d.setInt32(0, v, true));
  const desc = [...new TextEncoder().encode(JSON.stringify(description))];
  while (desc.length % 4) desc.push(32);
  push(4, (d) => d.setUint32(0, desc.length, true));
  push(4, (d) => d.setUint32(0, columns.length, true));
  bytes.push(...desc);
  for (const c of columns) for (const v of c) push(4, (d) => d.setFloat32(0, v, true));
  return new Uint8Array(bytes).buffer;
}

test("an overlay message decodes into each overlay's columns", () => {
  const desc = {
    overlays: [
      { name: "wind", kind: "vector", options: { color: "white", show: "show-wind?" }, error: null, shown: false },
      { name: "dust", kind: "scalar", options: {}, error: "Nothing named DUST has been defined." },
    ],
    problems: [{ line: 4, message: "overlay odd: breeze isn't a kind" }],
  };
  const o = decode(overlayMessage([0, 1, 0, 0], desc, [[1, -0.5], [0, 2], [NaN, NaN]])).overlays!;
  assert.equal(o.seq, 5);
  assert.equal(o.ticks, 12);
  assert.deepEqual([o.pw, o.ph], [2, 1]);
  assert.deepEqual(o.overlays.map((d) => d.name), ["wind", "dust"]);
  assert.equal(o.overlays[0].shown, false, "the model's switch is off");
  assert.equal(o.columns[0].length, 2);
  assert.deepEqual([...o.columns[0][0]], [1, -0.5]);
  assert.deepEqual([...o.columns[0][1]], [0, 2]);
  assert.equal(o.columns[1].length, 1);
  assert.ok(Number.isNaN(o.columns[1][0][0]));
  assert.equal(o.problems[0].line, 4);
});

test("an empty overlay message clears the overlays", () => {
  const o = decode(overlayMessage([0, -1, 0, -1], { overlays: [], problems: [] }, [])).overlays!;
  assert.equal(o.overlays.length, 0);
  assert.deepEqual([o.pw, o.ph], [0, 0]);
});

/** A 3 by 2 world from (0, 0) to (2, 1); rows from the top. */
function field(u: number[], v: number[]): Field {
  return { minPx: 0, maxPy: 1, pw: 3, ph: 2, u, v };
}

test("the field is read between patch centers", () => {
  // u is pxcor, v is pycor.
  const f = field([0, 1, 2, 0, 1, 2], [1, 1, 1, 0, 0, 0]);
  assert.deepEqual(sampleField(f, 1, 1), [1, 1]);
  assert.deepEqual(sampleField(f, 0.5, 0.5), [0.5, 0.5]);
  assert.deepEqual(sampleField(f, 1.25, 0.25), [1.25, 0.25]);
  // Beyond the outer patch centers, the edge's value; outside the world, nothing.
  assert.deepEqual(sampleField(f, -0.4, 1.4), [0, 1]);
  assert.equal(sampleField(f, -0.6, 0), null);
  assert.equal(sampleField(f, 0, 1.6), null);
});

test("where a neighbor has no value, the nearest patch's", () => {
  const f = field([1, NaN, 1, 1, 1, 1], [0, NaN, 0, 0, 0, 0]);
  assert.deepEqual(sampleField(f, 0.2, 1), [1, 0]);
  assert.equal(sampleField(f, 0.8, 1), null);
});

test("options and particle counts", () => {
  assert.equal(numberOption({ speed: "3" }, "speed", 6), 3);
  assert.equal(numberOption({ speed: "fast" }, "speed", 6), 6);
  assert.equal(numberOption({ speed: "-1" }, "speed", 6), 6);
  assert.equal(numberOption({}, "speed", 6), 6);
  assert.equal(particleCount({}, 33 * 33), 545);
  assert.equal(particleCount({ particles: "10" }, 1000), 4000);
  assert.equal(maxMagnitude([3, 0], [4, 1]), 5);
});

/** Numbers from a fixed sequence, for particles that start in known places. */
function seq(...xs: number[]): () => number {
  let i = 0;
  return () => xs[i++ % xs.length];
}

test("particles move with the field at the speed option, at any frame rate", () => {
  // A wind of 2 east everywhere; with max 2, a particle moves `speed` patches a second.
  const f = field([2, 2, 2, 2, 2, 2], [0, 0, 0, 0, 0, 0]);
  const layer = new VectorLayer({ speed: "1.2" }, 1, seq(0.2, 0.5, 0.9, 0));
  layer.setField(f);
  assert.equal(layer.max, 2);
  const x = layer.xs[0], y = layer.ys[0];
  let moved = 0;
  for (let i = 0; i < 30; i++) moved += layer.step(1 / 60).reduce((a, s) => a + (s.x1 - s.x0), 0);
  assert.ok(Math.abs(moved - 0.6) < 1e-9, `${moved}`);
  assert.ok(Math.abs(layer.xs[0] - (x + 0.6)) < 1e-9);
  assert.equal(layer.ys[0], y);
});

test("north is up: a positive y part moves particles to higher pycor", () => {
  const layer = new VectorLayer({}, 1, seq(0.5, 0.5, 0.9, 0));
  layer.setField(field([0, 0, 0, 0, 0, 0], [1, 1, 1, 1, 1, 1]));
  const [s] = layer.step(0.05);
  assert.ok(s.y1 > s.y0 && s.x1 === s.x0);
  assert.equal(s.strength, 1);
});

test("a particle starts again where the field is calm, outside the world, or when old", () => {
  const layer = new VectorLayer({}, 1, seq(0.5, 0.5, 0.1, 0));
  layer.setField(field([0, 0, 0, 0, 0, 0], [0, 0, 0, 0, 0, 0]));
  assert.equal(layer.step(1 / 60).length, 0);
  layer.setField(field([1, 1, 1, 1, 1, 1], [0, 0, 0, 0, 0, 0]));
  layer.xs[0] = 2.49;
  layer.ages[0] = 0;
  layer.step(0.1);
  layer.step(0.1);
  assert.ok(layer.xs[0] <= 2.5, "back in the world");
  layer.ages[0] = 10;
  assert.equal(layer.step(1 / 60).length, 0);
  assert.equal(layer.ages[0], 0);
});

test("a new sample of the same world blends in rather than jumping", () => {
  const layer = new VectorLayer({ max: "1" }, 1, seq(0.5, 0.5, 0.9, 0));
  layer.setField(field([1, 1, 1, 1, 1, 1], [0, 0, 0, 0, 0, 0]));
  layer.setField(field([0, 0, 0, 0, 0, 0], [1, 1, 1, 1, 1, 1]));
  // Right after the new sample, still mostly east.
  let at = sampleField(layer.current()!, 1, 0.5)!;
  assert.deepEqual(at, [1, 0]);
  layer.step(BLEND / 2);
  at = sampleField(layer.current()!, 1, 0.5)!;
  assert.ok(Math.abs(at[0] - 0.5) < 1e-6 && Math.abs(at[1] - 0.5) < 1e-6, `${at}`);
  layer.step(BLEND);
  assert.deepEqual(sampleField(layer.current()!, 1, 0.5), [0, 1]);
});

test("samples that come quicker blend in quicker", () => {
  const layer = new VectorLayer({ max: "1" }, 1, seq(0.5, 0.5, 0.9, 0));
  layer.blendTime = 0.1;
  layer.setField(field([1, 1, 1, 1, 1, 1], [0, 0, 0, 0, 0, 0]));
  layer.setField(field([0, 0, 0, 0, 0, 0], [1, 1, 1, 1, 1, 1]));
  layer.step(0.1);
  assert.deepEqual(sampleField(layer.current()!, 1, 0.5), [0, 1]);
});

test("a world of another size starts over without blending", () => {
  const layer = new VectorLayer({}, 4, seq(0.25, 0.75, 0.5));
  layer.setField(field([1, 1, 1, 1, 1, 1], [0, 0, 0, 0, 0, 0]));
  layer.setField({ minPx: -5, maxPy: 5, pw: 11, ph: 11, u: new Array(121).fill(0), v: new Array(121).fill(1) });
  assert.deepEqual(sampleField(layer.current()!, 0, 0), [0, 1]);
  for (let i = 0; i < 4; i++) assert.ok(layer.xs[i] >= -5.5 && layer.xs[i] <= 5.5);
});

test("the streaks move while the model runs and stop as soon as it stops", () => {
  const g = new MotionGate(true);
  assert.equal(g.sampled(1000, true), "move");
  assert.equal(g.move(1 / 60), true);
  g.setRunning(false, 2000);
  assert.equal(g.move(1 / 60), false, "no motion left over from the run's samples");
  // The run's last sample, just after it stopped, leaves the picture as it is.
  assert.equal(g.sampled(2200, true), "keep");
  assert.equal(g.move(1 / 60), false);
  // Started again: they move at once, before any sample.
  g.setRunning(true, 5000);
  assert.equal(g.move(1 / 60), true);
});

test("go once while stopped moves the streaks for a moment, then they hold still", () => {
  const g = new MotionGate(false);
  assert.equal(g.move(1 / 60), false);
  assert.equal(g.sampled(10_000, true), "move");
  let moved = 0;
  while (g.move(0.1)) moved += 0.1;
  assert.ok(Math.abs(moved - STILL_AFTER) < 0.11, `${moved}`);
});

test("setup while stopped shows the new field still, without moving the streaks", () => {
  const g = new MotionGate(false);
  assert.equal(g.sampled(10_000, false), "still");
  assert.equal(g.move(1 / 60), false);
});

test("a still picture draws trails along the field without moving the particles", () => {
  const layer = new VectorLayer({ max: "1", speed: "4" }, 1, seq(0.5, 0.5, 0.9, 0));
  layer.setField(field([1, 1, 1, 1, 1, 1], [0, 0, 0, 0, 0, 0]));
  layer.ages[0] = 1;
  const x = layer.xs[0], y = layer.ys[0];
  const [s] = layer.trails(0.25);
  assert.deepEqual([s.x1, s.y1], [x, y]);
  assert.ok(Math.abs(s.x0 - (x - 1)) < 1e-9 && s.y0 === y, `${s.x0}`);
  assert.deepEqual([layer.xs[0], layer.ys[0]], [x, y]);
});
