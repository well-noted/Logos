// Widget labels on the Interface tab: full names, the tip's
// text, descriptions from the Flowchart, and how a name is laid out in the room it has.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { Widget, WidgetData } from "../src/ipc";
import {
  MIN_TRACK, descriptionsFrom, nameLines, sliderLayout, tipText, widgetName, widgetTip, widgetVariable, widthToFit,
} from "../src/interface/widgetlabel";

const widget = (data: WidgetData, display?: string | null, element = data.kind): Widget => ({
  index: 3, element, x: 10, y: 950, width: 190, height: 50, oldSize: false, display, data, problems: [],
});

const slider = (variable: string, units: string | null, display?: string) => widget({
  kind: "slider", variable, min: "0", max: "1", step: "0.05", value: 0.8, units, vertical: false,
}, display);

test("a widget's name is its display name, or what NetLogo shows without one", () => {
  assert.equal(widgetName(slider("listing-cost", "$/acre", "listing-cost (assumption)")), "listing-cost (assumption)");
  assert.equal(widgetName(slider("storm-chance-winter", null, "")), "storm-chance-winter");
  assert.equal(widgetName(widget({ kind: "monitor", source: "  count homesteads ", precision: 0, fontSize: 11 })), "count homesteads");
  assert.equal(widgetName(widget({ kind: "button", source: "go\nwait 1", forever: true, agentKind: "Observer", disableUntilTicks: false })), "go");
  assert.equal(widgetVariable(slider("listing-cost", null)), "LISTING-COST");
  assert.equal(widgetVariable(widget({ kind: "monitor", source: "ticks", precision: 0, fontSize: 11 })), null);
});

test("descriptions come from concept blocks built into a slider and from planned parameters", () => {
  const d = descriptionsFrom([
    { id: "concept:4", code: "param:DROUGHT-SEVERITY", description: " How far rain falls below its normal. " },
    { id: "param:LISTING-COST", description: "What listing costs an acre." },
    { id: "concept:9", code: "var:TOPSOIL", description: "Topsoil on a patch." },
    { id: "concept:5", code: "param:RAIN-VARIABILITY", description: "" },
    { id: "concept:6", code: "param:DROUGHT-SEVERITY", description: "A second block keeps the first one's." },
  ]);
  assert.deepEqual([...d.entries()], [
    ["DROUGHT-SEVERITY", "How far rain falls below its normal."],
    ["LISTING-COST", "What listing costs an acre."],
  ]);
});

test("a slider's tip has its whole name, range, units, variable and description", () => {
  const d = new Map([["LISTING-COST", "What listing costs an acre."]]);
  const t = widgetTip(slider("listing-cost", "$/acre", "listing-cost (assumption)"), d)!;
  assert.deepEqual(t, {
    name: "listing-cost (assumption)",
    detail: "0 to 1, in steps of 0.05; units: $/acre; variable listing-cost",
    description: "What listing costs an acre.",
  });
  assert.equal(tipText(t), "listing-cost (assumption). 0 to 1, in steps of 0.05; units: $/acre; variable listing-cost. What listing costs an acre.");
  // The variable isn't repeated when it is the name.
  assert.equal(widgetTip(slider("storm-chance-winter", "Dec-Feb"), d)!.detail, "0 to 1, in steps of 0.05; units: Dec-Feb");
});

test("a monitor's tip says what it reports; other widgets have none", () => {
  const m = widget({ kind: "monitor", source: "wheat-price", precision: 2, fontSize: 11, units: "$/bu" }, "wheat price ($/bu)");
  assert.deepEqual(widgetTip(m, new Map()), { name: "wheat price ($/bu)", detail: "reports wheat-price; units: $/bu" });
  const long = widget({ kind: "monitor", source: `ifelse-value x\n  [ ${"a".repeat(300)} ]`, precision: 2, fontSize: 11 }, "x");
  const detail = widgetTip(long, new Map())!.detail!;
  assert.ok(detail.length <= 170 && detail.endsWith("…") && !detail.includes("\n"), detail);
  assert.equal(widgetTip(widget({ kind: "output", fontSize: 11 }), new Map()), null);
  const sw = widget({ kind: "switch", variable: "show-wind?", on: true });
  assert.deepEqual(widgetTip(sw, new Map([["SHOW-WIND?", "Draws the wind."]])), { name: "show-wind?", detail: undefined, description: "Draws the wind." });
});

// A 190-wide slider: 174 inside, 40 down; 11 px names, 14 px lines, a 16 px track.
const base = { inner: 174, height: 40, line: 14, track: 16, gap: 6, lineGap: 2 };

test("a name and value that fit stay on one line, as NetLogo draws them", () => {
  assert.deepEqual(sliderLayout({ ...base, name: 100, value: 40 }), { layout: "row", nameLines: 1 });
});

test("a long name gets the line to itself, and the value moves beside the track", () => {
  // "storm-chance-winter" with "0.80 Dec-Feb": 120 + 6 + 75 > 174.
  assert.deepEqual(sliderLayout({ ...base, name: 120, value: 75 }), { layout: "split", nameLines: 1 });
});

test("a name wider than the widget wraps when the height leaves room for another line", () => {
  assert.deepEqual(sliderLayout({ ...base, name: 200, value: 40 }), { layout: "split", nameLines: 1 });
  assert.deepEqual(sliderLayout({ ...base, height: 60, name: 200, value: 40 }), { layout: "split", nameLines: 2 });
  // Never more lines than the name needs.
  assert.deepEqual(sliderLayout({ ...base, height: 120, name: 200, value: 40 }), { layout: "split", nameLines: 2 });
});

test("a short name isn't cut to keep a long value: the track gets narrower instead", () => {
  // "wind-from" with "225 deg (0 north)".
  assert.deepEqual(sliderLayout({ ...base, name: 60, value: 115 }), { layout: "split", nameLines: 1 });
});

test("when the value would leave too little track, the row stays", () => {
  assert.deepEqual(sliderLayout({ ...base, inner: 120, name: 100, value: 120 - MIN_TRACK }), { layout: "row", nameLines: 1 });
  assert.equal(sliderLayout({ ...base, inner: 120, name: 100, value: 120 - MIN_TRACK - 7 }).layout, "split");
});

test("name lines: as many as needed and as fit, at least one", () => {
  assert.equal(nameLines(30, 14, 300, 174), 2);
  assert.equal(nameLines(60, 14, 300, 174), 2);
  assert.equal(nameLines(60, 14, 600, 174), 4);
  assert.equal(nameLines(10, 14, 600, 174), 1);
  assert.equal(nameLines(27.6, 13.75, 300, 174), 2);
  assert.equal(nameLines(30, 0, 300, 174), 1);
});

test("the width to fit a name is rounded up to fives and never narrower", () => {
  assert.equal(widthToFit(190, 213.4, 14), 230);
  assert.equal(widthToFit(190, 120, 14), 190);
  assert.equal(widthToFit(200, 200, 14), 220);
});
