// Starting values from setup: which concept states the
// chart's Setup block draws a line to, and what a drop from setup on an agent block adds.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { Block, Diagram } from "../src/flow/types";
import { CHART_SETUP, type SetRequest, hasStart, rowStartedBy, setAdditions, startOf } from "../src/flow/setup";

const block = (id: string, kind: string, name: string, more: Partial<Block> = {}): Block => ({
  id, kind: kind as Block["kind"], name, state: "bound", x: 0, y: 0, width: 180, height: 36, ...more,
});
const drop = (owner: string, from = "proc:SETUP"): SetRequest => ({ from, owner, ownerName: "patches", left: 0, top: 0, at: { x: 0, y: 0 } });

test("Setup draws a line to the states whose description says what they start at", () => {
  const state = (description: string) => block("concept:1", "state", "Soil", { state: "planned", description });
  assert.ok(hasStart(state("Starts at 0.5.")));
  assert.ok(hasStart(state("Water in the soil; initially 0.3")));
  assert.ok(hasStart(state("20 at the start")));
  assert.ok(!hasStart(state("Water in the soil, from 0 to 1")));
  // Only states.
  assert.ok(!hasStart(block("concept:2", "process", "Rain", { description: "starts at dawn" })));
  assert.equal(CHART_SETUP.startsWith("concept:"), false, "never a block of the chart");
});

test("a drop from setup sets a variable, declaring it when the agents don't have it yet", () => {
  const d: Diagram = {
    blocks: [
      block("agent:PATCHES", "agent", "patches"),
      block("var:PATCHES:COUNTDOWN", "variable", "countdown", { owner: "agent:PATCHES" }),
      block("proc:SETUP", "process", "setup"),
    ],
    edges: [], schedules: [], missing: [],
  };
  assert.deepEqual(setAdditions(d, drop("agent:PATCHES"), "moisture", "random-float 1"), [
    { add: "variable", owner: "agent:PATCHES", name: "moisture" },
    { add: "set", procedure: "proc:SETUP", owner: "agent:PATCHES", name: "moisture", value: "random-float 1" },
  ]);
  // A variable the patches have, in any case: only the line that sets it.
  assert.deepEqual(setAdditions(d, drop("agent:PATCHES"), "Countdown", "0"), [
    { add: "set", procedure: "proc:SETUP", owner: "agent:PATCHES", name: "Countdown", value: "0" },
  ]);
});

test("a row says what gives it its starting value, and a slider says which row it starts", () => {
  const d: Diagram = {
    blocks: [
      block("agent:PATCHES", "agent", "patches"),
      block("var:PATCHES:SOIL", "variable", "soil", { container: "agent:PATCHES" }),
      block("var:PATCHES:WATER", "variable", "water", { container: "agent:PATCHES" }),
      block("var:PATCHES:SEED", "variable", "seed", { container: "agent:PATCHES" }),
      block("concept:1", "state", "Debt", { state: "planned", container: "agent:OBSERVER", description: "Starts at 0." }),
      block("param:INITIAL-SOIL", "parameter", "initial-soil"),
      block("proc:SETUP", "process", "setup"),
    ],
    edges: [{ from: "proc:SETUP", to: "var:PATCHES:WATER", kind: "writes", count: 1 }],
    schedules: [], missing: [],
  };
  const at = (id: string) => d.blocks.find((b) => b.id === id)!;
  assert.equal(startOf(d, at("var:PATCHES:SOIL"))?.kind, "slider");
  assert.match(startOf(d, at("var:PATCHES:SOIL"))!.title, /initial-soil/);
  assert.equal(startOf(d, at("var:PATCHES:WATER"))?.kind, "setup");
  assert.equal(startOf(d, at("concept:1"))?.kind, "setup");
  assert.equal(startOf(d, at("var:PATCHES:SEED")), null);
  assert.equal(rowStartedBy(d, at("param:INITIAL-SOIL")), "soil");
});
