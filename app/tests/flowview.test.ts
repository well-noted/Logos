// What the Concept view draws, and where a new block goes (flowview.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { inConceptView, keepInView, stateOwners } from "../src/flow/view";

const blocks = [
  { id: "concept:1", kind: "process", role: "social" },
  { id: "concept:2", kind: "state", container: "agent:OBSERVER" },
  { id: "concept:3", kind: "agent" },
  { id: "concept:4", kind: "state", container: "concept:3" },
  { id: "agent:OBSERVER", kind: "agent" },
  { id: "agent:PATCHES", kind: "agent" },
  { id: "proc:GO", kind: "process" },
];

test("the Concept view draws an ownerless state's container and every agent type of the chart", () => {
  const owners = stateOwners(blocks);
  assert.deepEqual([...owners].sort(), ["agent:OBSERVER", "concept:3"]);
  const shown = blocks.filter((b) => inConceptView(b, "proc:GO", owners, true)).map((b) => b.id);
  assert.deepEqual(shown, ["concept:1", "concept:3", "agent:OBSERVER", "proc:GO"], "patches hold no state, so they stay out");
  const without = blocks.filter((b) => inConceptView(b, "proc:GO", owners, false)).map((b) => b.id);
  assert.deepEqual(without, ["concept:1", "proc:GO"], "with states off it is the time step alone");
});

test("a block placed out of view goes into view, and the canvas stays where it is", () => {
  const v = { panX: 24, panY: 24, zoom: 1, width: 900, height: 600 };
  assert.deepEqual(keepInView({ x: 100, y: 100 }, v), { x: 100, y: 100 });
  const far = keepInView({ x: 5000, y: 5000 }, v);
  assert.ok(24 + far.x <= 900 - 240 && 24 + far.y <= 600 - 140, "inside, with room for the box");
  const before = keepInView({ x: -500, y: -500 }, v);
  assert.ok(24 + before.x >= 10 && 24 + before.y >= 10);
  const z = keepInView({ x: 5000, y: 100 }, { ...v, zoom: 0.5 });
  assert.equal(24 + z.x * 0.5, 900 - 240);
});
