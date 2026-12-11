// Compare engines' text in the experiment editor.
import { test } from "node:test";
import assert from "node:assert/strict";
import { compareCombinations, compareEstimate, compareLeft, compareProgress, outcomeLabel, reportNumber, seedsProblem, setAsideNote, settingsLabel } from "../src/experiments/bspace";

test("a comparison's time comes from the last sweep's pace", () => {
  assert.equal(compareEstimate(70 * 5, 0.5, "native"), "about 3 min on the native engine at the last sweep's pace; NetLogo usually takes several times longer");
  assert.equal(compareEstimate(10, 2, "netlogo"), "about 20 s on NetLogo at the last sweep's pace; the native engine is usually quicker");
  assert.equal(compareEstimate(10, null, "native"), null);
  assert.equal(compareLeft(5, 20, 10), 30);
  assert.ok(Number.isNaN(compareLeft(0, 20, 10)));
});

test("outcomes and settings read as words", () => {
  assert.equal(outcomeLabel("same"), "Same");
  assert.equal(outcomeLabel("different"), "Different");
  assert.equal(outcomeLabel("constant"), "Same in every run");
  assert.equal(outcomeLabel("notCompared"), "Not tested");
  assert.equal(settingsLabel([["density", "57"], ["wrap?", "true"]]), "density = 57, wrap? = true");
  assert.equal(settingsLabel([]), "");
});

test("progress names the engine running, native first", () => {
  assert.equal(compareProgress(null, 0, 0), "Starting…");
  assert.equal(compareProgress("native", 3, 20), "1 of 2: the native engine, 3 of 20 runs");
  assert.equal(compareProgress("netlogo", 20, 20), "2 of 2: NetLogo, 20 of 20 runs");
});

test("seeds are checked and numbers shortened", () => {
  assert.equal(seedsProblem(20), null);
  assert.match(seedsProblem(4)!, /from 5 to 500/);
  assert.match(seedsProblem(501)!, /from 5 to 500/);
  assert.match(seedsProblem(7.5)!, /whole number/);
  assert.equal(reportNumber(1234.5678), "1235");
  assert.equal(reportNumber(null), "–");
  assert.equal(reportNumber(Number.NaN), "–");
});

test("a comparison sets the experiment's own random-seed values aside", () => {
  // A sweep: 3 values of a slider crossed with random-seed 1 to 5, one repetition.
  const v: [string, string[]][] = [["number", ["100", "150", "200"]], ["random-seed", ["1", "2", "3", "4", "5"]]];
  assert.deepEqual(compareCombinations(15, 1, v), { combinations: 3, seedValues: ["1", "2", "3", "4", "5"] });
  assert.deepEqual(compareCombinations(30, 2, [["number", ["1", "2", "3"]]]), { combinations: 15, seedValues: [] });
  assert.match(setAsideNote(["1", "2", "3", "4", "5"])!, /sets random-seed itself \(1, 2, 3, 4, 5\)/);
  assert.match(setAsideNote(["1", "2", "3", "4", "5", "6", "7"])!, /\(1, 2, 3, 4, 5, …\)/);
  assert.equal(setAsideNote([]), null);
});
