// The Legend and labels panel's logic: Right now, Try it, never-used rules, plain names, the likely river number, the save bar.
import { test } from "node:test";
import assert from "node:assert/strict";
import { covers, likelyRiver, moveAbove, noteChange, plainName, ruleLine, ruleNow, saveLine, shadowedBy, tryIt } from "../src/view3d/legendlogic";
import type { HintScenario } from "../src/view3d/hintdoc";

const R = (name: string, op: string, value: number, label: string): HintScenario => ({ name, op, value, label });
// The Dust Bowl's rules, in its order.
const rules = [
  R("soil-conservation?", "=", 1, "With soil conservation and windbreaks"),
  R("dust-days-this-month", ">=", 8, "A month of heavy dust storms"),
  R("dust-days-this-month", ">=", 1, "A few days of dust storm"),
  R("dust-days-this-month", "<=", 0, "No dust storms"),
];

test("right now: the first rule that matches, and the value that made it", () => {
  const v = new Map([["soil-conservation?", 0], ["dust-days-this-month", 16]]);
  assert.deepEqual(ruleNow(rules, v), { index: 1, value: 16 });
  assert.deepEqual(ruleNow(rules, new Map([["soil-conservation?", 1], ["dust-days-this-month", 16]])), { index: 0, value: 1 });
  assert.equal(ruleNow(rules, new Map()), null);
});

test("try it: another number for one setting, the rest as now", () => {
  const v = new Map([["soil-conservation?", 0], ["dust-days-this-month", 16]]);
  assert.deepEqual(tryIt(rules, v, "dust-days-this-month", 3), { index: 2 });
  assert.deepEqual(tryIt(rules, v, "dust-days-this-month", 0), { index: 3 });
});

test("a rule that an earlier one always beats is never used", () => {
  assert.equal(shadowedBy(rules, 2), -1);
  const bad = [R("d", ">=", 1, "a few"), R("d", ">=", 8, "heavy")];
  assert.equal(shadowedBy(bad, 1), 0);
  assert.ok(covers(R("d", "<=", 4, ""), R("d", "<", 4, "")));
  assert.ok(!covers(R("d", "<", 4, ""), R("d", "<=", 4, "")));
  assert.ok(covers(R("d", ">", 0, ""), R("d", "=", 3, "")));
  assert.ok(!covers(R("e", ">", 0, ""), R("d", "=", 3, "")));
  assert.deepEqual(moveAbove(["a", "b", "c"], 2, 0), ["c", "a", "b"]);
});

test("plain names and rule lines", () => {
  const shows = [{ name: "dust-days-this-month", label: "Days of dust storm this month" }];
  const plain = (n: string) => plainName(n, shows);
  assert.equal(plain("dust-days-this-month"), "Days of dust storm this month");
  assert.equal(plain("river-flow"), "river flow");
  assert.equal(ruleLine(rules[1], plain), "When Days of dust storm this month is at least 8: A month of heavy dust storms");
  assert.equal(ruleLine(rules[0], plain), "When soil conservation is on: With soil conservation and windbreaks");
});

test("the number for where water gathers, by its name", () => {
  assert.equal(likelyRiver(["elevation", "slope", "accum", "canal"]), "accum");
  assert.equal(likelyRiver(["elevation", "flow-accumulation"]), "flow-accumulation");
  assert.equal(likelyRiver(["elevation", "land-kind"]), null);
});

test("the save bar: one line per box changed, then saved", () => {
  let c = noteChange([], { key: "c1", text: 'a name for kind 1: "Wheat"' });
  c = noteChange(c, { key: "c1", text: 'a name for kind 1: "Wheat field"' });
  c = noteChange(c, { key: "p0", text: 'a new label, "Elkhart"' });
  assert.equal(c.length, 2);
  assert.equal(saveLine({ changes: c, saved: null, dirty: true }).text, 'Not saved yet (2 changes): a name for kind 1: "Wheat field"; a new label, "Elkhart"');
  assert.equal(saveLine({ changes: [], saved: { at: "just now", list: ['a new label, "Elkhart"'] }, dirty: false }).kind, "saved");
  assert.equal(saveLine({ changes: [], saved: null, dirty: false }).text, "No changes since the model was opened.");
});
