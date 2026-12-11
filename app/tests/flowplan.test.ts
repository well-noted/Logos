// A variable's starting value from a slider: what the
// Flowchart adds for a new or planned variable and for one already in the code.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { Block } from "../src/flow/types";
import { fromPlanned, plannedWithSlider, sliderAdditions } from "../src/flow/plan";

const planned = (id: string, name: string, owner: string, slider = false): Block => ({
  id, kind: "variable", name, owner, state: "planned", x: 40, y: 80, width: 180, height: 22, slider,
});

test("a new global is the slider itself; other variables start from an initial- slider", () => {
  assert.deepEqual(sliderAdditions("agent:OBSERVER", "rainfall", true), [{ add: "parameter", name: "rainfall", widget: "slider" }]);
  assert.deepEqual(sliderAdditions("agent:PATCHES", "potential-wheat", true), [
    { add: "variable", owner: "agent:PATCHES", name: "potential-wheat" },
    { add: "parameter", name: "initial-potential-wheat", widget: "slider" },
    { add: "set", procedure: "proc:SETUP", owner: "agent:PATCHES", name: "potential-wheat", value: "initial-potential-wheat" },
  ]);
  // A global already declared in the code keeps its declaration.
  assert.deepEqual(sliderAdditions("agent:OBSERVER", "price", false).map((a) => a.add), ["parameter", "set"]);
});

test("a planned variable keeps the choice, and its code includes the slider", () => {
  const wheat = planned("var:PATCHES:POTENTIAL-WHEAT", "potential-wheat", "agent:PATCHES");
  assert.deepEqual(fromPlanned(wheat), [{ add: "variable", owner: "agent:PATCHES", name: "potential-wheat" }]);
  const marked = plannedWithSlider(wheat, true);
  assert.equal(marked.id, wheat.id);
  assert.equal(marked.slider, true);
  assert.equal(fromPlanned({ ...wheat, slider: true }).length, 3);
  // A planned global becomes a planned slider in its place.
  const rain = plannedWithSlider(planned("var:OBSERVER:RAINFALL", "rainfall", "agent:OBSERVER"), true);
  assert.deepEqual([rain.id, rain.kind, rain.detail], ["param:RAINFALL", "parameter", "slider"]);
});
