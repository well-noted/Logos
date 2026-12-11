import { test } from "node:test";
import assert from "node:assert/strict";
import { distToSegment, drawnSegments, linkDistance, pickLink, type WorldBox } from "../src/view2d/linkpick";
import { MAX_CANDIDATES, PointGrid, cellFor, nearestBrute, pickRadius } from "../src/view2d/pickgrid";

const WORLD: WorldBox = { minPxcor: -16, maxPxcor: 16, minPycor: -16, maxPycor: 16, wrapX: true, wrapY: true };

test("distance to a segment, no wrap", () => {
  assert.ok(Math.abs(distToSegment(5, 0.3, 0, 0, 10, 0) - 0.3) < 1e-12);
  assert.equal(distToSegment(12, 0, 0, 0, 10, 0), 2);
  assert.equal(distToSegment(3, 4, 1, 1, 1, 1), Math.hypot(2, 3));
});

test("a link across the edge of a wrapping world is drawn as two pieces, 3 long in all", () => {
  const segs = drawnSegments([15, 0], [-15, 0], WORLD);
  assert.deepEqual(segs, [[15, 0, 18, 0], [-18, 0, -15, 0]]);
  assert.equal(linkDistance([16.4, 0], [15, 0], [-15, 0], WORLD), 0);
  assert.equal(linkDistance([0, 0], [15, 0], [-15, 0], WORLD), 15);
});

test("the same link in a world that does not wrap is the long way across", () => {
  const flat = { ...WORLD, wrapX: false, wrapY: false };
  assert.deepEqual(drawnSegments([15, 0], [-15, 0], flat), [[15, 0, -15, 0]]);
  assert.equal(linkDistance([0, 0], [15, 0], [-15, 0], flat), 0);
});

test("a link wraps in y the same way", () => {
  assert.deepEqual(drawnSegments([0, -15], [0, 15], WORLD), [[0, -15, 0, -18], [0, 18, 0, 15]]);
});

test("the link nearest the pointer is picked, hidden and lost-end links are passed over", () => {
  const pos = new Map<number, [number, number]>([[0, [0, 0]], [1, [10, 0]], [2, [0, 5]]]);
  const links = { n: 3, end1: [0, 0, 0], end2: [1, 2, 9], hidden: [0, 0, 0] };
  const at = (w: number) => pos.get(w) ?? null;
  assert.equal(pickLink([5, 0.2], links, at, WORLD, 0.5), 0);
  assert.equal(pickLink([0.1, 3], links, at, WORLD, 0.5), 1);
  assert.equal(pickLink([5, 2], links, at, WORLD, 0.5), null);
  assert.equal(pickLink([5, 0.2], { ...links, hidden: [1, 0, 0] }, at, WORLD, 0.5), null);
});

function lcg(seed: number) { let s = seed >>> 0; return () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296); }

test("10,000 turtles: every pick looks at no more than 256 of them and agrees with a search of all of them", () => {
  const rnd = lcg(1935), n = 10000, size = 400;
  const xs = new Float32Array(n), ys = new Float32Array(n);
  for (let i = 0; i < n; i++) { xs[i] = rnd() * size; ys[i] = rnd() * size; }
  const grid = new PointGrid(xs, ys, 0, 0, size, size, cellFor(size * size));
  const patchPixels = 4, r = 8 / patchPixels;
  let hits = 0;
  for (let k = 0; k < 1000; k++) {
    // Half the picks are on a turtle, so the agreement is checked where something is found.
    const i = Math.floor(rnd() * n);
    const x = k % 2 ? xs[i] + (rnd() - 0.5) : rnd() * size, y = k % 2 ? ys[i] + (rnd() - 0.5) : rnd() * size;
    const got = grid.near(x, y, r);
    assert.ok(got.length <= MAX_CANDIDATES);
    const want = nearestBrute(xs, ys, x, y, r);
    assert.equal(got[0] ?? null, want);
    if (want !== null) hits++;
  }
  assert.ok(hits > 300);
});

test("a crowd is cut to the 256 nearest", () => {
  const n = 2000, xs = new Float32Array(n), ys = new Float32Array(n);
  const rnd = lcg(7);
  for (let i = 0; i < n; i++) { xs[i] = 10 + rnd(); ys[i] = 10 + rnd(); }
  const grid = new PointGrid(xs, ys, 0, 0, 20, 20, 4);
  const got = grid.near(10.5, 10.5, 2);
  assert.equal(got.length, MAX_CANDIDATES);
  assert.equal(got[0], nearestBrute(xs, ys, 10.5, 10.5, 2));
});

test("a finger reaches farther than a mouse", () => {
  assert.equal(pickRadius("touch"), 20);
  assert.equal(pickRadius("mouse"), 8);
  assert.equal(pickRadius("pen"), 8);
  const fifteen = 15;
  assert.ok(fifteen <= pickRadius("touch") && fifteen > pickRadius("mouse"));
});

test("a bigger world gets bigger buckets", () => {
  assert.equal(cellFor(400 * 400), 4);
  assert.equal(cellFor(1001 * 1001), 8);
});
