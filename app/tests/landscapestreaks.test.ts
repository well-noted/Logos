// The 3D view's streaks (landscape/streaks.ts): a vector overlay's particles as ribbons
// carried a little above the terrain.
import { test } from "node:test";
import assert from "node:assert/strict";
import { RIBBON_COLORS, RIBBON_POSITIONS, ribbonIndices, streakSize, writeRibbons, type StreakGround } from "../src/landscape/streaks";
import type { Segment } from "../src/map/overlays";

/** A 4 by 3 terrain from (-1, -1) to (2, 1) that rises 10 for each column to the east, drawn at half height. */
const world = { minPx: -1, maxPy: 1, pw: 4, ph: 3 };
const ground: StreakGround = { heights: Float32Array.from([0, 10, 20, 30, 0, 10, 20, 30, 0, 10, 20, 30]), w: 4, h: 3, low: 0, factor: 0.5 };
const size = { width: 0.2, lift: 0.25 };
const seg = (x0: number, y0: number, x1: number, y1: number, strength = 1): Segment => ({ x0, y0, x1, y1, strength });

function ribbons(segments: Segment[], opacity = 1, g = ground) {
  const positions = new Float32Array(8 * RIBBON_POSITIONS), colors = new Float32Array(8 * RIBBON_COLORS);
  const n = writeRibbons(segments, world, g, [0.5, 0.25, 0.125], opacity, size, positions, colors);
  return { n, positions: [...positions.slice(0, n * RIBBON_POSITIONS)], colors: [...colors.slice(0, n * RIBBON_COLORS)] };
}

test("a streak is a ribbon carried over the ground at a small height", () => {
  // From patch (0, 1) east to patch (1, 1): the top row, columns 1 to 2, heights 10 to 20.
  const { n, positions } = ribbons([seg(0, 1, 1, 1)]);
  assert.equal(n, 1);
  // The scene's middle is the terrain's: x is the column less 1.5, z the row (from the top) less 1.
  const near = (a: number[], b: number[]) => a.every((v, i) => Math.abs(v - b[i]) < 1e-6);
  assert.ok(near(positions.slice(0, 3), [-0.5, 10 * 0.5 + 0.25, -1.1]), `${positions.slice(0, 3)}`);
  assert.ok(near(positions.slice(3, 6), [-0.5, 5.25, -0.9]), `${positions.slice(3, 6)}`);
  assert.ok(near(positions.slice(6, 9), [0.5, 20 * 0.5 + 0.25, -1.1]), `${positions.slice(6, 9)}`);
  assert.ok(near(positions.slice(9, 12), [0.5, 10.25, -0.9]), `${positions.slice(9, 12)}`);
});

test("north is up the terrain: a streak toward higher pycor goes to a lower row", () => {
  const { positions } = ribbons([seg(0, -1, 0, 0)]);
  // Tail at the bottom row (z = +1), head at the middle row (z = 0), as wide as the size says.
  assert.ok(Math.abs(positions[2] - 1) < 1e-6 && Math.abs(positions[8]) < 1e-6);
  assert.ok(Math.abs(Math.abs(positions[3] - positions[0]) - 0.2) < 1e-6);
});

test("a streak is clear at its tail and as strong as the field at its head", () => {
  const { colors } = ribbons([seg(0, 0, 1, 0, 1), seg(0, 0, 1, 0, 0.5)], 0.6);
  const corner = (r: number, k: number) => colors.slice(r * 16 + k * 4, r * 16 + k * 4 + 4);
  for (const k of [0, 1]) assert.deepEqual(corner(0, k), [0.5, 0.25, 0.125, 0]);
  for (const k of [2, 3]) assert.ok(Math.abs(corner(0, k)[3] - 0.6) < 1e-6);
  // Half the strength: the 2D view's brightness, 0.3 and 0.7 of the strength, times the opacity.
  assert.ok(Math.abs(corner(1, 2)[3] - 0.6 * 0.65) < 1e-6, `${corner(1, 2)}`);
});

test("streaks off the terrain, over a patch without a height, or with no length are left out", () => {
  const holed: StreakGround = { ...ground, heights: Float32Array.from([0, 10, 20, 30, 0, -9999, 20, 30, 0, 10, 20, 30]) };
  assert.equal(ribbons([seg(2, 0, 3, 0)]).n, 0, "the head is past the east edge");
  assert.equal(ribbons([seg(-1, 0, 0, 0)], 1, holed).n, 0, "the head is on the patch without a height");
  assert.equal(ribbons([seg(0, 0, 0, 0)]).n, 0, "a particle that has just started");
  assert.equal(ribbons([seg(2, 0, 3, 0), seg(1, 1, 2, 1)]).n, 1, "the rest are drawn");
});

test("ribbons are written after those already there, as far as the arrays have room", () => {
  const positions = new Float32Array(2 * RIBBON_POSITIONS), colors = new Float32Array(2 * RIBBON_COLORS);
  const one = writeRibbons([seg(0, 0, 1, 0)], world, ground, [1, 1, 1], 1, size, positions, colors);
  assert.equal(one, 1);
  const first = [...positions.slice(0, RIBBON_POSITIONS)];
  const all = writeRibbons([seg(0, 1, 1, 1), seg(0, -1, 1, -1)], world, ground, [1, 1, 1], 1, size, positions, colors, one);
  assert.equal(all, 2, "the third has no room");
  assert.deepEqual([...positions.slice(0, RIBBON_POSITIONS)], first);
  assert.deepEqual([...ribbonIndices(2)], [0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7]);
});

test("streaks are as wide as the 2D view's on a small world and stay visible on a large one", () => {
  assert.deepEqual(streakSize(33), { width: 0.14, lift: 0.25 });
  const big = streakSize(400);
  assert.ok(big.width > 1 && big.lift > 2);
});
