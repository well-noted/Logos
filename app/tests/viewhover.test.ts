import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { AgentGone, breedName, breedsOf, cardExpr, cardSentence, cardTitle, cutValue, hasCards, isHoverLine, mayVary, parseHover, readCard, rowsFor, type HoverRow, type AgentRef, type Observed } from "../src/view2d/hover";

interface Fixture {
  code: string;
  cases: { line: string; expect?: Record<string, unknown> | null; hoverLine?: boolean }[];
  cardExprs: { row: HoverRow; agent: AgentRef; expr: string }[];
}
const fixture = JSON.parse(readFileSync("tests/fixtures/view-hover.json", "utf8")) as Fixture;

test("every line of the shared fixture reads as the fixture says (the Rust reader is tested with the same file)", () => {
  assert.ok(fixture.cases.length > 10);
  for (const c of fixture.cases) {
    if (c.hoverLine === false) { assert.equal(isHoverLine(c.line), false, c.line); continue; }
    assert.equal(isHoverLine(c.line), true, c.line);
    const d = parseHover(`${fixture.code}\n${c.line}\n`);
    if (c.expect === null) {
      assert.equal(d.rows.length, 0, c.line);
      assert.equal(d.leftover.length, 1, c.line);
      assert.equal(d.leftover[0].text, c.line);
    } else {
      assert.deepEqual(d.leftover, [], c.line);
      assert.deepEqual(d.rows, [c.expect], c.line);
    }
  }
});

test("the questions asked of the model match the fixture exactly", () => {
  for (const c of fixture.cardExprs) assert.equal(cardExpr(c.row, c.agent), c.expr);
});

test("breeds are read from the declarations, comments left out", () => {
  const b = breedsOf("; breed [ghosts ghost]\nbreed [farmers farmer]\nbreed [wells]\ndirected-link-breed [roads road]\nundirected-link-breed [exchanges exchange]\n");
  assert.deepEqual(b.turtle, [["farmers", "farmer"], ["wells", "wells"]]);
  assert.deepEqual(b.link, [["roads", "road"], ["exchanges", "exchange"]]);
});

test("a leftover line says what is wrong and which line it is", () => {
  const d = parseHover(`${fixture.code}\n; @view-hover settlers age "Age"\n`);
  assert.match(d.leftover[0].why, /not a breed in this model/);
  assert.equal(d.leftover[0].line, 8);
});

test("a card's rows: its own breed first, then every turtle; a model with no lines gets no cards", () => {
  const code = `${fixture.code}\n; @view-hover turtles who "Number"\n; @view-hover farmers wealth "Wealth"\n; @view-hover exchanges goods "Goods"\n; @view-hover links "link-length" "Length"\n`;
  const d = parseHover(code), b = breedsOf(code);
  assert.deepEqual(rowsFor(d, "farmers", "turtle").map((r) => r.label), ["Wealth", "Number"]);
  assert.deepEqual(rowsFor(d, "turtles", "turtle").map((r) => r.label), ["Number"]);
  assert.deepEqual(rowsFor(d, "exchanges", "link").map((r) => r.label), ["Goods", "Length"]);
  assert.equal(hasCards(d, b, "turtle"), true);
  assert.equal(hasCards(parseHover(fixture.code), b, "turtle"), false);
  assert.equal(hasCards(parseHover(`${fixture.code}\n; @view-hover exchanges goods "G"\n`), b, "turtle"), false);
});

test("titles are the agent as NetLogo prints it, without the parentheses", () => {
  const b = breedsOf(fixture.code);
  assert.equal(cardTitle({ kind: "turtle", who: 12 }, "farmers", b), "farmer 12");
  assert.equal(cardTitle({ kind: "turtle", who: 3 }, "turtles", b), "turtle 3");
  assert.equal(cardTitle({ kind: "link", end1: 3, end2: 17 }, "exchanges", b), "exchange 3 17");
});

test("a reporter that draws random numbers is said to vary", () => {
  assert.equal(mayVary({ agents: "turtles", reporter: "random 6", label: "x", note: null, decimals: null }), true);
  assert.equal(mayVary({ agents: "turtles", reporter: "wealth", label: "x", note: null, decimals: null }), false);
});

test("a breed is read out of the agentset the engine prints, or as a plain name", () => {
  assert.equal(breedName("(agentset, 20 farmers)"), "farmers");
  assert.equal(breedName("(agentset, 0 turtles)"), "turtles");
  assert.equal(breedName("exchanges"), "exchanges");
});

test("long lists are cut at 120 characters", () => {
  assert.equal(cutValue("x".repeat(120)).length, 120);
  assert.equal(cutValue("x".repeat(121)), `${"x".repeat(120)}…`);
});

function engine(answers: Record<string, string | null>): (r: string[]) => Promise<Observed> {
  return async (r) => ({ ticks: 412, values: r.map((e) => (e in answers && answers[e] !== null ? { text: answers[e]!, ok: true } : { text: "Nothing named OOPS", ok: false })) });
}

test("a card is read in two asks, the breed first; a failing row shows a dash and the engine's words", async () => {
  const code = `${fixture.code}\n; @view-hover farmers wealth "Wealth" "bushels" decimals=0\n; @view-hover farmers oops "Bad"\n; @view-hover turtles who "Number"\n`;
  const d = parseHover(code), b = breedsOf(code);
  const calls: string[][] = [];
  const ask = engine({ "[ breed ] of turtle 12": "farmers", "[ precision (wealth) 0 ] of turtle 12": "340", "[ who ] of turtle 12": "12" });
  const c = await readCard(async (r) => { calls.push(r); return ask(r); }, d, b, { kind: "turtle", who: 12 });
  assert.equal(calls.length, 2);
  assert.deepEqual(calls[0], ["[ breed ] of turtle 12"]);
  assert.equal(c!.title, "farmer 12");
  assert.equal(c!.ticks, 412);
  assert.deepEqual(c!.lines.map((l) => [l.label, l.text, l.error]), [["Wealth", "340", null], ["Bad", "—", "Nothing named OOPS"], ["Number", "12", null]]);
  assert.equal(cardSentence({ ...c!, lines: [c!.lines[0], c!.lines[2]] }), "farmer 12. Wealth: 340 bushels. Number: 12.");
});

test("an agent that died between pointing and reading is reported, not shown with stale values", async () => {
  const d = parseHover(`${fixture.code}\n; @view-hover farmers wealth "Wealth"\n`), b = breedsOf(fixture.code);
  await assert.rejects(readCard(engine({}), d, b, { kind: "turtle", who: 5 }), AgentGone);
});

test("an agent with no row gets no card", async () => {
  const d = parseHover(`${fixture.code}\n; @view-hover exchanges goods "Goods"\n`), b = breedsOf(fixture.code);
  assert.equal(await readCard(engine({ "[ breed ] of turtle 1": "turtles" }), d, b, { kind: "turtle", who: 1 }), null);
});
