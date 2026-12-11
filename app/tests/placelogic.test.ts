// The place picker's logic: slider, edges, refusals, counts and words.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  PATCH_MAX_M, PATCH_MIN_M, SLIDER_STEPS, areaFromText, areaProblem, boxFromCorners, defaultModelName, estimateGrid, formatLength,
  parseEdge, patchFromSlider, sizeClassOf, sizeClassWords, sizeWarning, sliderFromPatch, sliderFromTyped, textFromArea, worldWords,
} from "../src/newplace/placelogic";

test("the slider runs from 30 m to 2 km on a log scale and comes back to the same place", () => {
  assert.equal(patchFromSlider(0), PATCH_MIN_M);
  assert.equal(patchFromSlider(SLIDER_STEPS), PATCH_MAX_M);
  let last = 0;
  for (let p = 0; p <= SLIDER_STEPS; p++) {
    const m = patchFromSlider(p);
    assert.ok(m >= last, `non-decreasing at ${p}`);
    last = m;
    assert.ok(Math.abs(sliderFromPatch(m) - p) <= 2, `round trip at ${p}`);
  }
  // Halfway is about the geometric mean (245 m), not the arithmetic one (1015 m).
  assert.ok(Math.abs(patchFromSlider(50) - 245) <= 10);
  assert.equal(sliderFromPatch(10), 0);
  assert.equal(sliderFromPatch(5000), SLIDER_STEPS);
});

test("lengths read as meters under a kilometer and kilometers above", () => {
  assert.equal(formatLength(75), "75 m");
  assert.equal(formatLength(2000), "2 km");
  assert.equal(formatLength(1500), "1.5 km");
  assert.equal(formatLength(36000), "36 km");
});

test("typed edges: numbers, degree signs and compass letters; anything else is not an edge", () => {
  assert.equal(parseEdge("45.52"), 45.52);
  assert.equal(parseEdge(" -122.68° "), -122.68);
  assert.equal(parseEdge("122.68 W"), -122.68);
  assert.equal(parseEdge("45.5 n"), 45.5);
  assert.equal(parseEdge(""), null);
  assert.equal(parseEdge("abc"), null);
  assert.equal(parseEdge("1e3"), null);
  assert.equal(areaFromText({ west: "-122.7", south: "45.5", east: "", north: "45.6" }), null);
  const a = areaFromText({ west: "-122.7", south: "45.5", east: "-122.6", north: "45.6" })!;
  assert.deepEqual(textFromArea(a), { west: "-122.7", south: "45.5", east: "-122.6", north: "45.6" });
});

test("a box the host would refuse is refused here in words", () => {
  const ok = { west: -122.7, south: 45.5, east: -122.6, north: 45.6 };
  assert.equal(areaProblem(ok), null);
  assert.match(areaProblem({ ...ok, east: -122.8 })!, /east edge/);
  assert.match(areaProblem({ ...ok, north: 45.4 })!, /north edge/);
  assert.match(areaProblem({ ...ok, west: -130 })!, /7\.4 degrees wide; the most is 6/);
  assert.match(areaProblem({ ...ok, south: -85 })!, /Latitude/);
  assert.match(areaProblem({ ...ok, north: 88 })!, /Latitude/);
  assert.match(areaProblem({ ...ok, east: 190 })!, /Longitude/);
});

test("the patch count follows the box and the patch size", () => {
  // About 8 km east-west and 11 km north-south at 45.55 N.
  const a = { west: -122.7, south: 45.5, east: -122.6, north: 45.6 };
  const g = estimateGrid(a, 100);
  assert.ok(g.columns > 75 && g.columns < 85, String(g.columns));
  assert.ok(g.rows > 105 && g.rows < 115, String(g.rows));
  assert.equal(g.patches, g.columns * g.rows);
  const coarse = estimateGrid(a, 2000);
  assert.ok(coarse.patches < 40);
  assert.equal(estimateGrid({ west: 0, south: 0, east: 0.0001, north: 0.0001 }, 2000).patches, 1);
});

test("the gauge and warning follow the limits of 250,000 and 1,000,000 patches", () => {
  assert.equal(sizeClassOf(250_000), "runs well");
  assert.equal(sizeClassOf(250_001), "slow");
  assert.equal(sizeClassOf(1_000_000), "slow");
  assert.equal(sizeClassOf(1_000_001), "too many");
  assert.equal(sizeClassWords("slow"), "Slow in NetLogo");
  assert.equal(sizeWarning(1000), null);
  assert.match(sizeWarning(400_000)!, /slowly/);
  assert.match(sizeWarning(2_000_000)!, /bigger patches or a smaller area/i);
});

test("the world is described in patches and in meters", () => {
  assert.equal(worldWords(480, 360, 75), "480 × 360 patches, 36 km × 27 km");
  assert.equal(worldWords(1500, 1000, 100), "1,500 × 1,000 patches, 150 km × 100 km");
});

test("a dragged box takes the corners in any order, and Shift makes it square on the ground", () => {
  const b = boxFromCorners([-122.6, 45.6], [-122.7, 45.5]);
  assert.deepEqual(b, { west: -122.7, east: -122.6, south: 45.5, north: 45.6 });
  const sq = boxFromCorners([-122.7, 45.5], [-122.6, 45.52], true);
  const { width, height } = { width: (sq.east - sq.west) * 111320 * Math.cos(45.51 * Math.PI / 180), height: (sq.north - sq.south) * 110540 };
  assert.ok(Math.abs(width - height) / height < 0.02);
});

test("the default file name says where the place is", () => {
  assert.equal(defaultModelName({ west: -122.7, south: 45.5, east: -122.6, north: 45.6 }), "place-45.55N-122.65W.nlogox");
  assert.equal(defaultModelName({ west: 150, south: -34, east: 151, north: -33 }), "place-33.50S-150.50E.nlogox");
});

test("a patch size typed in meters moves the slider to it; text that is not a size from 30 to 2000 does not", () => {
  assert.equal(patchFromSlider(sliderFromTyped("400")!), 400);
  assert.equal(patchFromSlider(sliderFromTyped(" 150 m ")!), 150);
  assert.equal(patchFromSlider(sliderFromTyped("2000")!), 2000);
  for (const bad of ["", "abc", "20", "5000", "-400"]) assert.equal(sliderFromTyped(bad), null, bad);
});
