import { test } from "node:test";
import assert from "node:assert/strict";
import { applyNote, applySummary, breedVariables, suggestPayoff, wiringPlan } from "../src/toolpanels/behaviordefaults";

const CODE = `breed [ sheep a-sheep ]
breed [ wolves wolf ]
turtles-own [ energy ]
sheep-own [ age ; years
  grass-eaten ]
wolves-own [ hunger ]
patches-own [ countdown ]`;

test("a breed has its own variables and every turtle's", () => {
  assert.deepEqual(breedVariables(CODE, "sheep"), ["energy", "age", "grass-eaten"]);
  assert.deepEqual(breedVariables(CODE, "wolves"), ["energy", "hunger"]);
  assert.deepEqual(breedVariables(CODE, "patches"), ["countdown"]);
  assert.deepEqual(breedVariables("to go end", "sheep"), []);
});

test("the payoff suggestion is the variable that looks like a gain, else none", () => {
  assert.equal(suggestPayoff(["age", "energy", "wealth"]), "wealth");
  assert.equal(suggestPayoff(["age", "total-income"]), "total-income");
  assert.equal(suggestPayoff(["age", "hunger"]), null);
});

const w = (o: Partial<Parameters<typeof wiringPlan>[0]> = {}) => ({ initIn: [], decideIn: [], observeIn: [], hasSetup: true, hasGo: true, ...o });

test("Apply adds every call that is missing", () => {
  assert.deepEqual(wiringPlan(w(), "energy"), { places: ["init", "decide", "observe"], skipped: [] });
});

test("calls already in the model are not added twice", () => {
  assert.deepEqual(wiringPlan(w({ initIn: ["setup"], decideIn: ["go"] }), "energy").places, ["observe"]);
});

test("the payoff call waits for a payoff, and a missing procedure is named", () => {
  const r = wiringPlan(w({ hasGo: false }), "0");
  assert.deepEqual(r.places, ["init"]);
  assert.equal(r.skipped.length, 2);
  assert.match(r.skipped[1], /A payoff is the number an agent gets for its action each tick; type one in the Payoff box/);
  assert.doesNotMatch(r.skipped[1], /payoff call/);
});

test("an Apply that worked notes what it could not add and the other code edits it applied, else nothing", () => {
  assert.equal(applyNote([], false), null);
  assert.match(applyNote([], false, applySummary("Tournament", "turtles", ["init", "decide"])) ?? "", /^Applied. Tournament now runs for turtles: wrote behavior.nls and behavior.toml.*calls in setup and go./);
  assert.equal(applyNote(["Not added: go has no ask."], false), "Applied. Not added: go has no ask.");
  assert.equal(applyNote([], true), "Applied. Your other edits on the Code tab were applied with it.");
});
