import { test } from "node:test";
import assert from "node:assert/strict";
import { cardSize, cardSpot, cellIndex, cellOutline, csvRows, featureCells, isLabelsPath, labelSpot, markCells, nearestCell, parseFeatureLabels, worldReady, clearsWorld } from "../src/map/featurelabels";
import { parseHintDoc, writeHints } from "../src/view3d/hintdoc";
import { parsePublicMeta } from "../src/landscape/publicview";

const FILE = [
  "name,kind,x,y,feature,note,source",
  'Canal Ten,canal,12,-4,1,"Dug about AD 900; carries water north",Turney 1929',
  '"Onk Akimel (Salt River)",river,30,-40,river,"The river, ""Onk Akimel"" in O\'odham",USGS NHD',
  "S'edav Va'aki,place,5,5,,,",
].join("\r\n");

test("the names file reads its columns by name, with quoted fields, CRLF and empty columns", () => {
  const f = parseFeatureLabels(FILE);
  assert.deepEqual(f.problems, []);
  assert.equal(f.labels.length, 3);
  assert.deepEqual(f.labels[0], { name: "Canal Ten", kind: "canal", x: 12, y: -4, feature: 1, note: "Dug about AD 900; carries water north", source: "Turney 1929", line: 2 });
  assert.equal(f.labels[1].name, "Onk Akimel (Salt River)");
  assert.equal(f.labels[1].feature, "river");
  assert.equal(f.labels[1].note, 'The river, "Onk Akimel" in O\'odham');
  assert.deepEqual([f.labels[2].kind, f.labels[2].feature, f.labels[2].note], ["place", null, ""]);
});

test("a river's name with an empty feature column names the river; a place's names nothing", () => {
  const f = parseFeatureLabels("name,kind,x,y,feature\nSalt River,river,88,36,\nS'edav Va'aki,place,58,46,\n");
  assert.deepEqual(f.labels.map((l) => l.feature), ["river", null]);
});

test("columns may come in any order; unknown columns (an angle added later) are ignored; a byte-order mark is skipped", () => {
  const f = parseFeatureLabels("\ufeffX,Y,Name,angle\n1,2,Here,30\n");
  assert.deepEqual(f.problems, []);
  assert.deepEqual([f.labels[0].name, f.labels[0].x, f.labels[0].y, f.labels[0].kind], ["Here", 1, 2, "place"]);
});

test("bad rows are skipped and said by line; a missing header column stops the file", () => {
  const f = parseFeatureLabels("name,x,y,feature\nA,1,2,\n,3,4,\nB,one,2,\nC,1,2,canal-x\n");
  assert.deepEqual(f.labels.map((l) => l.name), ["A", "C"]);
  assert.equal(f.labels[1].feature, null);
  assert.deepEqual(f.problems.map((p) => p.line), [3, 4, 5]);
  const g = parseFeatureLabels("name,kind,x\nA,canal,1\n");
  assert.equal(g.labels.length, 0);
  assert.match(g.problems[0].message, /y is missing/);
  assert.equal(parseFeatureLabels("").problems[0].message, "The file is empty.");
});

test("a quoted field may hold a line break, and the next row keeps its own line number", () => {
  const rows = csvRows('a,b\n"x\ny",z\nlast,1');
  assert.deepEqual(rows.map((r) => r.line), [1, 2, 4]);
  assert.deepEqual(rows[1].cells, ["x\ny", "z"]);
});

test("the labels file must stay inside the model's folder", () => {
  for (const ok of ["data/feature-labels.csv", "names.csv", "data/v2/x_y.CSV"]) assert.ok(isLabelsPath(ok), ok);
  for (const bad of ["../x.csv", "data/../../x.csv", "/x.csv", "C:/x.csv", "data\\x.csv", "data/x.txt", "./x.csv", "", undefined]) assert.ok(!isLabelsPath(bad), String(bad));
});

test("the view3d-labels hint reads into both the panel's document and the view's notes, and writes back as it was", () => {
  const code = "; @view3d-labels data/feature-labels.csv\nto setup end\n";
  const d = parseHintDoc(code);
  assert.equal(d.labels, "data/feature-labels.csv");
  assert.deepEqual(d.leftover, []);
  assert.equal(writeHints(code, d), code);
  assert.equal(parsePublicMeta(code, []).labels, "data/feature-labels.csv");
  // A path that leaves the folder is not read, and the panel keeps the line as one it does not understand.
  const out = "; @logos:view3d-labels ../secret.csv\n";
  assert.equal(parsePublicMeta(out, []).labels ?? null, null);
  assert.deepEqual(parseHintDoc(out).leftover, ["; @logos:view3d-labels ../secret.csv"]);
});

// A 4 by 3 world, pxcor 0..3, pycor 0..2 (top row first): canal 2 runs along the middle row, the river is the bottom row.
const G = { w: 4, h: 3, minPxcor: 0, maxPycor: 2 };
const canal = Float32Array.from([0, 0, 0, 0, 2, 2, 2, 0, 0, 0, 0, 0]);
const river = Float32Array.from([0, 0, 0, 0, 0, 0, 0, 0, 0.9, 0.8, 0.7, 0.2]);

test("a canal's number and the river pick out their own cells; a feature the grids lack picks none", () => {
  assert.deepEqual([...featureCells(2, canal, river)!], [0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0]);
  assert.deepEqual([...featureCells("river", canal, river)!], [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0]);
  assert.equal(featureCells(7, canal, river), null);
  assert.equal(featureCells(null, canal, river), null);
  assert.equal(featureCells(2, null, river), null);
  assert.equal(cellIndex(G, 1, 1), 5);
  assert.equal(cellIndex(G, 4, 1), -1);
});

test("the outline goes round the cells' outer edges only", () => {
  const segs = cellOutline(featureCells(2, canal, river)!, G);
  // Three cells in a row: three tops, three bottoms, two ends.
  assert.equal(segs.length, 8);
  assert.ok(segs.some((s) => s[0] === -0.5 && s[2] === -0.5));
  assert.ok(segs.some((s) => s[0] === 2.5 && s[2] === 2.5));
  assert.deepEqual(nearestCell(featureCells(2, canal, river)!, G, 3, 1), [2, 1]);
});

test("a name whose anchor is on water or a canal moves to the nearest open patch; on open ground it stays", () => {
  const busy = Uint8Array.from([0, 0, 0, 0, 1, 1, 1, 0, 1, 1, 1, 0]);
  const at = (x: number, y: number) => ({ name: "n", kind: "canal", x, y, feature: 2, note: "", source: "", line: 2 });
  assert.deepEqual(labelSpot(at(0, 2), busy, G), [0, 2]);
  const moved = labelSpot(at(1, 1), busy, G);
  assert.equal(busy[cellIndex(G, moved[0], moved[1])], 0);
  assert.deepEqual(moved, [1, 2]);
  assert.deepEqual(labelSpot(at(1, 1), null, G), [1, 1]);
});

test("a model's marks (its turtles, out to half their size) are cells a name keeps off; hidden ones are not", () => {
  const m = markCells([1, 3], [1, 0], [1, 1], [0, 1], 2, G);
  assert.deepEqual([...m], [0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
  const big = markCells([1], [1], [3], [0], 1, G);
  assert.equal([...big].filter((v) => v).length, 9);
});

test("the card goes where it covers no other name, on the preferred side when that is clear, and stays inside the picture", () => {
  const name: [number, number, number, number] = [100, 100, 160, 120];
  const area = { w: 400, h: 300 }, card = { w: 120, h: 50 };
  // Nothing in the way: above, as preferred, centered on the name.
  assert.deepEqual(cardSpot(name, card, area, [], true), { x: 130, top: 44, up: true });
  // Another name right above: the card goes below instead.
  const below = cardSpot(name, card, area, [[90, 50, 170, 95]], true);
  assert.equal(below.up, false);
  assert.equal(below.top, 126);
  // A name near the top: above would leave the picture, so below.
  assert.equal(cardSpot([100, 10, 160, 30], card, area, [], true).up, false);
  // Near the right edge: the card is pulled inside.
  assert.equal(cardSpot([370, 100, 398, 120], card, area, [], false).x, 340);
  // The size grows with the note and is capped.
  const l = { name: "n", kind: "canal", x: 0, y: 0, feature: 1, note: "x".repeat(200), source: "A map", line: 2 };
  assert.equal(cardSize(l).w, 260);
  assert.ok(cardSize(l).h > cardSize({ ...l, note: "short" }).h);
});

test("names wait for setup: a tick count means ready, with no count only a finished setup press does", () => {
  // A model with reset-ticks: no count before setup (null), a count after; a missing frame is not ready either.
  assert.equal(worldReady(null, null, 1), false);
  assert.equal(worldReady(undefined, null, 1), false);
  assert.equal(worldReady(0, null, 1), true);
  assert.equal(worldReady(250, null, 1), true);
  // A model that never calls reset-ticks: no count at all, so the press decides; a press still running, or one on another model, does not count.
  assert.equal(worldReady(null, { model: 1, done: false }, 1), false);
  assert.equal(worldReady(null, { model: 2, done: true }, 1), false);
  assert.equal(worldReady(null, { model: 1, done: true }, 1), true);
  assert.equal(worldReady(undefined, { model: 1, done: true }, 1), true);
  assert.equal(worldReady(null, { model: 1, done: true }, null), false);
});

test("a clear-all in the command center empties the world, so the names wait for setup again", () => {
  assert.equal(clearsWorld("clear-all"), true);
  assert.equal(clearsWorld("ca"), true);
  assert.equal(clearsWorld("  CA ; start over"), true);
  assert.equal(clearsWorld("clear-patches"), true);
  assert.equal(clearsWorld("cp"), true);
  assert.equal(clearsWorld("ask patches [ ca ]"), true);
  assert.equal(clearsWorld("setup"), false);
  assert.equal(clearsWorld("print canal-count"), false);
  assert.equal(clearsWorld("; ca"), false);
  assert.equal(clearsWorld("set cap 3"), false);
});

test("a reset leaves no names: a mark for another model, or an unfinished one, is not ready", () => {
  // Opening a model or clear-all sets the mark to null; the world then needs a tick count or a new finished press.
  assert.equal(worldReady(null, null, 7), false);
  assert.equal(worldReady(null, { model: 7, done: false }, 7), false);
});
