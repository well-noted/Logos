// The 3D landscape view's data work: grids from the host, colors, level of detail, mesh, history.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  AUTO_CELL_BUDGET, FLAT, automaticChoice, countNoData, GridHistory, Lattice, autoAdjust, autoStart, buildMesh, cellsAt, cellsText, colorTexels, colorOf, decodeGrid, textureCoords,
  declaredView3d, defaultColorVariable, defaultHeightVariable, detailOf, fixedStep, isNoData, legendEntries, looksCategorical, rampColor, scaleFor, widenScale,
  sideAt, tickLabel, valueRange, readAgents, decodeAgents, drawAsShape, heightAt,
  coordAt, extentText, formatCoord, formatLength, georefFor, metersPerDegreeLon, patchGroundMeters, niceLength, parseEnvelope,
} from "../src/landscape/logic";

/** What landscape.rs writes: description length, columns, patches, the description, the columns. */
function encode(ticks: number | null, errors: (string | null)[], columns: number[][]): ArrayBuffer {
  let desc = JSON.stringify({ ticks, errors });
  while (desc.length % 4) desc += " ";
  const n = columns[0]?.length ?? 0;
  const buf = new ArrayBuffer(12 + desc.length + columns.length * n * 4);
  const v = new DataView(buf);
  v.setUint32(0, desc.length, true); v.setUint32(4, columns.length, true); v.setUint32(8, n, true);
  new Uint8Array(buf, 12, desc.length).set(new TextEncoder().encode(desc));
  columns.forEach((c, k) => c.forEach((x, i) => v.setFloat32(12 + desc.length + (k * n + i) * 4, x, true)));
  return buf;
}

test("a grid reply decodes to its columns, ticks and errors", () => {
  const g = decodeGrid(encode(7, [null, "oops"], [[1, 2.5, NaN], [NaN, NaN, NaN]]));
  assert.equal(g.ticks, 7);
  assert.equal(g.n, 3);
  assert.deepEqual(g.errors, [null, "oops"]);
  assert.equal(g.columns[0][1], 2.5);
  assert.ok(Number.isNaN(g.columns[0][2]));
});

test("an empty reply decodes", () => {
  const g = decodeGrid(encode(null, [], []));
  assert.equal(g.ticks, null);
  assert.equal(g.columns.length, 0);
});

test("NaN and the -9999 sentinel are no data", () => {
  assert.ok(isNoData(NaN));
  assert.ok(isNoData(-9999));
  assert.ok(!isNoData(0));
  assert.ok(!isNoData(-120.5));
});

test("the height variable is the one that usually means elevation", () => {
  assert.equal(defaultHeightVariable(["fertility", "Elevation", "cover"]), "Elevation");
  assert.equal(defaultHeightVariable(["slope", "elev-m"]), "elev-m");
  assert.equal(defaultHeightVariable(["fertility"]), null);
  assert.equal(defaultColorVariable(["elevation", "landcover", "fertility"], "elevation"), "landcover");
  assert.equal(defaultColorVariable(["elevation", "fertility"], "elevation"), "fertility");
  assert.equal(defaultColorVariable([], null), "pcolor");
});

test("the view passes over variables found to hold no numbers when it chooses for itself", () => {
  const own = ["tint", "moisture", "elevation"];
  assert.deepEqual(automaticChoice(own, new Set()), { height: "elevation", color: "tint" });
  assert.deepEqual(automaticChoice(own, new Set(["tint"])), { height: "elevation", color: "moisture" });
  assert.deepEqual(automaticChoice(["tint", "wet"], new Set(["tint"])), { height: "wet", color: "wet" });
  // A model whose only variable holds RGB lists: flat ground in the patches' own colors, not a slope or an empty picture.
  assert.deepEqual(automaticChoice(["tint"], new Set(["tint"])), { height: FLAT, color: "pcolor" });
  assert.deepEqual(automaticChoice([], new Set()), { height: FLAT, color: "pcolor" });
  assert.equal(countNoData(Float32Array.from([1, -9999, NaN, 0])), 2);
});

test("a model's code may name the first height and color", () => {
  const names = ["land-use", "topsoil", "cover", "elevation", "pcolor"];
  // Without the line the view takes the land use, which in this model is text.
  assert.equal(defaultColorVariable(names, "elevation"), "land-use");
  const code = "globals [ a ]\n  ; @logos:view3d height=Elevation color=topsoil\nto go end\n; @logos:view3d color=cover";
  assert.deepEqual(declaredView3d(code, names), { height: "elevation", color: "topsoil" });
  // One part alone, a name the model doesn't have, and lines that only look like it.
  assert.deepEqual(declaredView3d("; @logos:view3d color=cover", names), { height: null, color: "cover" });
  assert.deepEqual(declaredView3d(";; @logos:view3d height=depth color=topsoil", names), { height: null, color: "topsoil" });
  assert.deepEqual(declaredView3d("to go ; @logos:view3d height=elevation\nend\n; @logos:view3dx height=elevation", names), { height: null, color: null });
  assert.deepEqual(declaredView3d("", names), { height: null, color: null });
});

test("whole numbers in few classes are categorical, anything else is a continuous scale", () => {
  assert.ok(looksCategorical(Float32Array.from([1, 2, 2, 50, NaN])));
  assert.ok(!looksCategorical(Float32Array.from([1, 2.5])));
  assert.ok(!looksCategorical(Float32Array.from(Array.from({ length: 30 }, (_, i) => i))));
  assert.ok(!looksCategorical(Float32Array.from([NaN, -9999])));
  const cat = scaleFor(Float32Array.from([50, 12, 50, NaN]))!;
  assert.equal(cat.kind, "categorical");
  assert.deepEqual(cat.classes, [12, 50]);
  assert.notDeepEqual(colorOf(cat, 12), colorOf(cat, 50));
  const cont = scaleFor(Float32Array.from([524.7, 800, 1126.4]))!;
  assert.equal(cont.kind, "sequential");
  assert.equal(scaleFor(Float32Array.from([NaN, -9999])), null);
});

test("a ramp runs from its first color to its last", () => {
  const lo = rampColor("sequential", 0), hi = rampColor("sequential", 1), mid = rampColor("sequential", 0.5);
  assert.notDeepEqual(lo, hi);
  assert.deepEqual(rampColor("sequential", -3), lo);
  assert.deepEqual(rampColor("sequential", 9), hi);
  assert.ok(mid.every((c) => c >= 0 && c <= 255));
  assert.deepEqual(valueRange(Float32Array.from([3, -9999, 1, NaN, 9])), [1, 9]);
});

test("the legend names a few colors", () => {
  const cont = legendEntries(scaleFor(Float32Array.from([0, 100]), "sequential")!);
  assert.deepEqual(cont.map((e) => e.label), ["0", "25", "50", "75", "100"]);
  const cat = legendEntries(scaleFor(Float32Array.from([4, 9]))!);
  assert.deepEqual(cat.map((e) => e.label), ["4", "9"]);
});

test("detail: a stored choice, and what each means", () => {
  assert.equal(detailOf("balanced"), "balanced");
  assert.equal(detailOf("nonsense"), "auto");
  assert.equal(detailOf(undefined), "auto");
  assert.deepEqual([fixedStep("full"), fixedStep("balanced"), fixedStep("fast")], [1, 2, 4]);
});

test("cells drawn at each spacing include the last patch", () => {
  assert.equal(sideAt(660, 1), 660);
  assert.equal(sideAt(660, 2), 331); // patches 0, 2, ... 658, and 659
  assert.equal(sideAt(5, 4), 2);
  assert.equal(sideAt(6, 4), 3); // patches 0, 4 and the last, 5
  assert.equal(cellsAt(660, 591, 1), 659 * 590);
  assert.equal(cellsAt(2, 2, 1), 1);
  assert.equal(cellsAt(1, 5, 1), 0);
  assert.equal(cellsText(172000, 390060), "172,000 of 390,060 cells");
  assert.equal(cellsText(11025, 11025, 11236), "All 11,236 patches drawn");
  assert.equal(cellsText(3000, 11025, 11236), "3,000 of 11,025 cells");
});

test("automatic detail starts from the grid size and follows the frame rate", () => {
  assert.equal(autoStart(660, 591), 1);
  assert.equal(autoStart(2000, 2000), 2);
  assert.ok(cellsAt(2000, 2000, autoStart(2000, 2000)) <= AUTO_CELL_BUDGET);
  assert.equal(autoStart(20000, 20000), 16);
  assert.equal(autoAdjust(1, 1, 12), 2);
  assert.equal(autoAdjust(16, 1, 5), 16);
  assert.equal(autoAdjust(4, 2, 60), 2);
  assert.equal(autoAdjust(2, 2, 60), 2);
  assert.equal(autoAdjust(2, 2, 40), 2);
});

test("a mesh leaves out cells that touch no-data and puts them at the lowest height", () => {
  // 3 by 3 patches; the middle row's first patch is no data.
  const h = Float32Array.from([10, 20, 30, -9999, 25, 35, 11, 21, 31]);
  const g = new Lattice(3, 3, 1);
  const m = buildMesh(h, g, 10, 2, 10);
  assert.equal(m.positions.length, 27);
  assert.equal(m.cells, 2); // the two cells on the right
  assert.equal(m.indices.length, 12);
  assert.equal(m.positions[1], 0);
  assert.equal(m.positions[4], 20); // (20 - 10) * 2
  assert.equal(m.positions[3 * 3 + 1], 0); // the no-data vertex
  assert.equal(m.positions[0], -10);
  assert.equal(m.positions[2], -10);
  assert.equal(m.positions[2 * 3], 10);
});

test("a coarse lattice keeps the last row and column", () => {
  const g = new Lattice(6, 6, 4);
  assert.equal(g.cols, 3);
  assert.deepEqual([0, 1, 2].map((i) => g.px(i)), [0, 4, 5]);
  const h = new Float32Array(36).fill(1);
  assert.equal(buildMesh(h, g, 1, 1, 0).cells, 4);
});

test("each patch gets one flat color: its legend color, or the no-data color", () => {
  const values = Float32Array.from([1, 2, NaN, 2, -9999, 1]);
  const scale = scaleFor(values)!;
  const out = new Uint8Array(values.length * 4);
  colorTexels(values, scale, [9, 8, 7], out);
  const texel = (i: number) => Array.from(out.slice(i * 4, i * 4 + 4));
  assert.deepEqual(texel(0), [...colorOf(scale, 1), 255]);
  assert.deepEqual(texel(1), [...colorOf(scale, 2), 255]);
  assert.deepEqual(texel(2), [9, 8, 7, 255]);
  assert.deepEqual(texel(4), [9, 8, 7, 255]);
  // The drawn color of every class is the color its legend swatch shows.
  const legend = legendEntries(scale);
  for (const e of legend) assert.deepEqual(texel(values.indexOf(Number(e.label))).slice(0, 3), e.color);
});

test("a sequential scale's texels match the ramp the legend shows", () => {
  const values = Float32Array.from([0.5, 10.25, 20, 30.75, 40]);
  const scale = scaleFor(values)!;
  assert.equal(scale.kind, "sequential");
  const out = new Uint8Array(20);
  colorTexels(values, scale, [0, 0, 0], out);
  assert.deepEqual(Array.from(out.slice(0, 3)), colorOf(scale, 0.5));
  assert.deepEqual(Array.from(out.slice(16, 19)), colorOf(scale, 40));
  assert.deepEqual(colorOf(scale, scale.min), rampColor("sequential", 0));
  assert.deepEqual(colorOf(scale, scale.max), rampColor("sequential", 1));
});

test("vertices read the middle of their patch's texel", () => {
  const uv = textureCoords(new Lattice(4, 2, 1));
  assert.equal(uv.length, 4 * 2 * 2);
  assert.deepEqual(Array.from(uv.slice(0, 2)), [0.125, 0.25]);
  assert.deepEqual(Array.from(uv.slice(-2)), [0.875, 0.75]);
  const coarse = textureCoords(new Lattice(6, 6, 4)); // vertices at patches 0, 4 and 5
  assert.equal(coarse[2], Math.fround((4 + 0.5) / 6));
  assert.equal(coarse[4], Math.fround((5 + 0.5) / 6));
});

test("the history keeps grids by tick within its memory limit", () => {
  const h = new GridHistory(4 * 3 * 2); // two grids of three floats
  h.add(2, Float32Array.from([1, 1, 1]));
  h.add(0, Float32Array.from([0, 0, 0]));
  assert.deepEqual(h.ticks(), [0, 2]);
  assert.equal(h.at(1)!.tick, 0);
  assert.equal(h.at(2)!.tick, 2);
  assert.equal(h.at(99)!.tick, 2);
  h.add(2, Float32Array.from([5, 5, 5]));
  assert.equal(h.length, 2);
  assert.equal(h.at(2)!.values[0], 5);
  h.add(3, Float32Array.from([3, 3, 3])); // over the limit: tick 0 goes
  assert.deepEqual(h.ticks(), [2, 3]);
  assert.equal(h.at(0)!.tick, 2); // before the first: the first
  h.clear();
  assert.equal(h.at(0), null);
});

test("the slider says the year when the model counts years", () => {
  assert.equal(tickLabel(12, null), "Tick 12");
  assert.equal(tickLabel(12, 1990), "Year 2002");
});

/** What `landscape::encode_agents` writes, for the turtles given as [who, x, y, heading, size, [r, g, b, a], shape, breed, hidden] and the links as [end1, end2, thickness, [r, g, b, a], hidden, directed]. */
function encodeAgents(ticks: number | null, rows: [number, number, number, number, number, number[], number, number, number][],
  links: [number, number, number, number[], number, number][] = []): ArrayBuffer {
  let desc = JSON.stringify({ ticks, sequence: 5 });
  while (desc.length % 8) desc += " ";
  const n = rows.length;
  const buf = new ArrayBuffer(8 + desc.length + n * 41 + 4 + links.length * 26);
  const v = new DataView(buf);
  v.setUint32(0, desc.length, true); v.setUint32(4, n, true);
  new Uint8Array(buf, 8, desc.length).set(new TextEncoder().encode(desc));
  let at = 8 + desc.length;
  for (const col of [0, 1, 2]) { rows.forEach((r, i) => v.setFloat64(at + i * 8, Number(r[col]), true)); at += n * 8; }
  for (const col of [3, 4]) { rows.forEach((r, i) => v.setFloat32(at + i * 4, Number(r[col]), true)); at += n * 4; }
  rows.forEach((r, i) => new Uint8Array(buf, at + i * 4, 4).set(r[5] as number[])); at += n * 4;
  for (const col of [6, 7]) { rows.forEach((r, i) => v.setUint16(at + i * 2, r[col] as number, true)); at += n * 2; }
  rows.forEach((r, i) => v.setUint8(at + i, r[8] as number)); at += n;
  const m = links.length;
  v.setUint32(at, m, true); at += 4;
  for (const col of [0, 1]) { links.forEach((l, i) => v.setFloat64(at + i * 8, l[col] as number, true)); at += m * 8; }
  links.forEach((l, i) => v.setFloat32(at + i * 4, l[2], true)); at += m * 4;
  links.forEach((l, i) => new Uint8Array(buf, at + i * 4, 4).set(l[3])); at += m * 4;
  for (const col of [4, 5]) { links.forEach((l, i) => v.setUint8(at + i, l[col] as number)); at += m; }
  return buf;
}

test("agent state decodes to its columns, keeping a who beyond f32's range exact", () => {
  const a = decodeAgents(encodeAgents(4, [[17_000_001, -3, 2, 90, 2.5, [1, 2, 3, 255], 2, 1, 0], [1, 0, 0, 180, 1, [4, 5, 6, 255], 0, 0, 1]]));
  assert.equal(a.ticks, 4);
  assert.equal(a.sequence, 5);
  assert.equal(a.n, 2);
  assert.equal(a.who[0], 17_000_001);
  assert.deepEqual([a.heading[0], a.size[0], a.shape[0], a.breed[0], a.hidden[1]], [90, 2.5, 2, 1, 1]);
  assert.deepEqual(Array.from(a.color.slice(4, 8)), [4, 5, 6, 255]);
  assert.equal(a.links.n, 0);
  assert.throws(() => decodeAgents(encodeAgents(null, [[0, 0, 0, 0, 1, [0, 0, 0, 255], 0, 0, 0]]).slice(0, 40)));
});

test("agent state brings the links after the turtles", () => {
  const { links } = decodeAgents(encodeAgents(4, [[17_000_001, -3, 2, 90, 2.5, [1, 2, 3, 255], 2, 1, 0]], [[2, 17_000_001, 0.5, [9, 8, 7, 255], 0, 1], [1, 2, 0, [0, 0, 0, 255], 1, 0]]));
  assert.equal(links.n, 2);
  assert.deepEqual([links.end1[0], links.end2[0], links.thickness[0]], [2, 17_000_001, 0.5]);
  assert.deepEqual(Array.from(links.color as Uint8Array).slice(0, 3), [9, 8, 7]);
  assert.deepEqual([links.hidden[0], links.hidden[1], links.directed[0], links.directed[1]], [0, 1, 1, 0]);
});

test("turtles become markers placed from the terrain's top-left corner, leaving out hidden ones", () => {
  const a = decodeAgents(encodeAgents(1, [
    [0, -3, 2, 0, 1, [255, 0, 0, 255], 0, 0, 0],
    [1, 0, 2, 45, 2.5, [0, 128, 0, 255], 3, 0, 0],
    [2, 5, 0, 0, 1, [0, 0, 30, 255], 0, 0, 1],
  ]));
  const m = readAgents(a, { minPxcor: -3, maxPycor: 2 });
  assert.equal(m.count, 2);
  assert.deepEqual(Array.from(m.who), [0, 1]);
  assert.deepEqual(Array.from(m.px), [0, 3]); // -3 - -3 and 0 - -3
  assert.deepEqual(Array.from(m.py), [0, 0]); // 2 - 2 and 2 - 2
  assert.deepEqual(Array.from(m.rgb), [255, 0, 0, 0, 128, 0]);
  assert.deepEqual(Array.from(m.size), [1, 2.5]);
  assert.deepEqual(Array.from(m.heading), [0, 45]);
  assert.deepEqual(Array.from(m.shape), [0, 3]);
});

test("a turtle with no position is left out and a bad size or heading is made sensible", () => {
  const rows: Parameters<typeof encodeAgents>[1] = [[7, NaN, 1, 0, 1, [1, 1, 1, 255], 0, 0, 0]];
  assert.equal(readAgents(decodeAgents(encodeAgents(null, rows)), { minPxcor: 0, maxPycor: 0 }).count, 0);
  rows[0] = [7, 4, 1, NaN, -2, [1, 1, 1, 255], 0, 0, 0];
  const m = readAgents(decodeAgents(encodeAgents(null, rows)), { minPxcor: 0, maxPycor: 0 });
  assert.equal(m.count, 1);
  assert.equal(m.size[0], 1);
  assert.equal(m.heading[0], 0);
});

test("a turtle is drawn as its shape while it covers enough of the screen, else as a plain marker", () => {
  // One unit covers 1,000 pixels at distance one: a 1-unit turtle covers 10 pixels at distance 100.
  assert.ok(drawAsShape(1, 100, 1000));
  assert.ok(!drawAsShape(1, 1000, 1000));
  assert.ok(drawAsShape(1, 0, 1000));
  assert.ok(drawAsShape(1, 142, 1000, 7));
  assert.ok(!drawAsShape(1, 143, 1000, 7));
});

test("the height under a turtle is its patch's, clamped to the grid, and nothing over no data", () => {
  const h = Float32Array.from([1, 2, -9999, 4]);
  assert.equal(heightAt(h, 2, 2, 1.2, 0.1), 2);
  assert.equal(heightAt(h, 2, 2, -5, 0), 1);
  assert.equal(heightAt(h, 2, 2, 9, 9), 4);
  assert.equal(heightAt(h, 2, 2, 0, 1), null);
});

test("the gis world envelope is read from its text", () => {
  assert.deepEqual(parseEnvelope("[500000 510000 5000000 5007500]"), [500000, 510000, 5000000, 5007500]);
  assert.deepEqual(parseEnvelope("[-0.52 -0.48 38.6 38.71]"), [-0.52, -0.48, 38.6, 38.71]);
  assert.equal(parseEnvelope("[1 2 3]"), null);
  assert.equal(parseEnvelope("nothing"), null);
});

test("a projected world maps patches to meters, a geographic one to degrees", () => {
  const utm = georefFor([500000, 510000, 5000000, 5007500], 40, 30)!;
  assert.equal(utm.cellW, 250);
  assert.equal(utm.cellH, 250);
  assert.ok(!utm.geographic);
  assert.deepEqual(coordAt(utm, 0, 0), [500125, 5007375]);
  assert.deepEqual(coordAt(utm, 39, 29), [509875, 5000125]);
  assert.equal(formatCoord(utm, 500125, 5007375), "E 500,125, N 5,007,375");
  assert.equal(extentText(utm), "10 km by 7.5 km, 250 m patches");
  const ll = georefFor([-0.52, -0.48, 38.6, 38.7], 40, 100)!;
  assert.ok(ll.geographic);
  assert.equal(formatCoord(ll, -0.5, 38.65), "38.65000° N, 0.50000° W");
  assert.equal(georefFor([1, 1, 2, 3], 10, 10), null);
  assert.equal(georefFor(null, 10, 10), null);
});

test("scale bars use round lengths", () => {
  assert.equal(niceLength(730), 500);
  assert.equal(niceLength(1999), 1000);
  assert.equal(niceLength(2000), 2000);
  assert.equal(niceLength(0.3), 0.2);
  assert.equal(niceLength(0), 0);
  assert.equal(formatLength(500), "500 m");
  assert.equal(formatLength(2000), "2 km");
  assert.equal(formatLength(2500), "2.5 km");
});

// ---- map backgrounds ----

import { backgroundSize, compositeTexels, mixSize, decodeBackground, placementText, shadedRelief, worldBox } from "../src/landscape/logic";

test("a background reply decodes and a short one is refused", () => {
  const b = new ArrayBuffer(8 + 2 * 1 * 4);
  const v = new DataView(b);
  v.setUint32(0, 2, true); v.setUint32(4, 1, true);
  new Uint8Array(b, 8).set([1, 2, 3, 255, 4, 5, 6, 0]);
  const g = decodeBackground(b);
  assert.deepEqual([g.w, g.h], [2, 1]);
  assert.deepEqual([...g.rgba], [1, 2, 3, 255, 4, 5, 6, 0]);
  assert.throws(() => decodeBackground(b.slice(0, 12)));
});

test("a background is sized a few pixels a patch, capped, keeping the world's shape", () => {
  assert.deepEqual(backgroundSize(40, 30), { w: 160, h: 120 });
  assert.deepEqual(backgroundSize(2000, 1000), { w: 2048, h: 1024 });
  assert.deepEqual(backgroundSize(1, 1, 4, 2048), { w: 4, h: 4 });
});

test("flat ground is shaded one value and a slope facing the sun is lighter than one facing away", () => {
  const flat = shadedRelief(new Float32Array(9).fill(5), 3, 3);
  assert.equal(new Set([flat.rgba[0], flat.rgba[4 * 4], flat.rgba[8 * 4]]).size, 1);
  // Heights rising to the east (the slope faces west, toward the north-west sun) against falling to the east.
  const ramp = (s: number) => Float32Array.from({ length: 25 }, (_, i) => s * (i % 5));
  const faces = shadedRelief(ramp(-1), 5, 5).rgba[(2 * 5 + 2) * 4];
  const away = shadedRelief(ramp(1), 5, 5).rgba[(2 * 5 + 2) * 4];
  assert.notEqual(faces, away);
});

test("shaded relief leaves no-data patches transparent", () => {
  const h = new Float32Array([1, -9999, 1, 1]);
  const r = shadedRelief(h, 2, 2);
  assert.equal(r.rgba[1 * 4 + 3], 0);
  assert.equal(r.rgba[0 * 4 + 3], 255);
});

test("compositing mixes toward the background by the opacity and shows patches alone where the background is clear", () => {
  const patches = new Uint8Array([200, 0, 0, 255, 0, 200, 0, 255]); // two patches
  const bg = { w: 2, h: 1, rgba: new Uint8Array([0, 0, 100, 255, 0, 0, 100, 0]) };
  const out = new Uint8Array(8);
  compositeTexels(patches, 2, 1, bg, 0.5, out);
  assert.deepEqual([...out.slice(0, 4)], [100, 0, 50, 255]);
  assert.deepEqual([...out.slice(4, 8)], [0, 200, 0, 255]);
  compositeTexels(patches, 2, 1, bg, 1, out);
  assert.deepEqual([...out.slice(0, 3)], [200, 0, 0]);
  compositeTexels(patches, 2, 1, bg, 0, out);
  assert.deepEqual([...out.slice(0, 3)], [0, 0, 100]);
});

test("a finer background reads the patch under each of its texels", () => {
  const patches = new Uint8Array([10, 10, 10, 255, 250, 250, 250, 255]);
  const bg = { w: 4, h: 1, rgba: new Uint8Array(16) };
  const out = new Uint8Array(16);
  compositeTexels(patches, 2, 1, bg, 1, out);
  assert.deepEqual([out[0], out[4], out[8], out[12]], [10, 10, 250, 250]);
});

test("the world box and the placement note follow the georeference", () => {
  const g = georefFor([100, 200, 300, 400], 10, 10);
  assert.deepEqual(worldBox(g), [100, 200, 300, 400]);
  assert.equal(worldBox(null), null);
  assert.match(placementText(null, null), /stretched/);
  assert.match(placementText(g, null), /same coordinate system/);
  assert.match(placementText(g, "utm.prj"), /utm/);
});

test("mixed at full opacity, every texel inside a patch carries that patch's color, so boundaries stay crisp", () => {
  // 3 by 2 patches, a smooth 7 by 5 background of another size, 4 texels a patch each way.
  const patches = new Uint8Array(3 * 2 * 4);
  const colors = [[10, 20, 30], [200, 100, 50], [0, 255, 0], [9, 9, 9], [90, 80, 70], [255, 0, 255]];
  colors.forEach((c, i) => { patches.set([...c, 255], i * 4); });
  const bg = { w: 7, h: 5, rgba: Uint8Array.from({ length: 7 * 5 * 4 }, (_, i) => (i % 4 === 3 ? 255 : (i * 37) % 256)) };
  const size = mixSize(3, 2);
  assert.deepEqual(size, { w: 12, h: 8 });
  const out = new Uint8Array(size.w * size.h * 4);
  compositeTexels(patches, 3, 2, bg, 1, out, size.w, size.h);
  for (let y = 0; y < size.h; y++) {
    for (let x = 0; x < size.w; x++) {
      const c = colors[Math.floor(y / 4) * 3 + Math.floor(x / 4)], o = (y * size.w + x) * 4;
      assert.deepEqual([out[o], out[o + 1], out[o + 2]], c, `texel ${x},${y}`);
    }
  }
});

test("at lower opacity the background is smooth between its pixels while patch edges still step", () => {
  const patches = new Uint8Array([255, 0, 0, 255, 0, 0, 255, 255]); // two patches side by side
  const bg = { w: 2, h: 1, rgba: new Uint8Array([0, 0, 0, 255, 200, 200, 200, 255]) };
  const out = new Uint8Array(8 * 4);
  compositeTexels(patches, 2, 1, bg, 0, out, 8, 1); // only the background: a ramp, not a step
  const r = Array.from({ length: 8 }, (_, x) => out[x * 4]);
  assert.ok(r.every((v, i) => i === 0 || v >= r[i - 1]));
  assert.ok(new Set(r).size >= 5);
  compositeTexels(patches, 2, 1, bg, 0.5, out, 8, 1);
  const first = [out[0], out[1], out[2]], last = [out[7 * 4], out[7 * 4 + 1], out[7 * 4 + 2]];
  assert.ok(first[0] > first[2] && last[2] > last[0]); // the red patch and the blue patch each keep their own tint
});

test("a larger world gets a texel a patch, a smaller one four", () => {
  assert.deepEqual(mixSize(2000, 1000), { w: 2000, h: 1000 });
  assert.deepEqual(mixSize(100, 50), { w: 400, h: 200 });
  assert.deepEqual(mixSize(1000, 400), { w: 2000, h: 800 });
});

test("a world that covers the whole globe, padded by half a patch, still counts as degrees; meters do not", () => {
  assert.equal(georefFor([-180, 180, -90.62, 90.62], 145, 73)!.geographic, true);
  assert.equal(georefFor([500000, 510000, 5000000, 5007500], 40, 30)!.geographic, false);
  assert.equal(georefFor([-3000, 3000, -3000, 3000], 30, 30)!.geographic, false);
});

test("a world in degrees is described in degrees, patches included, and its scale bar is true ground distance or absent", () => {
  const globe = georefFor([-180, 180, -90.62, 90.62], 145, 73)!;
  assert.equal(extentText(globe), "360° by 181.2°, 2.48° patches");
  assert.equal(patchGroundMeters(globe), null, "too tall for one scale");
  // A region 4 degrees across at latitude 45: a degree of longitude is about 78.7 km there.
  const region = georefFor([10, 14, 43, 47], 40, 40)!;
  assert.equal(region.geographic, true);
  assert.equal(extentText(region), "4° by 4°, 0.1° patches");
  const m = patchGroundMeters(region)!;
  assert.ok(Math.abs(m - 0.1 * 111319.49 * Math.cos((45 * Math.PI) / 180)) < 1e-6, String(m));
  assert.ok(Math.abs(metersPerDegreeLon(0) - 111319.49) < 1e-6);
  assert.ok(metersPerDegreeLon(60) < metersPerDegreeLon(30));
  assert.ok(metersPerDegreeLon(90) > 0, "the poles don't divide by zero");
  // A world in meters keeps its own patch size.
  const utm = georefFor([500000, 510000, 5000000, 5007500], 40, 30)!;
  assert.equal(patchGroundMeters(utm), utm.cellW);
  assert.match(extentText(utm), /patches$/);
});

test("a class that first appears after the scale was made gets a color of its own, and the others keep theirs", () => {
  const first = scaleFor(Float32Array.from([0, 1, 4]), "categorical")!;
  const wider = widenScale(first, Float32Array.from([0, 3, 5, NaN]))!;
  assert.deepEqual(wider.classes, [0, 1, 4, 3, 5]);
  for (const v of [0, 1, 4]) assert.deepEqual(colorOf(wider, v), colorOf(first, v));
  const colors = [0, 1, 3, 4, 5].map((v) => colorOf(wider, v).join());
  assert.equal(new Set(colors).size, 5);
  // the legend lists them in order of value
  assert.deepEqual(legendEntries(wider).map((e) => e.label), ["0", "1", "3", "4", "5"]);
  // nothing new: the same scale; a continuous scale is not touched
  assert.equal(widenScale(wider, Float32Array.from([5, 0])), wider);
  const ramp = scaleFor(Float32Array.from([0, 100]), "sequential")!;
  assert.equal(widenScale(ramp, Float32Array.from([500])), ramp);
});

test("a variable that began as one whole number and has since worn into fractions gets a continuous scale", () => {
  const start = scaleFor(Float32Array.from([1, 1, 1, 1]))!;
  assert.equal(start.kind, "categorical");
  const later = widenScale(start, Float32Array.from([1, 0.5, 1.35, 0.9]))!;
  assert.equal(later.kind, "sequential");
  assert.equal(later.min, Math.fround(0.5));
  assert.equal(later.max, Math.fround(1.35));
  assert.notDeepEqual(colorOf(later, 0.5), colorOf(later, 1.35));
});

test("the 3D view's first height and color are read from @view3d, and from the older @logos:view3d", () => {
  const names = ["elevation", "topsoil", "cover"];
  assert.deepEqual(declaredView3d("; @view3d height=Elevation color=topsoil\nto go end\n", names), { height: "elevation", color: "topsoil" });
  assert.deepEqual(declaredView3d(";; @view3d color=cover", names), { height: null, color: "cover" });
  assert.deepEqual(declaredView3d("to go\nend\n; @view3dx height=elevation", names), { height: null, color: null });
});
