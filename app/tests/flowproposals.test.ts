// Proposed chart edits: how each is drawn on the canvas, and which proposals an
// approval or a dismissal takes along.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { Block, Diagram, Edge } from "../src/flow/types";
import { type Proposal, edgeKey, mergeProposed, turnProposals, withDependents, withNeeds } from "../src/flow/proposals";

const block = (id: string, kind: string, name: string, more: Partial<Block> = {}): Block => ({
  id, kind: kind as Block["kind"], name, state: "planned", x: 0, y: 0, width: 180, height: 56, ...more,
});
const edge = (from: string, to: string, kind: Edge["kind"], more: Partial<Edge> = {}): Edge => ({ from, to, kind, count: 1, planned: true, ...more });
const diagram = (blocks: Block[], edges: Edge[]): Diagram => ({ blocks, edges, schedules: [], missing: [] });
const proposal = (id: number, kind: Proposal["kind"], blocks: string[], edges: [string, string][], needs: number[] = [], op = "x"): Proposal => ({
  id, edit: { op }, kind, summary: `p${id}`, blocks, edges, needs,
});

const fish = block("concept:7", "process", "Fish", { role: "social", owner: "concept:1" });
const stock = block("concept:5", "state", "Fish stock", { owner: "agent:OBSERVER", description: "Tonnes of fish." });
const note = block("concept:12", "note", "Quotas start in year 10");
const current = diagram([fish, stock, note], [edge("concept:7", "concept:5", "influences", { sign: "-" }), edge("concept:12", "concept:7", "leadsTo")]);

test("a proposal is drawn where it would go, with the change, or going away", () => {
  const quota = block("concept:13", "state", "Quota", { x: -240, y: 376, slider: true });
  const proposed = diagram(
    [{ ...fish }, { ...stock, name: "Fish in the bay", slider: true }, quota],
    [edge("concept:7", "concept:5", "influences", { sign: "+" }), edge("concept:13", "concept:7", "influences", { sign: "-" })],
  );
  const items = [
    proposal(1, "add", ["concept:13"], []),
    proposal(2, "add", [], [["concept:13", "concept:7"]], [1]),
    proposal(3, "change", ["concept:13"], [], [1]),
    proposal(4, "change", ["concept:5"], []),
    proposal(5, "change", [], [["concept:7", "concept:5"]]),
    proposal(6, "remove", ["concept:12"], []),
    proposal(7, "chart", [], []),
  ];
  const m = mergeProposed(current, proposed, items);
  // A new block, changed again by a later proposal, is still drawn as new.
  assert.deepEqual(m.blocks.get("concept:13"), { status: "added", ids: [1, 3], was: undefined });
  assert.equal(m.edges.get(edgeKey("concept:13", "concept:7"))?.status, "added");
  // A change shows the new values; the old ones are in its tooltip.
  assert.deepEqual(m.blocks.get("concept:5"), { status: "changed", ids: [4], was: "Was: name \"Fish stock\"; set in setup" });
  assert.deepEqual(m.edges.get(edgeKey("concept:7", "concept:5")), { status: "changed", ids: [5], was: "Was: sign −" });
  assert.equal(m.diagram.blocks.find((b) => b.id === "concept:5")?.name, "Fish in the bay");
  // A removed block stays in the drawing, with its edges, to show it goes away.
  assert.equal(m.blocks.get("concept:12")?.status, "removed");
  assert.ok(m.diagram.blocks.some((b) => b.id === "concept:12"));
  assert.equal(m.edges.get(edgeKey("concept:12", "concept:7"))?.status, "removed");
  assert.ok(m.diagram.edges.some((e) => e.from === "concept:12"));
  // Chart settings and Lay out again go to the bar, not the blocks.
  assert.deepEqual(m.chart.map((p) => p.id), [7]);
  // Blocks nothing proposes are drawn as they are.
  assert.equal(m.blocks.get("concept:7"), undefined);
});

test("approving takes along what a proposal needs, dismissing what needs it", () => {
  const items = [
    proposal(1, "add", ["concept:13"], []),
    proposal(2, "add", [], [["concept:13", "concept:7"]], [1]),
    proposal(3, "change", [], [["concept:13", "concept:7"]], [1, 2]),
    proposal(4, "add", ["concept:14"], []),
    proposal(5, "add", [], [["concept:14", "concept:13"]], [4, 1]),
  ];
  // Approving an edge to a proposed block approves the block too.
  assert.deepEqual(withNeeds(items, [2]), [1, 2]);
  assert.deepEqual(withNeeds(items, [3]), [1, 2, 3]);
  assert.deepEqual(withNeeds(items, [5]), [1, 4, 5]);
  assert.deepEqual(withNeeds(items, [4]), [4]);
  // Dismissing a block dismisses the proposed edges that need it.
  assert.deepEqual(withDependents(items, [1]), [1, 2, 3, 5]);
  assert.deepEqual(withDependents(items, [4]), [4, 5]);
  assert.deepEqual(withDependents(items, [3]), [3]);
});

test("a turn's proposals come from its flow.concept results", () => {
  const ok = { capability: "flow.concept", ok: true, resultText: JSON.stringify({ summary: "", applied: [], waiting: [{ id: 4 }, { id: 5 }], decided: [] }) };
  const failed = { capability: "flow.concept", ok: false, resultText: "refused" };
  const other = { capability: "flow.read", ok: true, resultText: JSON.stringify({ waiting: [{ id: 9 }] }) };
  assert.deepEqual(turnProposals([ok, failed, other, { ...ok, resultText: "{\"waiting\":[{\"id\":7}]}" }]), [4, 5, 7]);
});
