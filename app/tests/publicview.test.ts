// The public look: a model's own hints, the heights for drawing, the picture, and the honest caption.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  GROUND_HIGH, GROUND_LOW, WATER_COLOR, bilinear, listOfStrings, riverLabelSpot, widenRiver, classLegend, displayHeights, groundColor, aboutShort, compassVector, countText, referenceNote, settingsDiffer, honestyCaption, isReader, naturalImage, parsePublicMeta, refWord, settingNumber, quantile, riverness, scenarioOf, words,
  type ClassDef,
} from "../src/landscape/publicview";

const names = ["elevation", "land-cover", "accum", "canal", "canal-order", "canal-flow"];
const CODE = `
extensions [ landscape ]
; @logos:view3d height=elevation color=land-cover
; @logos:view3d look=natural
; @logos:view3d-class land-cover 0 "Open desert" ground
; @logos:view3d-class land-cover 3 "Field, watered" #5f9a46
; @logos:view3d-class land-cover 5 "Canal carrying water" water
; @logos:view3d-class Land-Cover 1 "Field, dry" #b69a4a
; @logos:view3d-class nonsense 0 "Ignored" ground
; @logos:view3d-class land-cover 9 "Bad color" #xyz
; @logos:view3d-water river=ACCUM above=0.2 canal=canal order=canal-order flow=canal-flow names=canal-names
; @logos:view3d-place 408475 3699946 "S'edav Va'aki (platform mound)"
; @logos:view3d-place x y "Not numbers"
; @logos:view3d-label river "Salt River"
to go end
`;

test("a quoted phrase stays one word", () => {
  assert.deepEqual(words('land-cover 3 "Field, watered" #5f9a46'), ["land-cover", "3", "Field, watered", "#5f9a46"]);
  assert.deepEqual(words(""), []);
});

test("the model's hints are read: classes in order, water variables, places and the river's name", () => {
  const m = parsePublicMeta(CODE, names);
  assert.equal(m.natural, true);
  const cls = m.classes.get("land-cover")!;
  assert.deepEqual(cls.map((c) => [c.value, c.label, c.kind]), [[0, "Open desert", "ground"], [1, "Field, dry", "color"], [3, "Field, watered", "color"], [5, "Canal carrying water", "water"]]);
  assert.deepEqual(cls[2].color, [0x5f, 0x9a, 0x46]);
  assert.ok(!m.classes.has("nonsense"), "a name that is not a patch variable is passed over");
  assert.deepEqual(m.water, { river: "accum", above: 0.2, canal: "canal", order: "canal-order", flow: "canal-flow", names: "canal-names" });
  assert.deepEqual(m.places, [{ x: 408475, y: 3699946, label: "S'edav Va'aki (platform mound)", note: null }]);
  assert.equal(m.riverLabel, "Salt River");
});

test("a model with no hints gets nothing, and the plain view tag does not turn the natural look on", () => {
  const m = parsePublicMeta("globals [ a ]\n; @logos:view3d height=elevation color=land-cover\nto go end", names);
  assert.equal(m.natural, false);
  assert.equal(m.classes.size, 0);
  assert.equal(m.water, null);
  assert.deepEqual(m.places, []);
  // A hint that only looks like ours is not one.
  assert.equal(parsePublicMeta("; @logos:view3dx look=natural", names).natural, false);
});

test("the legend uses the model's words, with the ground, water and class colors", () => {
  const cls = parsePublicMeta(CODE, names).classes.get("land-cover")!;
  const l = classLegend(cls, GROUND_LOW, WATER_COLOR);
  assert.deepEqual(l.map((e) => e.label), ["Open desert", "Field, dry", "Field, watered", "Canal carrying water"]);
  assert.deepEqual(l[0].color, GROUND_LOW);
  assert.deepEqual(l[3].color, WATER_COLOR);
  assert.deepEqual(classLegend(undefined, GROUND_LOW, WATER_COLOR), []);
});

test("the ground is tan, a little darker where it is higher", () => {
  assert.deepEqual(groundColor(0, 0, 10), GROUND_LOW);
  assert.deepEqual(groundColor(10, 0, 10), GROUND_HIGH);
  assert.deepEqual(groundColor(99, 0, 10), GROUND_HIGH);
  assert.deepEqual(groundColor(5, 5, 5), GROUND_LOW);
});

test("quantiles read the data and skip no-data", () => {
  const v = Float32Array.from([-9999, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  assert.equal(quantile(v, 0), 1);
  assert.equal(quantile(v, 1), 10);
  assert.equal(quantile(Float32Array.from([-9999]), 0.5), null);
});

test("a butte is squeezed so it stops being a needle, and the plain ground is not touched", () => {
  const w = 10, h = 10;
  const z = new Float32Array(w * h).fill(100);
  z[55] = 400; // one tall butte
  const out = displayHeights(z, w, h, 0);
  assert.equal(out[0], 100);
  assert.ok(out[55] <= 200 && out[55] > 100, String(out[55]));
  assert.equal(z[55], 400, "the model's heights are unchanged");
});

test("smoothing removes a one-patch cut and leaves a broad slope alone", () => {
  const w = 12, h = 12;
  const slope = new Float32Array(w * h);
  for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) slope[j * w + i] = 100 + i; // a plain ramp
  const cut = Float32Array.from(slope);
  for (let j = 0; j < h; j++) cut[j * w + 6] -= 30; // a straight ditch one patch wide
  const out = displayHeights(cut, w, h, 1);
  assert.ok(Math.abs(out[5 * w + 6] - slope[5 * w + 6]) < 4, `the ditch is gone: ${out[5 * w + 6]} against ${slope[5 * w + 6]}`);
  const plain = displayHeights(slope, w, h, 2);
  for (const j of [3, 5, 8]) assert.ok(Math.abs(plain[j * w + 6] - slope[j * w + 6]) < 1.5, "a ramp stays a ramp");
  // No-data stays no-data.
  const holes = Float32Array.from(slope);
  holes[30] = -9999;
  assert.equal(displayHeights(holes, w, h, 2)[30], -9999);
});

test("interpolation is exact at patch centers, between them in the middle, and empty next to no-data", () => {
  const a = Float32Array.from([0, 10, 20, 30]);
  assert.equal(bilinear(a, 2, 2, 0, 0), 0);
  assert.equal(bilinear(a, 2, 2, 0.5, 0.5), 15);
  assert.equal(bilinear(a, 2, 2, -3, 9), 20, "clamped to the edge");
  assert.ok(Number.isNaN(bilinear(Float32Array.from([0, -9999, 20, 30]), 2, 2, 0.5, 0.5)));
});

test("what the model counts as river is strong and grows with the water; weaker flows are faint threads", () => {
  const acc = Float32Array.from([0, 100, 150, 250, 600, 1000]);
  const r = riverness(acc, 0.2);
  assert.equal(r[0], 0);
  assert.equal(r[1], 0, "10 percent of the largest: nothing");
  assert.ok(r[2] > 0 && r[2] < 0.35, `15 percent is a faint thread: ${r[2]}`);
  assert.ok(r[3] >= 0.65, `25 percent is river: ${r[3]}`);
  assert.ok(r[3] < r[4] && r[4] < r[5]);
  assert.ok(Math.abs(r[5] - 1) < 1e-6);
  assert.deepEqual(Array.from(riverness(Float32Array.from([0, 1, 0, 3]), 0)), [0, 1, 0, 1], "without a share, any flow is river");
  assert.deepEqual(Array.from(riverness(new Float32Array(3), 0.2)), [0, 0, 0]);
});

test("the picture: ground, a class painted over it with a soft edge, and the river in blue", () => {
  const w = 6, h = 6, k = 4;
  const heights = new Float32Array(w * h).fill(100);
  const classValues = new Float32Array(w * h);
  for (let j = 0; j < h; j++) for (let i = 3; i < w; i++) classValues[j * w + i] = 3; // the right half is "Field, watered"
  const river = new Float32Array(w * h);
  for (let i = 0; i < w; i++) river[1 * w + i] = 1; // a river along the second row
  const classes: ClassDef[] = [{ value: 3, label: "Field, watered", kind: "color", color: [0x5f, 0x9a, 0x46] }, { value: 0, label: "Open", kind: "ground", color: null }];
  const img = naturalImage({ heights, w, h, k, classValues, classes, river });
  assert.equal(img.w, w * k);
  assert.equal(img.h, h * k);
  const at = (x: number, y: number) => Array.from(img.rgba.slice((y * img.w + x) * 4, (y * img.w + x) * 4 + 4));
  assert.deepEqual(at(1, 20), [...GROUND_LOW, 255], "open ground is the tan");
  const field = at(20, 20);
  assert.ok(Math.abs(field[0] - 0x5f) < 25 && Math.abs(field[1] - 0x9a) < 25 && field[3] === 255, `the field is green: ${field}`);
  const water = at(12, 4); // the middle of the river's row (patch row 1: texels 2 to 5)
  assert.ok(water[2] > water[0] + 60, `the river is blue: ${water}`);
  // Soft edge: moving across the field's edge the color changes in steps, not at once.
  const row = Array.from({ length: img.w }, (_, x) => at(x, 20)[0]);
  assert.ok(row.filter((v) => v > GROUND_LOW[0] - 5).length > 5 && row.some((v) => v < 200));
});

test("without classes or a river the picture is just the ground", () => {
  const img = naturalImage({ heights: new Float32Array(9).fill(5), w: 3, h: 3, k: 2, classValues: null, classes: [], river: null });
  assert.deepEqual(Array.from(img.rgba.slice(0, 4)), [...GROUND_LOW, 255]);
});

test("the caption says in plain words what is not the real thing", () => {
  const info = {
    name: "S'edav Va'aki, AD 1100", eraLabel: "AD 1100",
    layers: [
      { name: "relief", kind: "relief", basis: "stand-in", confidence: null, description: null },
      { name: "canals", kind: "hydrology", basis: "reconstructed", confidence: 0.25, description: null },
    ],
  };
  const c = honestyCaption(info)!;
  assert.match(c, /today's ground, used as a stand-in for AD 1100, so modern roads and ditches show on it/);
  assert.match(c, /Canals: reconstructed \(a rough estimate, not certain\)/);
  assert.match(honestyCaption({ ...info, layers: [{ name: "river", kind: "hydrology", basis: "stand-in", confidence: 0.25, description: null }] })!, /River: a stand-in \(a rough estimate, not certain\)\./);
  assert.doesNotMatch(c, /confidence|0\.25/, "no bare numbers in the caption");
  assert.equal(honestyCaption({ name: null, eraLabel: null, layers: [{ name: "relief", kind: "relief", basis: "measured", confidence: null, description: null }] }), null);
  assert.equal(honestyCaption(null), null);
});

test("the canals' names are read from the list the model prints", () => {
  assert.deepEqual(listOfStrings('["Canal Ten and Cross Cut" "Canal Four" "A \\"quoted\\" one"]'), ["Canal Ten and Cross Cut", "Canal Four", 'A "quoted" one']);
  assert.deepEqual(listOfStrings("[]"), []);
  assert.deepEqual(listOfStrings("[1 2 3]"), []);
});

test("the river's name goes at the middle of its strongest stretch, and nowhere when there is no river", () => {
  const w = 7;
  const r = new Float32Array(w * 3);
  for (let i = 0; i < w; i++) r[1 * w + i] = 1; // a river along the middle row
  r[0] = 0.4; // a faint stream elsewhere
  assert.deepEqual(riverLabelSpot(r, w), [3, 1]);
  assert.equal(riverLabelSpot(new Float32Array(9), 3), null);
  assert.equal(riverLabelSpot(Float32Array.from([0.3, 0.2, 0.1, 0.4]), 2), null, "only faint flows: no river to name");
});

test("a river worked out from today's ground says it follows today's channels", () => {
  const info = { name: "x", eraLabel: "AD 1100", layers: [{ name: "relief", kind: "relief", basis: "stand-in", confidence: null, description: null }] };
  assert.match(honestyCaption(info, { riverFromGround: true })!, /The river is worked out from the ground, so it also follows modern channels and ditches\.$/);
  assert.doesNotMatch(honestyCaption(info)!, /river/i);
  const measured = { name: "x", eraLabel: null, layers: [{ name: "relief", kind: "relief", basis: "measured", confidence: null, description: null }] };
  assert.equal(honestyCaption(measured, { riverFromGround: true }), null, "a measured ground has no such caveat");
});

test("a strong river patch spreads to its neighbors a little weaker, and a faint thread does not", () => {
  const w = 9, h = 9;
  const r = new Float32Array(w * h);
  r[4 * w + 4] = 1; // the strongest: two patches out
  r[1 * w + 1] = 0.7; // river: one patch out
  r[7 * w + 7] = 0.3; // a faint thread
  const o = widenRiver(r, w, h);
  assert.equal(o[4 * w + 4], 1);
  assert.ok(o[4 * w + 5] > 0.8 && o[4 * w + 5] < 1, "next to it, a little weaker");
  assert.ok(o[4 * w + 6] > 0.6 && o[4 * w + 6] < o[4 * w + 5], "two out, weaker again");
  assert.equal(o[4 * w + 7], 0, "not three");
  assert.ok(o[1 * w + 2] > 0.5 && o[1 * w + 2] < 0.7);
  assert.equal(o[1 * w + 3], 0, "a plain river patch spreads one patch only");
  assert.equal(o[7 * w + 8], 0, "a faint thread stays a thread");
  assert.equal(r[4 * w + 5], 0, "the input is unchanged");
});

test("a model can say in plain words what the picture is and which settings to show", () => {
  const code = [
    '; @logos:view3d-about "Fields along a river. Water runs through canals."',
    '; @logos:view3d-show river-flow "River flow"',
    '; @logos:view3d-show bad;name "Nope"',
  ].join("\n");
  const m = parsePublicMeta(code, []);
  assert.equal(m.about, "Fields along a river. Water runs through canals.");
  assert.deepEqual(m.shows, [{ name: "river-flow", label: "River flow", note: null }]);
  assert.equal(parsePublicMeta("", []).about, null);
});

test("a lone patch of a class is still drawn, as a soft round blob rather than a square", () => {
  const w = 5, h = 5;
  const cls = new Float32Array(w * h);
  cls[2 * w + 2] = 3;
  const img = naturalImage({ heights: new Float32Array(w * h).fill(5), w, h, k: 4, classValues: cls, classes: [{ value: 3, label: "F", kind: "color", color: [0, 200, 0] }], river: null });
  const px = (x: number, y: number) => Array.from(img.rgba.slice((y * img.w + x) * 4, (y * img.w + x) * 4 + 3));
  assert.ok(px(10, 10)[1] > px(10, 10)[0], "green at the middle of the patch");
  assert.deepEqual(px(0, 0), [...GROUND_LOW], "ground away from it");
});

test("the river's name goes on a river cell, clear of the canals", () => {
  const w = 12;
  const r = new Float32Array(w * 3);
  for (let i = 0; i < w; i++) r[1 * w + i] = 1; // a river along the middle row
  const mid = riverLabelSpot(r, w)!;
  assert.deepEqual(mid, [5, 1], "with no canals, about the middle");
  // A canal comes in at the middle: the name moves along the river, still on a river cell.
  const away = riverLabelSpot(r, w, [[6, 1], [5, 1], [7, 1]])!;
  assert.ok(r[away[1] * w + away[0]] >= 0.65, "on a river cell");
  assert.ok(Math.hypot(away[0] - 6, away[1] - 1) >= 3 && Math.hypot(away[0] - 5, away[1] - 1) >= 3 && Math.hypot(away[0] - 7, away[1] - 1) >= 3, "not within 3 patches of the canal");
  // Faint flows are no river; every river cell beside a canal still gets a name on the river.
  assert.equal(riverLabelSpot(Float32Array.from([0.6, 0.5, 0.2]), 3), null);
  const all = riverLabelSpot(r, w, [[0, 1], [4, 1], [8, 1], [11, 1]])!;
  assert.ok(r[all[1] * w + all[0]] >= 0.65);
});

test("a model can name its settings (a dry year, a usual year) and add a note that gives the numbers a scale", () => {
  const code = [
    '; @logos:view3d-show river-flow "River flow" "8 is a usual year; 4 or less is a dry one"',
    '; @logos:view3d-scenario river-flow <= 4 "A dry year"',
    '; @logos:view3d-scenario river-flow <= 12 "A usual year"',
    '; @logos:view3d-scenario river-flow > 12 "A wet year"',
    '; @logos:view3d-scenario river-flow ~ 3 "ignored: not an operator"',
    '; @logos:view3d-scenario river-flow < lots "ignored: not a number"',
  ].join("\n");
  const m = parsePublicMeta(code, []);
  assert.deepEqual(m.shows, [{ name: "river-flow", label: "River flow", note: "8 is a usual year; 4 or less is a dry one" }]);
  assert.equal(m.scenarios.length, 3);
  const at = (v: number) => scenarioOf(m.scenarios, new Map([["river-flow", v]]));
  assert.equal(at(2), "A dry year");
  assert.equal(at(4), "A dry year");
  assert.equal(at(8), "A usual year");
  assert.equal(at(30), "A wet year");
  assert.equal(scenarioOf(m.scenarios, new Map()), null, "no value, no name");
  assert.equal(scenarioOf([], new Map([["x", 1]])), null);
});

test("watered fields fade into dry ones over a few patches", () => {
  const w = 8, h = 3;
  const cls = new Float32Array(w * h);
  [3, 3, 3, 2, 2, 1, 1, 1].forEach((v, i) => { for (let y = 0; y < h; y++) cls[y * w + i] = v; });
  const classes = [
    { value: 3, label: "watered", kind: "color" as const, color: [0, 160, 0] as [number, number, number] },
    { value: 2, label: "some", kind: "color" as const, color: [120, 160, 0] as [number, number, number] },
    { value: 1, label: "dry", kind: "color" as const, color: [180, 120, 0] as [number, number, number] },
  ];
  const img = naturalImage({ heights: new Float32Array(w * h).fill(5), w, h, k: 4, classValues: cls, classes, river: null });
  const red = (px: number) => img.rgba[((1 * 4 + 2) * img.w + px) * 4]; // the middle row of patches
  const xs = Array.from({ length: w }, (_, i) => red(i * 4 + 2));
  for (let i = 1; i < w; i++) assert.ok(xs[i] >= xs[i - 1] - 1, "from green toward brown along the row");
  assert.ok(xs[7] - xs[0] > 20, "and it does get there");
  const steps = xs.slice(1).map((v, i) => v - xs[i]);
  assert.ok(Math.max(...steps) < (xs[7] - xs[0]) * 0.6, "in steps, not one jump");
});

test("a model can ask for counts to show, only with reporters that read", () => {
  const code = [
    '; @logos:view3d-count "fields watered" "count patches with [land-cover = 3]" "count patches with [land-cover >= 1 and land-cover <= 3]"',
    '; @logos:view3d-count "bad" "ask patches [ set pcolor red ]" "count patches"',
    '; @logos:view3d-count "also bad" "count patches ; die" "count patches"',
    '; @logos:view3d-place 1 2 "A mound" "A raised platform."',
    '; @logos:view3d-place 3 4 "No note"',
  ].join("\n");
  const m = parsePublicMeta(code, []);
  assert.equal(m.counts.length, 1);
  assert.deepEqual(m.counts[0], { label: "fields watered", part: "count patches with [land-cover = 3]", whole: "count patches with [land-cover >= 1 and land-cover <= 3]" });
  assert.equal(m.places[0].note, "A raised platform.");
  assert.equal(m.places[1].note, null);
  assert.equal(isReader("count turtles with [wealth > 3]"), true);
  assert.equal(isReader("mean [elevation] of patches"), true);
  for (const bad of ["", "ask turtles [ die ]", "setup", "count patches\nsetup", "run \"setup\"", "count patches; go"]) assert.equal(isReader(bad), false, bad);
  assert.equal(countText("fields watered", "112", "340"), "112 of 340 fields watered");
  assert.equal(countText("fields watered", "1234", "5678"), "1,234 of 5,678 fields watered");
  assert.equal(countText("x", "NaN", "4"), null);
  assert.equal(countText("x", "-1", "4"), null);
});

test("the long sentence under the title is cut to the sentences that fit, with the rest kept for a click", () => {
  const t = "One short. Two is a bit longer than one. Three is here too. Four closes it.";
  assert.deepEqual(aboutShort(t, 200), { short: t, rest: null });
  const cut = aboutShort(t, 30);
  assert.equal(cut.short, "One short.");
  assert.equal(cut.rest, "Two is a bit longer than one. Three is here too. Four closes it.");
  assert.equal(aboutShort("A very very long first sentence that is over the limit.", 10).short, "A very very long first sentence that is over the limit.", "the first sentence always stays");
  assert.deepEqual(aboutShort("No full stop at all", 5), { short: "No full stop at all", rest: null });
});

test("faint water threads are drawn very faintly so a modern ditch is not mistaken for the river", () => {
  const acc = Float32Array.from([100, 15, 8, 0]);
  const r = riverness(acc, 0.2);
  assert.ok(r[0] >= 0.65, "the river");
  assert.ok(r[1] > 0 && r[1] <= 0.12 + 1e-6, "a thread below the river's threshold is at most a faint 0.12");
  assert.ok(r[2] < r[1] + 1e-6);
});

test("a model can give its own river as a reporter, which replaces the flow-accumulation variable", () => {
  const m = parsePublicMeta('; @logos:view3d-river "ifelse-value (member? self river) [1] [0]"\n; @logos:view3d-river "ask patches [ die ]"', []);
  assert.equal(m.riverWhere, "ifelse-value (member? self river) [1] [0]", "the one that only reads (the second is refused and does not replace it)");
  assert.equal(parsePublicMeta("", []).riverWhere, null);
});

test("a model can name a recording to compare with, and a run at other settings is told so", () => {
  const m = parsePublicMeta('; @logos:view3d-reference "A usual year" reference/usual-year river-flow seepage field-need', []);
  assert.deepEqual(m.reference, { label: "A usual year", folder: "reference/usual-year", scenario: "river-flow", others: ["seepage", "field-need"], scenarioName: "river-flow", scenarioFixed: false, compare: ["seepage", "field-need"], extended: false });
  assert.equal(parsePublicMeta('; @logos:view3d-reference "Only two"', []).reference, null);
  const recorded = { "river-flow": 8, seepage: 2, "field-need": 4 };
  assert.deepEqual(settingsDiffer(recorded, new Map([["seepage", 2], ["field-need", 4]]), ["seepage", "field-need"]), []);
  assert.deepEqual(settingsDiffer(recorded, new Map([["seepage", 3], ["field-need", 4]]), ["seepage", "field-need"]), ["seepage"]);
  assert.deepEqual(settingsDiffer(recorded, new Map(), ["seepage"]), ["seepage"], "a setting that could not be read counts as different");
  assert.equal(referenceNote([]), null);
  assert.match(referenceNote(["seepage"])!, /Other settings \(seepage\) are not what this recording was made with/);
});

test("a model can say which way its river runs, by a compass word or degrees", () => {
  assert.deepEqual(compassVector("west"), [-1, 0]);
  assert.deepEqual(compassVector("north"), [0, -1]);
  assert.deepEqual(compassVector("East"), [1, 0]);
  assert.deepEqual(compassVector("180"), [0, 1]);
  assert.equal(compassVector("sideways"), null);
  assert.equal(compassVector(undefined), null);
  const m = parsePublicMeta('; @logos:view3d-river "ifelse-value (member? self river) [1] [0]" west', []);
  assert.deepEqual(m.riverFlow, [-1, 0]);
  assert.equal(parsePublicMeta('; @logos:view3d-river "ifelse-value (member? self river) [1] [0]"', []).riverFlow, null);
});

test("a hint can name a reporter of the model in place of a patch variable, a tint and a haze are read", () => {
  const m = parsePublicMeta([
    '; @logos:view3d-class land-kind 1 "Wheat field" #d9a441',
    '; @logos:view3d-class land-kinds 1 "Not a name the model has" #d9a441',
    '; @logos:view3d-tint "1 - min (list 1 topsoil)" #e6d3a3 "Soil worn away"',
    '; @logos:view3d-tint "ask patches [ set topsoil 0 ]" #e6d3a3 "A reporter that changes things"',
    '; @logos:view3d-haze "min (list 1 (dust-days-this-month / 8))" #be915a "Dust in the air"',
  ].join("\n"), ["topsoil", "land-kind"]);
  assert.equal(m.classes.get("land-kind")?.[0].label, "Wheat field");
  assert.equal(m.classes.has("land-kinds"), false, "a name the model does not have is passed over");
  assert.equal(m.tints.length, 1, "a tint that would change the model is refused");
  assert.deepEqual(m.tints[0].color, [230, 211, 163]);
  assert.equal(m.haze?.label, "Dust in the air");
  assert.equal(parsePublicMeta('; @logos:view3d-haze "go" #be915a "No"', []).haze, null);
  assert.equal(parsePublicMeta('; @logos:view3d-tint "topsoil" red "Bad color"', ["topsoil"]).tints.length, 0);
});

test("a tint pulls the patches it names toward its color and a haze turns the whole picture", () => {
  const w = 4, h = 4, heights = new Float32Array(w * h).fill(5);
  const none = naturalImage({ heights, w, h, k: 2, classValues: null, classes: [], river: null });
  const values = new Float32Array(w * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < 2; x++) values[y * w + x] = 1; // the west half is worn
  const worn = naturalImage({ heights, w, h, k: 2, classValues: null, classes: [], river: null, tints: [{ values, color: [255, 255, 255] }] });
  const px = (img: { w: number; rgba: Uint8ClampedArray }, x: number, y: number) => Array.from(img.rgba.slice((y * img.w + x) * 4, (y * img.w + x) * 4 + 3));
  assert.ok(px(worn, 0, 3)[2] > px(none, 0, 3)[2] + 20, "the worn side is pulled toward white");
  assert.deepEqual(px(worn, 7, 3), px(none, 7, 3), "the side that is not worn is as it was");
  const hazy = naturalImage({ heights, w, h, k: 2, classValues: null, classes: [], river: null, haze: { amount: 1, color: [190, 145, 90] } });
  assert.ok(px(hazy, 3, 3)[2] < px(none, 3, 3)[2] - 12, "a haze of amber lowers the blue");
  const clear = naturalImage({ heights, w, h, k: 2, classValues: null, classes: [], river: null, haze: { amount: 0, color: [190, 145, 90] } });
  assert.deepEqual(Array.from(clear.rgba), Array.from(none.rgba), "no haze changes nothing");
});

test("a reference line may give a switch's value, steps and a seed, and a switch compares as 1 or 0", () => {
  assert.deepEqual(refWord("river-flow"), { kind: "setting", name: "river-flow", fixed: null });
  assert.deepEqual(refWord("soil-conservation?=true"), { kind: "setting", name: "soil-conservation?", fixed: true });
  assert.deepEqual(refWord("drought-severity=40"), { kind: "setting", name: "drought-severity", fixed: 40 });
  assert.deepEqual(refWord("steps:120"), { kind: "steps", n: 120 });
  assert.deepEqual(refWord("seed:-7"), { kind: "seed", n: -7 });
  assert.equal(refWord("steps:0"), null);
  assert.equal(refWord("two words"), null);
  assert.equal(settingNumber("true"), 1);
  assert.equal(settingNumber("false"), 0);
  assert.equal(settingNumber("2.5"), 2.5);
  assert.ok(Number.isNaN(settingNumber("")));
  const plain = parsePublicMeta('; @logos:view3d-reference "A usual year" reference/usual-year river-flow seepage field-need', []).reference!;
  assert.equal(plain.extended, false);
  assert.deepEqual(plain.compare, ["seepage", "field-need"]);
  assert.equal(plain.scenarioFixed, false);
  const line = '; @logos:view3d-reference "With soil conservation" reference/conservation soil-conservation?=true shelterbelts?=true end-with-period?=true steps:120 seed:1935 drought-severity';
  const ext = parsePublicMeta(line, []).reference!;
  assert.equal(ext.extended, true);
  assert.equal(ext.scenarioName, "soil-conservation?");
  assert.equal(ext.scenarioFixed, true);
  assert.deepEqual(ext.compare, ["drought-severity"], "a value that is part of what the recording is is not one that must match");
  assert.equal(ext.others.length, 5);
});
