// Widget labels and variables (widgetlabels.ts): which widgets NetLogo 7.0.4 would name wrongly.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { Widget } from "../src/ipc";
import { widgetName } from "../src/interface/widgetlabel";
import { LABEL_NOTE, LABEL_TAG, labelMismatches, labelsOf, mismatchText, repairText, stripLabels } from "../src/interface/widgetlabels";

function widget(element: string, index: number, display: string | null | undefined, data: Record<string, unknown>): Widget {
  return { index, element, x: 0, y: 0, width: 10, height: 10, oldSize: false, display, data: { kind: element, ...data } as unknown as Widget["data"], problems: [] };
}

const ws = [
  widget("slider", 0, "a", { variable: "a" }),
  widget("slider", 1, "ridge-wear (assumption)", { variable: "ridge-wear" }),
  widget("switch", 2, "b? (note)", { variable: "b?" }),
  widget("chooser", 3, "Choice (x)", { variable: "c" }),
  widget("slider", 9, "V", { variable: "v" }),
  widget("chooser", 4, null, { variable: "d" }),
  widget("monitor", 5, "a free label", { source: "ticks" }),
  widget("input", 6, "ignored", { variable: "prompt" }),
  widget("plot", 7, "My plot", {}),
  widget("button", 8, "go", { source: "go" }),
];

test("a slider or chooser whose label differs from its variable is found, ignoring case", () => {
  const m = labelMismatches(ws);
  assert.deepEqual(m.map((x) => [x.index, x.element, x.variable, x.label]), [
    [1, "slider", "ridge-wear", "ridge-wear (assumption)"],
    [3, "chooser", "c", "Choice (x)"],
  ]);
});

test("labels that are free are no problem: switches, monitors, plots, buttons, input boxes, widgets with no label", () => {
  assert.deepEqual(labelMismatches(ws.slice(4)), []);
  assert.deepEqual(labelMismatches([ws[2]]), [], "NetLogo 7.0.4 names a switch by its variable");
  assert.deepEqual(labelMismatches([]), []);
});

test("the warning names what it found and the repair says what it will do", () => {
  const m = labelMismatches(ws);
  assert.match(mismatchText(m), /2 widgets have labels that differ/);
  assert.match(mismatchText(m), /ridge-wear \(labeled "ridge-wear \(assumption\)"\)/);
  assert.match(mismatchText(m.slice(0, 1)), /^A widget has a label/);
  assert.match(mismatchText(Array.from({ length: 6 }, () => m[0])), /and 2 more/);
  assert.match(repairText(m), /keep the old text as a label that only Logos shows/);
  assert.doesNotMatch(repairText(m), /units/);
});

test("a widget shows its Logos-only label, else its display text, else its variable", () => {
  const slider = (display: string | null, label?: string | null): Widget => ({ ...widget("slider", 0, display, { variable: "ridge-wear" }), label });
  assert.equal(widgetName(slider("ridge-wear", "ridge-wear (assumption)")), "ridge-wear (assumption)");
  assert.equal(widgetName(slider("ridge-wear")), "ridge-wear");
  assert.equal(widgetName(slider(null)), "ridge-wear");
  assert.equal(widgetName(slider("ridge-wear", "")), "ridge-wear");
  assert.match(LABEL_NOTE, /Shown in Logos; NetLogo shows the variable name/);
});

test("label lines are taken out of the code for telling whether the compiled code changed", () => {
  const code = "to go end\n\n; @logos:label a One\n;; @logos:label  b Two\n";
  assert.equal(stripLabels(code), "to go end\n\n");
  assert.equal(stripLabels("to go end\n"), "to go end\n");
  // Another tag, a half-named tag and a code line are not label lines.
  const other = "; @logos:labels a x\nshow \"; @logos:label a x\"\nto go ; @logos:label a x\nend\n";
  assert.equal(stripLabels(other), other);
  // The line with no variable or text still carries the tag, as in the host's strip.
  assert.equal(stripLabels("; @logos:label\nto go end\n"), "to go end\n");
});

test("a hand edit of a label line is noticed by comparing the labels the code declares", () => {
  const a = "to go end\n; @logos:label Rate Birth rate\n";
  assert.deepEqual(labelsOf(a), ["rate Birth rate"]);
  assert.deepEqual(labelsOf(a), labelsOf("; @logos:label rate  Birth rate \nto go end\n"), "case of the variable, spacing and place don't matter");
  assert.notDeepEqual(labelsOf(a), labelsOf("to go end\n; @logos:label rate Other\n"));
  assert.deepEqual(labelsOf("to go end\n"), []);
  // The first line for a variable counts, as in the host; a half line doesn't.
  assert.deepEqual(labelsOf("; @logos:label a One\n; @logos:label a Two\n; @logos:label b\n"), ["a One"]);
});

test("@widget-label is the spelling the editor writes; @logos:label is still read", () => {
  const neutral = "to go end\n; @widget-label a One\n;; @widget-label  b Two\n";
  const legacy = "to go end\n; @logos:label a One\n;; @logos:label  b Two\n";
  assert.deepEqual(labelsOf(neutral), ["a One", "b Two"]);
  assert.deepEqual(labelsOf(neutral), labelsOf(legacy));
  assert.equal(stripLabels(neutral), "to go end\n");
  assert.equal(stripLabels(legacy), "to go end\n");
  assert.equal(stripLabels("; @widget-labels a x\nto go end\n"), "; @widget-labels a x\nto go end\n", "another word is no tag");
  assert.equal(LABEL_TAG, "@widget-label");
});
