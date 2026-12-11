// The Interface's drawer: what a widget becomes when it is placed, with the settings Logos
// inferred or a concept chart gave.
import { test } from "node:test";
import assert from "node:assert/strict";
import { buttonModeKey, draftOf, pairOps, placeOps, setupAndGo } from "../src/interface/drawer";
import type { UnboundItem } from "../src/ipc";

const item = (p: Partial<UnboundItem>): UnboundItem => ({
  name: "x", role: "parameter", widgetKind: "slider", reason: "", line: 1, column: 1, start: 0, end: 1, ...p,
});

test("a slider from the chart keeps the chart's values", () => {
  const it = item({ name: "initial-fish-stock", min: "0", max: "2000", step: "1", defaultValue: 1000 });
  assert.deepEqual(placeOps(it, draftOf(it), 3, { x: 10.4, y: -5 }), [
    { op: "add", kind: "slider", x: 10, y: 0, name: "initial-fish-stock" },
    { op: "attr", index: 3, name: "min", value: "0" },
    { op: "attr", index: 3, name: "max", value: "2000" },
    { op: "attr", index: 3, name: "step", value: "1" },
    { op: "attr", index: 3, name: "default", value: "1000.0" },
  ]);
});

test("a monitor and a plot from the chart get their label, code and axes", () => {
  const monitor = item({ name: "Go out fishing? (yes)", role: "output", widgetKind: "monitor", display: "Go out fishing? (yes)", source: "count fishers with [ go-out-fishing? ]" });
  assert.deepEqual(placeOps(monitor, draftOf(monitor), 5, { x: 700, y: 20 }), [
    { op: "add", kind: "monitor", x: 700, y: 20, name: "count fishers with [ go-out-fishing? ]" },
    { op: "attr", index: 5, name: "display", value: "Go out fishing? (yes)" },
  ]);
  const plot = item({ name: "Fish stock", role: "output", widgetKind: "plot", display: "Fish stock", source: "plot fish-stock", xAxis: "years", yAxis: "Fish stock" });
  assert.deepEqual(placeOps(plot, { ...draftOf(plot), label: "Stock" }, 6, { x: 0, y: 0 }), [
    { op: "add", kind: "plot", x: 0, y: 0, name: "Stock" },
    { op: "attr", index: 6, name: "xAxis", value: "years" },
    { op: "attr", index: 6, name: "yAxis", value: "Fish stock" },
    { op: "part", index: 6, part: "pen/update", text: "plot fish-stock" },
  ]);
  // A procedure nothing runs is a button that runs it, and runs until pressed again when it ticks.
  const go = item({ name: "go", role: "command", widgetKind: "button", forever: true });
  assert.deepEqual(placeOps(go, draftOf(go), 1, { x: 0, y: 0 }).map((o) => o.op), ["add", "attr"]);
});

test("setup and go are offered together, setup once and go forever, as one batch", () => {
  const cmd = (name: string, forever: boolean) => item({ name, role: "command", widgetKind: "button", forever });
  const setup = cmd("setup", false), go = cmd("go", true), tidy = cmd("tidy", false);
  assert.equal(setupAndGo([tidy, go]), null);
  assert.deepEqual(setupAndGo([tidy, cmd("Go", true), cmd("SETUP", false)])?.map((c) => c.name), ["SETUP", "Go"]);
  assert.equal(setupAndGo([tidy, setup, go])?.[0], setup);
  const ops = pairOps(setup, draftOf(setup), go, draftOf(go), 4, { x: 10, y: 20 });
  assert.deepEqual(ops, [
    { op: "add", kind: "button", x: 10, y: 20, name: "setup" },
    { op: "add", kind: "button", x: 110, y: 20, name: "go" },
    { op: "attr", index: 5, name: "forever", value: "true" },
  ]);
  assert.equal(buttonModeKey(false), "unbound.button_once");
  assert.equal(buttonModeKey(true), "unbound.button_forever");
});
