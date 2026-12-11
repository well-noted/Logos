// Concept charts: settings from the user's file, kinds, names in shapes, edges, the legend,
// where the next block goes, the names Build code gives, and the marks for sliders and random
// variation.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_SHAPES, blockMark, chartFrom, conceptEdge, conceptKindOf, conceptLegend, edgeSlider, edgeValue, layoutLegend, nameFrom,
  beforeEnd, nearestSide, nextConceptId, nextPlace, pathEnds, sidedEdge,
  shapeHeight, shapeOf, shapePath, singularOf, storedAs, wrapLabel,
} from "../src/flow/shapes";

test("chart settings from the settings file keep what is valid", () => {
  assert.deepEqual(chartFrom(undefined), { timeUnit: "year", direction: "down", shapes: DEFAULT_SHAPES });
  const c = chartFrom({ timeUnit: " season ", direction: "right", shapes: { state: "hexagon", natural: "blob" }, colors: { social: "#336699", note: "red" } });
  assert.equal(c.timeUnit, "season");
  assert.equal(c.direction, "right");
  assert.equal(shapeOf(c, "state"), "hexagon");
  // An unknown shape or a color that isn't #rrggbb is the default.
  assert.equal(shapeOf(c, "natural"), "ellipse");
  assert.deepEqual(c.colors, { social: "#336699" });
  assert.equal(chartFrom({ direction: "up", timeUnit: "" }).direction, "down");
  assert.equal(shapeOf({ timeUnit: "year", direction: "down", shapes: {} }, "decision"), "diamond");
});

test("kinds are stored as a block kind and a role", () => {
  assert.equal(conceptKindOf({ id: "concept:1", kind: "process", role: "natural" }), "natural");
  assert.equal(conceptKindOf({ id: "concept:2", kind: "process" }), "social");
  assert.equal(conceptKindOf({ id: "concept:3", kind: "state" }), "state");
  // A block of the code isn't a concept block, whatever its kind.
  assert.equal(conceptKindOf({ id: "decision:FISHERS", kind: "decision" }), null);
  assert.deepEqual(storedAs("natural"), { kind: "process", role: "natural" });
  assert.deepEqual(storedAs("decision"), { kind: "decision", role: null });
  assert.equal(nextConceptId(["proc:GO", "concept:2", "concept:10", "concept:x"]), "concept:11");
  assert.equal(nextConceptId([]), "concept:1");
});

test("names wrap at spaces into the lines a shape has", () => {
  assert.deepEqual(wrapLabel("Fish stock", 15), ["Fish stock"]);
  assert.deepEqual(wrapLabel("Go out fishing this year?", 15), ["Go out fishing", "this year?"]);
  assert.deepEqual(wrapLabel("Farmers decide whether to plow more land", 15), ["Farmers decide", "whether to plo…"]);
  assert.deepEqual(wrapLabel("Supercalifragilistic", 10, 2), ["Supercalif", "ragilistic"]);
  assert.deepEqual(wrapLabel("   ", 10), []);
});

test("shapes have outlines and heights", () => {
  assert.equal(shapePath("diamond", 180, 84), "M90 0L180 42L90 84L0 42Z");
  assert.equal(shapePath("rectangle", 10, 5), "M0 0H10V5H0Z");
  assert.match(shapePath("ellipse", 180, 56), /^M0 28A90 28/);
  assert.equal(shapeHeight("diamond"), 84);
  assert.equal(shapeHeight("rounded"), 56);
});

test("edges run down the chart, beside it, and back around", () => {
  const a = { x: 0, y: 0, w: 180, h: 56 };
  // The next step below: bottom to top.
  assert.match(conceptEdge(a, { x: 0, y: 120, w: 180, h: 56 }, "down").d, /^M90 56C/);
  // A second branch below and beside: out of the side, down into the top.
  assert.equal(conceptEdge(a, { x: 240, y: 120, w: 180, h: 56 }, "down", true).d, "M180 28C330 28 330 28 330 120");
  // Any other edge there goes bottom to top, so it doesn't cross the blocks of its row.
  assert.match(conceptEdge(a, { x: 240, y: 120, w: 180, h: 56 }, "down").d, /^M90 56C/);
  // Where a branch joins the next step, below and to the left: bottom to top, between rows.
  assert.match(conceptEdge({ x: 240, y: 0, w: 180, h: 56 }, { x: 0, y: 120, w: 180, h: 56 }, "down").d, /^M330 56C/);
  // A branch beside it: side to side.
  assert.match(conceptEdge(a, { x: 240, y: 0, w: 180, h: 56 }, "down").d, /^M180 28C/);
  // Back up to the first step: out of the right side and around.
  const back = conceptEdge({ x: 0, y: 360, w: 180, h: 56 }, a, "down");
  assert.match(back.d, /^M180 388C230 388 230 28 180 28$/);
  // Left to right, the next step is to the right; going back loops under.
  assert.match(conceptEdge(a, { x: 240, y: 0, w: 180, h: 56 }, "right").d, /^M180 28C/);
  assert.match(conceptEdge({ x: 480, y: 0, w: 180, h: 56 }, a, "right").d, /^M570 56C570 106/);
  // Labels sit near the start and the end.
  const g = conceptEdge(a, { x: 0, y: 200, w: 180, h: 56 }, "down");
  assert.ok(g.start.y < g.end.y && g.start.y > 56 && g.end.y < 200);
});

test("the next block goes one step on, beside anything in the way", () => {
  const from = { x: 0, y: 0, w: 180, h: 84 };
  assert.deepEqual(nextPlace(from, 56, "down", []), { x: 0, y: 120 });
  // A decision's second branch goes beside the first.
  assert.deepEqual(nextPlace(from, 56, "down", [{ x: 0, y: 120, w: 180, h: 56 }]), { x: 240, y: 120 });
  assert.deepEqual(nextPlace(from, 56, "right", [{ x: 240, y: 0, w: 180, h: 56 }]), { x: 240, y: 120 });
});

test("the legend names the chart's shapes and edges by meaning", () => {
  const c = chartFrom({ timeUnit: "season", shapes: { state: "hexagon" } });
  const marks = conceptLegend(c, new Set(["state", "decision"]), new Set(["leadsTo", "influences"]));
  assert.deepEqual(marks.map((m) => m.label), ["Decision", "State", "Leads to (within a season)", "Influences (+ more, − less)"]);
  assert.deepEqual(marks[1].mark, { shape: "hexagon", kind: "state" });
  // A chart with no blocks yet shows every kind.
  assert.equal(conceptLegend(c, new Set(), new Set()).length, 6);
  const l = layoutLegend(marks, 300);
  assert.equal(l.items[0].x, 0);
  assert.ok(l.items.some((i) => i.y > 0), "wraps into rows");
  assert.ok(l.width <= 300 && l.height >= 40);
});

test("the names Build code gives match logos_project::flow::build", () => {
  assert.equal(nameFrom("Fish grow and spawn"), "fish-grow-and-spawn");
  assert.equal(nameFrom("  Go out fishing? "), "go-out-fishing?");
  assert.equal(nameFrom("Farmer's plot (ha)"), "farmers-plot-ha");
  assert.equal(nameFrom("3 rivers"), "n-3-rivers");
  assert.equal(singularOf("fishers"), "fisher");
  assert.equal(singularOf("wolves"), "wolf");
  assert.equal(singularOf("families"), "family");
  assert.equal(singularOf("sheep"), "a-sheep");
  assert.equal(singularOf("fishing-boats"), "fishing-boat");
  assert.equal(singularOf("people"), "person");
});

test("marks show what is a slider and what varies at random", () => {
  // The chart's default for rates and thresholds is kept only when it is set.
  assert.equal(chartFrom({ rateSliders: true }).rateSliders, true);
  assert.equal(chartFrom({ rateSliders: "yes" }).rateSliders, undefined);
  assert.equal(blockMark({ id: "concept:1", kind: "state", slider: true }), "slider");
  assert.equal(blockMark({ id: "concept:2", kind: "agent", slider: true }), "slider");
  assert.equal(blockMark({ id: "concept:3", kind: "process", role: "natural", conventions: ["random"] }), "random");
  // A mark a kind can't have, or a block of the code, shows nothing.
  assert.equal(blockMark({ id: "concept:4", kind: "decision", slider: true }), null);
  assert.equal(blockMark({ id: "var:OBSERVER:X", kind: "state", slider: true }), null);
  const kinds: Record<string, "natural" | "state" | "decision"> = { w: "natural", s: "state", t: "state", d: "decision" };
  const kindOf = (id: string) => kinds[id] ?? null;
  assert.equal(edgeValue(kindOf, { from: "w", to: "s", kind: "influences" }), "rate");
  assert.equal(edgeValue(kindOf, { from: "s", to: "d", kind: "influences" }), "threshold");
  assert.equal(edgeValue(kindOf, { from: "s", to: "t", kind: "influences" }), "effect");
  assert.equal(edgeValue(kindOf, { from: "s", to: "w", kind: "influences" }), null);
  assert.equal(edgeValue(kindOf, { from: "w", to: "d", kind: "leadsTo" }), null);
  const c = chartFrom({});
  assert.equal(edgeSlider({}, c), false);
  assert.equal(edgeSlider({ slider: true }, c), true);
  assert.equal(edgeSlider({ slider: null }, { ...c, rateSliders: true }), true);
  assert.equal(edgeSlider({ slider: false }, { ...c, rateSliders: true }), false);
  // The legend lists the marks the chart uses, after its edges.
  const marks = conceptLegend(c, new Set(["state"]), new Set(["influences"]), new Set(["random", "slider"]));
  assert.deepEqual(marks.slice(-2).map((m) => m.label), ["Slider on the Interface", "Varies at random"]);
  assert.equal(conceptLegend(c, new Set(["state"]), new Set()).length, 1);
});

test("a line joins its blocks at the sides chosen, and leaves each straight out of its side", () => {
  const a = { x: 0, y: 0, w: 100, h: 40 }, b = { x: 300, y: 200, w: 100, h: 40 };
  const g = sidedEdge(a, b, "left", "top");
  assert.deepEqual(pathEnds(g.d), { from: { x: 0, y: 20 }, to: { x: 350, y: 200 } });
  assert.match(g.d, /^M0 20C-\d/, "out of the left side, to the left");
  // A side not chosen faces the other end.
  assert.deepEqual(pathEnds(sidedEdge(a, b, "bottom", null).d)?.to, { x: 350, y: 200 });
  // The side's dot nearest the pointer, within reach.
  assert.equal(nearestSide(b, { x: 352, y: 205 }, 20), "top");
  assert.equal(nearestSide(b, { x: 340, y: 220 }, 20), null, "the middle of the block: the layout's side");
  assert.deepEqual(beforeEnd("M0 0L0 100L50 100", 18), { x: 32, y: 100 });
});
