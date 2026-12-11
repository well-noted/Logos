// A concept chart as a list of lines of text (flowoutline.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { type ChartBlock, looksLikeOutline, outlineOf, parseOutline } from "../src/flow/outline";

const adds = (r: ReturnType<typeof parseOutline>) => r.edits.flatMap((e) => (e.op === "add" ? [e.block] : []));
const joins = (r: ReturnType<typeof parseOutline>) => r.edits.flatMap((e) => (e.op === "connect" ? [e] : []));

const TEXT = `# a small policy chart
agent: Household agents
social: Evidence base
natural: Rain falls
decision: Eligible?
state: Debt @ Household agents | what the household owes
state: Rainfall
Evidence base -> Eligible? -yes-> Pay rebate
Eligible? -no-> Stop
Rain falls -+-> Rainfall
Rainfall -minus-> Debt
`;

test("blocks and lines are read, the chart is laid out when it was empty", () => {
  const r = parseOutline(TEXT, [], []);
  assert.deepEqual(r.problems, []);
  const b = adds(r);
  assert.deepEqual(b.map((x) => x.name), ["Household agents", "Evidence base", "Rain falls", "Eligible?", "Debt", "Rainfall", "Pay rebate", "Stop"]);
  assert.equal(r.blocks, 8);
  assert.equal(r.implied, 2, "Pay rebate and Stop were only named by an arrow");
  assert.deepEqual(b.map((x) => x.kind), ["agent", "process", "process", "decision", "state", "state", "process", "process"]);
  assert.equal(b[2].role, "natural");
  const debt = b[4];
  assert.equal(debt.owner, b[0].id);
  assert.equal(debt.description, "what the household owes");
  assert.equal(b[5].owner, undefined, "a state with no owner belongs to globals, as the file says");
  const j = joins(r);
  assert.equal(r.lines, 5);
  assert.deepEqual(j.map((e) => e.kind), [undefined, "yes", "no", "influences", "influences"]);
  assert.deepEqual(j.map((e) => e.sign), [undefined, undefined, undefined, "+", "-"]);
  assert.equal(r.edits[r.edits.length - 1].op, "layout");
  assert.equal(new Set(b.map((x) => x.id)).size, b.length);
});

test("an answer of a decision keeps its label; labels elsewhere are refused", () => {
  const r = parseOutline("decision: Which policy?\nWhich policy? -expand-> Grow\nWhich policy? -hold-> Wait\nGrow -late-> Wait", [], []);
  assert.deepEqual(joins(r).map((e) => `${e.kind}:${e.label}`), ["outcome:expand", "outcome:hold"]);
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0].message, /only a decision's answers are labeled/);
  assert.equal(r.problems[0].line, 4);
});

test("a chart that has blocks is added to below them, and names find its blocks", () => {
  const have: ChartBlock[] = [
    { id: "concept:3", kind: "process", role: "social", name: "Fish", x: 100, y: 40, height: 56 },
    { id: "concept:7", kind: "agent", name: "Boats", x: 0, y: 0, height: 60 },
  ];
  const r = parseOutline("social: Sell\nFish -> Sell\nstate: Fuel @ Boats\nstate: Odd @ Nobody", have, []);
  const b = adds(r);
  assert.deepEqual(b.map((x) => x.id), ["concept:8", "concept:9"], "ids continue the chart's own");
  assert.equal(b[1].owner, "concept:7");
  assert.ok(b.every((x) => x.y >= 96 + 80 - 1), "new blocks go below the chart's");
  assert.ok(!r.edits.some((e) => e.op === "layout"), "the chart's own blocks stay where they are");
  assert.equal(joins(r)[0].from, "concept:3");
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0].message, /not an agent type/);
});

test("problems are reported by line and a hyphen in a name is not an arrow", () => {
  const r = parseOutline("tree-bonus -> Water price\nbogus: x\nsocial:\nfoo bar\nsocial: Water price", [], []);
  assert.equal(r.blocks, 2, "Water price is declared once; tree-bonus is implied");
  assert.equal(r.implied, 1);
  assert.deepEqual(r.problems.map((p) => p.line), [2, 3, 4]);
  assert.equal(adds(r)[1].name, "tree-bonus");
});

test("a decision's yes line from something that isn't a decision is a problem", () => {
  const r = parseOutline("social: Go\nGo -yes-> Stop", [], []);
  assert.equal(r.problems.length, 1);
  assert.equal(r.lines, 0);
});

test("text to paste as a note is told from a list", () => {
  assert.equal(looksLikeOutline("Remember to check the rainfall data"), false);
  assert.equal(looksLikeOutline("A -> B"), true);
  assert.equal(looksLikeOutline("state: Debt"), true);
  assert.equal(looksLikeOutline("Remember: check the data"), false);
  assert.equal(looksLikeOutline("# only a comment"), false);
});

test("a chart written as text reads back as the same chart", () => {
  const first = parseOutline(TEXT, [], []);
  let n = 0;
  const blocks: ChartBlock[] = adds(first).map((b) => ({ id: b.id, kind: b.kind, role: b.role, name: b.name, owner: b.owner ?? null, x: n++, y: 0 }));
  const lines = joins(first).map((e) => ({ from: e.from, to: e.to, kind: e.kind ?? "leadsTo", sign: e.sign ?? null, label: e.label ?? null }));
  const text = outlineOf(blocks, lines);
  const again = parseOutline(text, [], []);
  assert.deepEqual(again.problems, []);
  assert.deepEqual(adds(again).map((b) => [b.name, b.kind, b.role ?? null]), adds(first).map((b) => [b.name, b.kind, b.role ?? null]));
  assert.equal(again.lines, first.lines);
  assert.match(text, /Eligible\? -yes-> Pay rebate/);
  assert.match(text, /state: Debt @ Household agents/);
});
