// The experiment editor's value parsing.
import { test } from "node:test";
import assert from "node:assert/strict";
import { literalChoices, sameLiteral, splitLiterals, steppedCount, toggleLiteral } from "../src/experiments/bspace";

test("values split as NetLogo literals", () => {
  assert.deepEqual(splitLiterals("1 2.5  -3"), ["1", "2.5", "-3"]);
  assert.deepEqual(splitLiterals('"zones" "water sources" true'), ['"zones"', '"water sources"', "true"]);
  assert.deepEqual(splitLiterals('"say \\"hi\\"" [1 [2 "]"] 3] x'), ['"say \\"hi\\""', '[1 [2 "]"] 3]', "x"]);
  assert.deepEqual(splitLiterals("   "), []);
});

test("unclosed strings and lists are reported", () => {
  assert.equal(typeof splitLiterals('"open'), "string");
  assert.equal(typeof splitLiterals("[1 2"), "string");
  assert.equal(typeof splitLiterals("1 ]"), "string");
});

test("stepped value counts", () => {
  assert.equal(steppedCount("0", "0.1", "0.3"), 4);
  assert.equal(steppedCount("1", "1", "8"), 8);
  assert.equal(steppedCount("5", "1", "1"), 0);
  assert.equal(steppedCount("0", "0", "1"), null);
});

const paradigms = [
  { code: '"random-utility"', label: "random-utility" },
  { code: '"satisficing"', label: "satisficing" },
  { code: '"q-learning"', label: "q-learning" },
];

test("a chooser's and a switch's values are offered", () => {
  assert.deepEqual(literalChoices({ kind: "chooser", choices: paradigms }), paradigms);
  assert.deepEqual(literalChoices({ kind: "switch" })?.map((c) => c.code), ["true", "false"]);
  assert.equal(literalChoices({ kind: "slider" }), null);
});

test("literals compare as values", () => {
  assert.ok(sameLiteral("0.5", ".5"));
  assert.ok(sameLiteral("TRUE", "true"));
  assert.ok(sameLiteral(' "a" ', '"a"'));
  assert.ok(!sameLiteral('"1"', "1"));
  assert.ok(!sameLiteral('"a"', '"b"'));
});

test("checking a value keeps the chooser's order, and values it lacks stay", () => {
  const some = ['"q-learning"', '"old-paradigm"'];
  assert.deepEqual(toggleLiteral(some, paradigms, '"random-utility"', true), ['"random-utility"', '"q-learning"', '"old-paradigm"']);
  assert.deepEqual(toggleLiteral(some, paradigms, '"q-learning"', false), ['"old-paradigm"']);
  // The experiment's own spelling of a value is kept.
  assert.deepEqual(toggleLiteral(["TRUE"], literalChoices({ kind: "switch" })!, "false", true), ["TRUE", "false"]);
});
