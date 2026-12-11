import { test } from "node:test";
import assert from "node:assert/strict";
import { dropEdits, flowOrder, mergeEdits, mergedName, noteEdits, splitEdits, splitParts } from "../src/flow/reshape";

// Dust-Bowl's drafted flow, shortened: Weather → Soil → July? (yes) → Harvest → Debt too high?
// (yes) → Abandon land; both "no"s → Plow land.
const step = (n: number, name: string, role: "natural" | "social", code?: string, parts?: string[]) =>
  ({ id: `concept:${n}`, kind: "process", role, name, code, parts, x: 0, y: n * 110 });
const decision = (n: number, name: string) => ({ id: `concept:${n}`, kind: "decision", role: null, name, x: 0, y: n * 110 });
const chart = {
  blocks: [
    step(1, "Weather", "natural", "proc:WEATHER"),
    step(2, "Update moisture and cover", "natural", undefined, ["proc:UPDATE-MOISTURE", "proc:UPDATE-COVER"]),
    decision(3, "July?"),
    step(4, "Harvest and sell wheat", "social", "proc:HARVEST-AND-SELL-WHEAT"),
    decision(5, "Debt too high?"),
    step(6, "Abandon land", "social", "proc:ABANDON-LAND"),
    step(7, "Plow land", "social", "proc:PLOW-LAND"),
    { id: "proc:UPDATE-MOISTURE", kind: "process", name: "update-moisture", x: 0, y: 0 },
    { id: "proc:UPDATE-COVER", kind: "process", name: "update-cover", x: 0, y: 0 },
    { id: "proc:HARVEST-AND-SELL-WHEAT", kind: "process", name: "harvest-and-sell-wheat", x: 0, y: 0 },
  ],
  edges: [
    { from: "concept:1", to: "concept:2", kind: "leadsTo" },
    { from: "concept:2", to: "concept:3", kind: "leadsTo" },
    { from: "concept:3", to: "concept:4", kind: "yes" },
    { from: "concept:3", to: "concept:7", kind: "no" },
    { from: "concept:4", to: "concept:5", kind: "leadsTo" },
    { from: "concept:5", to: "concept:6", kind: "yes" },
    { from: "concept:5", to: "concept:7", kind: "no" },
    { from: "concept:6", to: "concept:7", kind: "leadsTo" },
  ],
  schedules: [{ entry: "proc:HARVEST-AND-SELL-WHEAT", steps: [{ block: "proc:SELL" }, { block: "proc:PAY-DEBT" }] }],
};

test("steps merge into one concept with a name from theirs, standing for all their code", () => {
  assert.equal(mergedName(["Erode topsoil", "Restore topsoil"]), "Erode and restore topsoil");
  assert.equal(mergedName(["Update moisture", "Update cover", "Erode topsoil"]), "Update moisture and cover; erode topsoil");
  assert.equal(mergedName(["July?", "Harvest and sell wheat", "Debt too high?", "Abandon land"]), "In July: harvest and sell wheat; abandon land if debt too high");
  // The July branch, merged: one social step at July's place, standing for the procedures.
  const edits = mergeEdits(chart, ["concept:6", "concept:3", "concept:4", "concept:5"], "concept:8");
  assert.deepEqual(edits[0], {
    op: "add",
    block: { id: "concept:8", kind: "process", role: "social", name: "In July: harvest and sell wheat; abandon land if debt too high", owner: null, x: 0, y: 330 },
  });
  assert.deepEqual(edits[1], { op: "parts", id: "concept:8", parts: ["proc:HARVEST-AND-SELL-WHEAT", "proc:ABANDON-LAND"] });
  // The soil step leads into it, and it leads on to plowing.
  assert.deepEqual(edits.filter((e) => e.op === "connect"), [
    { op: "connect", from: "concept:2", to: "concept:8", kind: "leadsTo" },
    { op: "connect", from: "concept:8", to: "concept:7", kind: "leadsTo" },
  ]);
  assert.deepEqual(edits.slice(-2), [{ op: "remove", ids: ["concept:3", "concept:4", "concept:5", "concept:6"] }, { op: "layout" }]);
});

test("a concept breaks apart into the steps of its code", () => {
  // Merged parts come apart; a single procedure breaks into the procedures it runs.
  assert.deepEqual(splitParts(chart, chart.blocks[1] as never), ["proc:UPDATE-MOISTURE", "proc:UPDATE-COVER"]);
  assert.deepEqual(splitParts(chart, chart.blocks[3] as never), ["proc:SELL", "proc:PAY-DEBT"]);
  assert.deepEqual(splitParts(chart, chart.blocks[0] as never), []);
  const edits = splitEdits(chart, "concept:2", ["concept:8", "concept:9"]);
  assert.deepEqual(edits.filter((e) => e.op === "add").map((e) => (e as { block: { name: string } }).block.name), ["Update moisture", "Update cover"]);
  assert.deepEqual(edits.filter((e) => e.op === "connect"), [
    { op: "connect", from: "concept:8", to: "concept:9", kind: "leadsTo" },
    { op: "connect", from: "concept:1", to: "concept:8", kind: "leadsTo" },
    { op: "connect", from: "concept:9", to: "concept:3", kind: "leadsTo" },
  ]);
});

test("a step dropped or made a note leaves the flow joined around it", () => {
  // Without Harvest, July's "yes" leads to the debt's decision.
  assert.deepEqual(dropEdits(chart, ["concept:4"]), [
    { op: "connect", from: "concept:3", to: "concept:5", kind: "yes" },
    { op: "remove", ids: ["concept:4"] },
    { op: "layout" },
  ]);
  const note = noteEdits(chart, ["concept:2"], "concept:8");
  assert.deepEqual(note[0], { op: "connect", from: "concept:1", to: "concept:3", kind: "leadsTo" });
  assert.equal((note[1] as { block: { name: string; kind: string } }).block.name, "Also each time step: update moisture and cover.");
  assert.equal((note[1] as { block: { kind: string } }).block.kind, "note");
  assert.deepEqual(flowOrder(chart, ["concept:7", "concept:1", "concept:4"]), ["concept:1", "concept:4", "concept:7"]);
});
