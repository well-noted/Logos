// Widgets follow the variables they show: a command that sets one moves its widget.
import { test } from "node:test";
import assert from "node:assert/strict";
import { withWidgetValues } from "../src/interface/widgetvalues";
import type { Widget } from "../src/ipc";

const base = { x: 0, y: 0, width: 100, height: 40, color: null, display: null, oldSize: false };
function widgets(): Widget[] {
  return [
    { ...base, index: 0, element: "slider", data: { kind: "slider", variable: "density", min: "0", max: "99", step: "1", value: 57, units: null, vertical: false } },
    { ...base, index: 1, element: "switch", data: { kind: "switch", variable: "on?", on: false } },
    { ...base, index: 2, element: "chooser", data: { kind: "chooser", variable: "mode", choices: [{ kind: "string", code: '"a"', label: "a" }, { kind: "string", code: '"b"', label: "b" }], current: 0 } },
    { ...base, index: 3, element: "input", data: { kind: "input", variable: "label", inputType: "string", value: "x", multiline: false } },
  ] as unknown as Widget[];
}

test("every kind of value widget follows its variable", () => {
  const before = widgets();
  const after = withWidgetValues(before, [
    { index: 0, value: { kind: "number", value: 62 } },
    { index: 1, value: { kind: "bool", value: true } },
    { index: 2, value: { kind: "choice", value: 1 } },
    { index: 3, value: { kind: "text", value: "hello" } },
  ]);
  assert.notEqual(after, before);
  assert.equal((after[0].data as { value: number }).value, 62);
  assert.equal((after[1].data as { on: boolean }).on, true);
  assert.equal((after[2].data as { current: number }).current, 1);
  assert.equal((after[3].data as { value: string }).value, "hello");
  assert.equal((before[0].data as { value: number }).value, 57, "the input isn't changed");
});

test("nothing changes when the values are the ones shown, or don't fit", () => {
  const before = widgets();
  const same = withWidgetValues(before, [
    { index: 0, value: { kind: "number", value: 57 } },
    { index: 1, value: { kind: "number", value: 1 } },
    { index: 9, value: { kind: "bool", value: true } },
  ]);
  assert.equal(same, before);
});
