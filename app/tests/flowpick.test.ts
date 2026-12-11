// Picking several Flowchart items.
import { test } from "node:test";
import assert from "node:assert/strict";
import { boxPick, lockAxis, togglePick } from "../src/flow/pick";

test("Ctrl or Shift and a click adds to what is picked, or takes it out", () => {
  // The selected block and the clicked one are picked together.
  assert.deepEqual(togglePick([], "a", "b"), { picked: ["a", "b"], selected: "b" });
  assert.deepEqual(togglePick(["a", "b"], "b", "c"), { picked: ["a", "b", "c"], selected: "c" });
  // Taking one out of two leaves a single selection.
  assert.deepEqual(togglePick(["a", "b"], "b", "b"), { picked: [], selected: "a" });
  // Nothing selected: the click selects.
  assert.deepEqual(togglePick([], null, "a"), { picked: [], selected: "a" });
  // The selected block clicked again: nothing left.
  assert.deepEqual(togglePick([], "a", "a"), { picked: [], selected: null });
});

test("a box picks what it touches, drawn in any direction", () => {
  const rects = [
    { id: "a", r: { x: 0, y: 0, w: 100, h: 50 } },
    { id: "b", r: { x: 200, y: 0, w: 100, h: 50 } },
    { id: "c", r: null },
  ];
  assert.deepEqual(boxPick(rects, -10, -10, 50, 20), ["a"]);
  assert.deepEqual(boxPick(rects, 250, 40, -5, 10), ["a", "b"]);
  assert.deepEqual(boxPick(rects, 120, 0, 180, 60), []);
});

test("Shift keeps a drag in line, along the way it has gone further", () => {
  assert.deepEqual(lockAxis(40, 12, true), { dx: 40, dy: 0 });
  assert.deepEqual(lockAxis(-5, -30, true), { dx: 0, dy: -30 });
  assert.deepEqual(lockAxis(40, 12, false), { dx: 40, dy: 12 });
});
