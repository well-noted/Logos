// Compare side by side: which step of the other run shows beside a tick, the same-in-both mask, the gray-out, the line's words.
import { test } from "node:test";
import assert from "node:assert/strict";
import { countsAt, familiesLine, grayOut, gridsAt, netlogoRgb, recordedMarkers, sameMask, stepIndexAt, theirWords, type RecordedRun } from "../src/landscape/compare";

const run = (frames: boolean): RecordedRun => ({
  folder: "reference/conservation", label: "The same ten years with soil conservation", settings: { "soil-conservation?": 1 },
  end: new Map([["land-kind", Float32Array.from([9, 9])]]), endCounts: [{ label: "farm families", part: 69, whole: 79 }], steps: 120, stale: false,
  frames: frames ? {
    ticks: [0, 1, 2], grids: new Map([["land-kind", [Float32Array.from([0, 0]), Float32Array.from([1, 0]), Float32Array.from([1, 1])]]]),
    steps: [0, 1, 2].map((t) => ({ tick: t, counts: [{ part: 79 - t, whole: 79 }], shows: {}, haze: null })), turtles: [[], [], []],
  } : null,
});

test("the other run's step beside a tick is the last one at or before it", () => {
  assert.equal(stepIndexAt([0, 1, 2], 1), 1);
  assert.equal(stepIndexAt([0, 2, 4], 3), 1);
  assert.equal(stepIndexAt([0, 2, 4], 99), 2);
  assert.equal(stepIndexAt([5, 6], 0), 0);
});

test("with every step kept, both sides show the same month; with only the end, the end", () => {
  const a = gridsAt(run(true), 1);
  assert.deepEqual([...a.grids.get("land-kind")!], [1, 0]);
  assert.equal(a.endOnly, false);
  assert.deepEqual(countsAt(run(true), 2), [{ part: 77, whole: 79 }]);
  const b = gridsAt(run(false), 1);
  assert.deepEqual([...b.grids.get("land-kind")!], [9, 9]);
  assert.equal(b.endOnly, true);
  assert.deepEqual(countsAt(run(false), 1), [{ part: 69, whole: 79 }]);
});

test("same in both: every grid equal at the patch; a missing grid makes nothing the same", () => {
  const m = sameMask([Float32Array.from([1, 2, 3]), Float32Array.from([0, 0, 1])], [Float32Array.from([1, 2, 4]), Float32Array.from([0, 1, 1])], 3);
  assert.deepEqual([...m], [1, 0, 0]);
  assert.deepEqual([...sameMask([Float32Array.from([1])], [undefined], 1)], [0]);
});

test("gray out turns the texels of patches that are the same gray, and leaves the others", () => {
  // Two patches across, two texels each (k = 2): the left patch is the same.
  const rgba = new Uint8ClampedArray(4 * 2 * 4);
  for (let i = 0; i < 8; i++) rgba.set([200, 40, 40, 255], i * 4);
  const out = grayOut({ w: 4, h: 2, rgba }, Uint8Array.from([1, 0]), 2, 2);
  assert.equal(out.rgba[0], out.rgba[1]);
  assert.equal(out.rgba[2], out.rgba[1]);
  assert.deepEqual([...out.rgba.slice(8, 12)], [200, 40, 40, 255]);
  assert.equal(rgba[1], 40, "the picture given is not changed");
});

test("the families line and what the other run is called", () => {
  assert.equal(familiesLine("farm families", 56, 69, "with conservation"), "Farm families: 56 in your run, 69 with conservation (13 more)");
  assert.equal(familiesLine("farm families", 70, 69, "with conservation"), "Farm families: 70 in your run, 69 with conservation (1 fewer)");
  assert.equal(familiesLine("farm families", 79, 79, "with conservation"), "Farm families: 79 in your run, 79 with conservation");
  assert.equal(theirWords("The same ten years with soil conservation"), "with conservation");
  assert.equal(theirWords("A usual year"), "in the other run");
});

test("recorded turtles become markers placed as the live ones are", () => {
  assert.deepEqual(netlogoRgb(9.9).map((v) => v >= 250), [true, true, true]);
  assert.deepEqual(netlogoRgb(15), [215, 50, 41]);
  assert.deepEqual(netlogoRgb([1, 2, 3]), [1, 2, 3]);
  const mk = recordedMarkers([[7, 3.5, 2, "house", 9.9, 1.3, 90]], ["default", "house"], { minPxcor: 0, maxPycor: 47 });
  assert.equal(mk.count, 1);
  assert.equal(mk.who[0], 7);
  assert.equal(mk.px[0], 3.5);
  assert.equal(mk.py[0], 45);
  assert.equal(mk.shape[0], 1);
  assert.equal(mk.heading[0], 90);
});
