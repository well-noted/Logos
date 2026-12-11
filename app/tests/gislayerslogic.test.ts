// The model's own gis layers: geometry in patch units, draping, polygon fill and the layer specs.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  applyOverlay, densify, heightBilinear, layersNote, layerColor, LAYER_COLORS, mapLayerSpecs, paintPolygons, rgbOf, segmentsOf, toPatch, toPatchGeometry, totalLength,
  type GisFiles, type GisLayer, type PatchView,
} from "../src/landscape/gislayerslogic";

// A world of 10 by 5 patches over x 100 to 110, y 200 to 205: one patch is one unit.
const v: PatchView = { minX: 100, maxX: 110, minY: 200, maxY: 205, w: 10, h: 5 };

test("coordinates become patch units from the top-left patch, whose center is (0, 0)", () => {
  assert.deepEqual(toPatch(v, 100, 205), [-0.5, -0.5]); // the world's top-left corner is half a patch outside its center
  assert.deepEqual(toPatch(v, 100.5, 204.5), [0, 0]);
  assert.deepEqual(toPatch(v, 110, 200), [9.5, 4.5]);
});

test("each kind of geometry lands in lines, points or polygons, and polygon outlines are lines too", () => {
  const g = toPatchGeometry({
    type: "FeatureCollection",
    features: [
      { geometry: { type: "Point", coordinates: [105.5, 202.5] } },
      { geometry: { type: "MultiPoint", coordinates: [[100.5, 204.5], [101.5, 204.5]] } },
      { geometry: { type: "LineString", coordinates: [[100.5, 204.5], [103.5, 204.5]] } },
      { geometry: { type: "MultiLineString", coordinates: [[[100.5, 203.5], [102.5, 203.5]], [[100.5, 202.5], [102.5, 202.5]]] } },
      { geometry: { type: "Polygon", coordinates: [[[100.5, 204.5], [104.5, 204.5], [104.5, 200.5], [100.5, 204.5]], [[101, 204], [102, 204], [102, 203], [101, 204]]] } },
      { geometry: { type: "MultiPolygon", coordinates: [[[[106.5, 204.5], [108.5, 204.5], [108.5, 202.5], [106.5, 204.5]]]] } },
      { geometry: { type: "GeometryCollection", geometries: [{ type: "Point", coordinates: [109.5, 200.5] }] } },
      { geometry: null },
    ],
  }, v);
  assert.deepEqual(g.points, [[5, 2], [0, 0], [1, 0], [9, 4]]);
  assert.equal(g.polygons.length, 2);
  assert.equal(g.polygons[0].length, 2, "outside and a hole");
  assert.equal(g.lines.length, 1 + 2 + 2 + 1, "a line, two from the multiline, two rings and a second polygon ring");
  assert.deepEqual(Array.from(g.lines[0]), [0, 0, 3, 0]);
});

test("coordinates that aren't numbers are skipped and a feature with none draws nothing", () => {
  const g = toPatchGeometry({ type: "Feature", geometry: { type: "LineString", coordinates: [[100.5, 204.5], [NaN, 3], [101.5, 204.5]] } }, v);
  assert.equal(g.lines.length, 1);
  assert.equal(g.lines[0].length, 4);
  assert.equal(toPatchGeometry({ type: "Feature", geometry: { type: "LineString", coordinates: [[NaN, NaN]] } }, v).lines.length, 0);
});

test("a segment is split into pieces no longer than the step, and the length is kept", () => {
  const d = densify(Float64Array.of(0, 0, 3, 4), 1);
  assert.equal(d.length / 2, 6); // 5 long: 5 pieces, 6 points
  assert.equal(totalLength([d]), 5);
  assert.deepEqual(Array.from(densify(Float64Array.of(0, 0, 0.2, 0), 1)), [0, 0, 0.2, 0]);
});

test("ground height is interpolated between the four patches, and null next to a patch with no data", () => {
  const heights = Float32Array.from([0, 10, 20, 30]); // 2 by 2
  const none = (x: number) => x < -1000;
  assert.equal(heightBilinear(heights, 2, 2, 0, 0, none), 0);
  assert.equal(heightBilinear(heights, 2, 2, 0.5, 0, none), 5);
  assert.equal(heightBilinear(heights, 2, 2, 0.5, 0.5, none), 15);
  assert.equal(heightBilinear(heights, 2, 2, 5, 5, none), 30, "clamped to the edge");
  assert.equal(heightBilinear(Float32Array.from([0, -9999, 20, 30]), 2, 2, 0.5, 0.5, none), null);
});

test("lines become segment pairs and a point becomes a small cross", () => {
  const s = segmentsOf({ lines: [Float64Array.of(0, 0, 2, 0)], points: [[5, 5]], polygons: [] }, 1, 0.5);
  assert.equal(s.length, 4 * (2 + 2), "two pieces of the line and two strokes of the cross");
  assert.deepEqual(Array.from(s.slice(0, 4)), [0, 0, 1, 0]);
});

test("a polygon fills its inside, leaves its hole open and covers about its area", () => {
  const ow = 40, oh = 40, scale = 4; // 10 by 10 patches
  const o = new Uint8ClampedArray(ow * oh * 4);
  // A square from patch center (1, 1) to (7, 7) with a hole from (3, 3) to (5, 5): in texels 4 to 28, hole 12 to 20.
  const outer = Float64Array.of(1, 1, 7, 1, 7, 7, 1, 7), hole = Float64Array.of(3, 3, 5, 3, 5, 5, 3, 5);
  paintPolygons(o, ow, oh, scale, [[outer, hole]], [255, 0, 0], 1);
  const at = (tx: number, ty: number) => o[(ty * ow + tx) * 4 + 3];
  assert.equal(at(8, 8), 255);
  assert.equal(at(16, 16), 0, "the hole");
  assert.equal(at(2, 2), 0, "outside");
  assert.equal(at(38, 38), 0);
  let covered = 0;
  for (let i = 3; i < o.length; i += 4) if (o[i]) covered++;
  assert.equal(covered, 24 * 24 - 8 * 8);
  assert.deepEqual(Array.from(o.slice((8 * ow + 8) * 4, (8 * ow + 8) * 4 + 4)), [255, 0, 0, 255]);
});

test("a polygon partly outside the world is cut at its edge and a thin one doesn't break", () => {
  const o = new Uint8ClampedArray(20 * 20 * 4);
  paintPolygons(o, 20, 20, 2, [[Float64Array.of(-5, -5, 20, -5, 20, 20, -5, 20)]], [0, 0, 255], 1);
  assert.equal(o[3], 255);
  assert.equal(o[(19 * 20 + 19) * 4 + 3], 255);
  paintPolygons(new Uint8ClampedArray(20 * 20 * 4), 20, 20, 2, [[Float64Array.of(1, 1, 1, 1, 1, 1)]], [0, 0, 255], 1);
});

test("overlapping polygons blend by alpha and the overlay mixes into texels", () => {
  const o = new Uint8ClampedArray(4 * 4 * 4);
  const sq = Float64Array.of(-0.5, -0.5, 3.5, -0.5, 3.5, 3.5, -0.5, 3.5);
  paintPolygons(o, 4, 4, 1, [[sq]], [200, 0, 0], 0.5);
  assert.equal(o[3], 128);
  paintPolygons(o, 4, 4, 1, [[sq]], [0, 0, 200], 0.5);
  assert.ok(o[3] > 128 && o[3] < 255);
  const texels = new Uint8Array(4 * 4 * 4).fill(100);
  const clear = new Uint8ClampedArray(4 * 4 * 4);
  const before = Array.from(texels);
  applyOverlay(texels, clear);
  assert.deepEqual(Array.from(texels), before, "no overlay, no change");
  const full = new Uint8ClampedArray(4 * 4 * 4).fill(255);
  applyOverlay(texels, full);
  assert.equal(texels[0], 255);
});

test("colors are handed out in turn and read as bytes", () => {
  assert.equal(layerColor(0), LAYER_COLORS[0]);
  assert.equal(layerColor(LAYER_COLORS.length), LAYER_COLORS[0]);
  assert.deepEqual(rgbOf("#102030"), [16, 32, 48]);
});

test("every dataset gets a fill, a line and a circle layer that each take only their own geometry, hidden or shown", () => {
  const specs = mapLayerSpecs({ color: "#ff0000" }, "gis-0", true);
  assert.deepEqual(specs.map((l) => l.type), ["fill", "line", "circle"]);
  assert.deepEqual(specs.map((l) => l.id), ["gis-0-fill", "gis-0-line", "gis-0-point"]);
  assert.ok(specs.every((l) => l.source === "gis-0" && (l.layout as { visibility: string }).visibility === "visible" && Array.isArray(l.filter)));
  assert.deepEqual(specs[0].filter, ["==", ["geometry-type"], "Polygon"]);
  assert.ok(JSON.stringify(specs[1].filter).includes("LineString") && JSON.stringify(specs[1].filter).includes("Polygon"), "polygon outlines too");
  assert.deepEqual(specs[2].filter, ["==", ["geometry-type"], "Point"]);
  assert.deepEqual(mapLayerSpecs({ color: "#ff0000" }, "gis-1", false).map((l) => (l.layout as { visibility: string }).visibility), ["none", "none", "none"]);
});

test("the layer note says what could not be shown", () => {
  const files: GisFiles = {
    files: [{ path: "/m/a.shp", name: "a.shp", kind: "vector", exists: true }, { path: "/m/b.shp", name: "b.shp", kind: "vector", exists: false }, { path: "/m/e.asc", name: "e.asc", kind: "raster", exists: true }],
    dynamic: 2, coordinateSystem: null,
  };
  const layer = { name: "a.shp", features: 20000, leftOut: 5 } as GisLayer;
  const t = layersNote(files, [layer])!;
  for (const w of ["b.shp isn't there", "2 file names are built when the model runs", "1 raster file isn't drawn", "a.shp shows 20,000 of 20,005 features"]) assert.ok(t.includes(w), w);
  assert.equal(layersNote({ files: [], dynamic: 0, coordinateSystem: null }, []), null);
  assert.equal(layersNote(null, []), null);
});
