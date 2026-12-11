// Classroom experiments: the sweep a form or a preset makes, the values typed for it, the
// metrics offered from the monitors, and what a preset locks.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  type Preset, answersFor, fmtStat, defaultSweepMetrics, resultsReadyText, freshName, defaultSweepName, modelStopsItself, globalsOf, lockReason, monitorsOf, parseValues, rangeNote,
  outsideRange, runCount, startingValues, stopText, sweepFromPreset, unlockPrompt, choiceText, choosing, orderAttempts, withChoice, observationFolder, parseSnapshots, snapshotsText,
  parsePicture, parsePictures, pictureText, picturesText, runMissing, nextNeeds, joinWords, keysFor,
} from "../src/classroom/logic";

const widgets = [
  { data: { kind: "slider", variable: "patch-yield", min: "1", max: "20", step: "1", value: 10 } },
  { data: { kind: "switch", variable: "regrow?", on: true } },
  { data: { kind: "chooser", variable: "strategy", choices: [{ code: "\"greedy\"" }, { code: "\"random\"" }], current: 1 } },
  { data: { kind: "input", variable: "label", inputType: "string", value: "say \"hi\"" } },
  { data: { kind: "slider", variable: "foragers", min: "1", max: "20", step: "1", value: 5 } },
  { display: "Mean energy", data: { kind: "monitor", source: "mean [energy] of turtles" } },
  { display: "", data: { kind: "monitor", source: "count turtles" } },
  { display: "again", data: { kind: "monitor", source: "count turtles" } },
  { data: { kind: "button", source: "go" } },
];

test("the interface's globals and monitors", () => {
  const gs = globalsOf(widgets);
  assert.deepEqual(gs.map((g) => [g.name, g.value]), [
    ["patch-yield", "10"], ["regrow?", "true"], ["strategy", "\"random\""], ["label", "\"say \\\"hi\\\"\""], ["foragers", "5"],
  ]);
  assert.deepEqual(monitorsOf(widgets), [
    { label: "Mean energy", reporter: "mean [energy] of turtles" },
    { label: "count turtles", reporter: "count turtles" },
  ]);
  assert.deepEqual(startingValues(gs[0]), ["1", "10", "20"]);
  assert.deepEqual(startingValues(gs[1]), ["true"]);
});

test("values may be separated by commas or spaces", () => {
  assert.deepEqual(parseValues("1, 5, 20"), ["1", "5", "20"]);
  assert.deepEqual(parseValues("1 5,20"), ["1", "5", "20"]);
  assert.deepEqual(parseValues("\"a, b\", \"c\""), ["\"a, b\"", "\"c\""]);
  assert.equal(typeof parseValues(""), "string");
  assert.equal(typeof parseValues("\"open"), "string");
  assert.equal(runCount(["1", "5", "20"], 4), 12);
  assert.equal(stopText(1000), "at tick 1000");
  assert.equal(stopText(0), "when the model stops itself");
});

const preset: Preset = {
  name: "Part B", instructions: "", repetitions: 4, stopTick: 0, metrics: ["count turtles"], questions: ["Why?", "What next?"],
  parameters: [{ name: "foragers", values: ["1", "5", "20"], min: 1, max: 20 }],
  locked: [{ name: "patch-yield", value: "10" }],
};

test("a preset makes its sweep and says what it locks", () => {
  assert.deepEqual(sweepFromPreset(preset, "Part B"), {
    name: "Part B", parameter: "foragers", values: ["1", "5", "20"], repetitions: 4, stopTick: 0,
    metrics: ["count turtles"], setup: "setup", go: "go", constants: [{ name: "patch-yield", value: "10" }],
  });
  const ranged = { ...preset, parameters: [{ name: "foragers", values: [], min: 2, max: 8 }] };
  assert.deepEqual((sweepFromPreset(ranged, "x") as { values: string[] }).values, ["2", "8"]);
  assert.equal(typeof sweepFromPreset({ ...preset, parameters: [] }, "x"), "string");
  assert.match(lockReason(preset, "PATCH-YIELD") ?? "", /Locked at 10 by the preset Part B/);
  assert.equal(lockReason(preset, "foragers"), null);
  assert.equal(lockReason(null, "foragers"), null);
  assert.equal(rangeNote(preset, "foragers"), "The preset allows values from 1 to 20.");
  assert.equal(rangeNote(preset, "patch-yield"), null);
  assert.equal(freshName("Part B", ["part b", "Part B 2"]), "Part B 3");
  assert.equal(freshName("Part C", ["Part B"]), "Part C");
});

test("a change outside the allowed range, and the prompt before unlocking", () => {
  assert.deepEqual(outsideRange(preset, "foragers", ["1", "5", "25", "x"]), ["25", "x"]);
  assert.deepEqual(outsideRange(preset, "patch-yield", ["99"]), []);
  assert.deepEqual(outsideRange(null, "foragers", ["99"]), []);
  const text = unlockPrompt("patch-yield", lockReason(preset, "patch-yield")!);
  assert.match(text, /^Locked at 10 by the preset Part B/);
  assert.match(text, /Changing patch-yield deviates from the assignment/);
  assert.match(text, /every report, notebook and run record made afterwards lists it/);
});

test("answers follow the preset's questions, then the free-form ones", () => {
  const a = answersFor(preset.questions, [{ question: "What next?", answer: "More runs" }, { question: "", answer: "Also this" }]);
  assert.deepEqual(a, [
    { question: "Why?", answer: "" },
    { question: "What next?", answer: "More runs" },
    { question: "", answer: "Also this" },
  ]);
  assert.equal(fmtStat(1.41421356), "1.41");
  assert.equal(fmtStat(2828.4271), "2828");
  assert.equal(fmtStat(254.5584), "254.6");
  assert.equal(fmtStat(0.0123456), "0.012");
  assert.equal(fmtStat(4), "4");
  assert.equal(fmtStat(null), "–");
});

test("a part where the student chooses locks the others only once one is chosen", () => {
  const part: Preset = {
    name: "Part A", instructions: "", parameters: [], locked: [{ name: "init-foragers", value: "10" }],
    metrics: ["time-in-patch"], repetitions: 4, stopTick: 1000, questions: [],
    choices: [
      { name: "move-dist", values: ["1", "10"], min: 1, max: 10, value: "1" },
      { name: "search-cost", values: ["1", "3", "20"], min: 1, max: 20, value: "3" },
    ],
  };
  assert.ok(choosing(part));
  // Before the choice: nothing more is locked, and no sweep starts.
  assert.equal(lockReason(withChoice(part, null), "search-cost"), null);
  assert.equal(typeof sweepFromPreset(part, "x"), "string");
  // After it: the chosen one varies within its range, the other is held at its value.
  const chose = withChoice(part, "search-cost");
  assert.ok(!choosing(chose));
  assert.deepEqual(chose.parameters, [{ name: "search-cost", values: ["1", "3", "20"], min: 1, max: 20 }]);
  assert.match(lockReason(chose, "move-dist")!, /^Locked at 1/);
  assert.equal(lockReason(chose, "search-cost"), null);
  assert.deepEqual(outsideRange(chose, "search-cost", ["5", "30"]), ["30"]);
  const spec = sweepFromPreset(chose, "Part A (search-cost)");
  assert.ok(typeof spec !== "string" && spec.parameter === "search-cost" && spec.constants.some((c) => c.name === "move-dist"));
  // A name the part doesn't offer chooses nothing.
  assert.equal(withChoice(part, "food-value"), part);
  assert.equal(choiceText(part.choices![1]), "search-cost (1, 3, 20, from 1 to 20; otherwise held at 3)");
});

test("a part's current attempt is the one set up and not run yet, else the newest run", () => {
  const e = (name: string, runs: number, at: string, i: number) => ({ name, runs, at, i });
  const names = (l: { name: string }[]) => l.map((x) => x.name);
  // Started over: the new one, not run yet, comes before the one with runs.
  assert.deepEqual(names(orderAttempts([e("A (move-dist)", 12, "2026-11-02T10:00", 0), e("A (search-cost)", 0, "", 1)])), ["A (search-cost)", "A (move-dist)"]);
  // All run: the newest first.
  assert.deepEqual(names(orderAttempts([e("old", 12, "2026-11-01T10:00", 0), e("new", 12, "2026-11-02T10:00", 1)])), ["new", "old"]);
  // None run: the latest set up first.
  assert.deepEqual(names(orderAttempts([e("first", 0, "", 0), e("second", 0, "", 1)])), ["second", "first"]);
});

test("an observation part's moments are written one per line, and its folder can be named", () => {
  const list = parseSnapshots("At tick 200: How many wolves?; Why?\n\nWhen the sheep crash\n");
  assert.deepEqual(list, [{ name: "At tick 200", questions: ["How many wolves?", "Why?"] }, { name: "When the sheep crash", questions: [] }]);
  assert.equal(snapshotsText(list), "At tick 200: How many wolves?; Why?\nWhen the sheep crash");
  assert.equal(observationFolder("Part C: watch"), "observations/Part C- watch");
  assert.equal(observationFolder("Part D?."), "observations/Part D-");
});

test("numbers rounded by their size, as the host rounds them", async () => {
  const { decimalsFor, fmtFixed, roundTexts } = await import("../src/classroom/logic");
  assert.equal(decimalsFor([10.4904, 88.9417, 3.7047]), 2);
  assert.equal(decimalsFor([149.25]), 1);
  assert.equal(decimalsFor([500, 20]), 0);
  assert.equal(fmtFixed(3.7399999999999998, 2), "3.74");
  assert.deepEqual(roundTexts(["3.7399999999999998", "3.74"]), ["3.74", "3.74"]);
  assert.deepEqual(roundTexts(["500", "500"]), ["500", "500"]);
  assert.deepEqual(roundTexts(["green", "1.5"]), ["green", "1.50"]);
});

test("a slider at an end of its range starts with its middle too", () => {
  assert.deepEqual(startingValues({ name: "move-dist", kind: "slider", value: "1", min: 1, max: 10, step: 1 }), ["1", "5", "10"]);
  assert.deepEqual(startingValues({ name: "rate", kind: "slider", value: "0", min: 0, max: 1, step: 0.1 }), ["0", "0.5", "1"]);
});

test("pictures of the view in words, and back", () => {
  assert.deepEqual(parsePicture("At tick 500 of the first run of each value"), { tick: 500, runs: "first of each value" });
  assert.deepEqual(parsePicture("at the end of run 3"), { tick: null, runs: "3" });
  assert.deepEqual(parsePicture("tick 100, every run"), { tick: 100, runs: "every" });
  assert.deepEqual(parsePicture("At tick 0 of the first run"), { tick: 0, runs: "first" });
  assert.deepEqual(parsePicture("tick 250 of runs 1, 4 and 7"), { tick: 250, runs: "1, 4, 7" });
  assert.deepEqual(parsePicture("Take a screenshot at tick 500"), { tick: 500, runs: "first of each value" });
  assert.deepEqual(parsePicture("a screenshot when the model stops, for each value"), { tick: null, runs: "first of each value" });
  assert.equal(parsePicture("the first run"), null);
  for (const t of ["At tick 500 of the first run of each value", "At the end of run 3", "At tick 100 of every run", "At tick 0 of the first run", "At tick 250 of runs 1, 4, 7"]) {
    assert.equal(pictureText(parsePicture(t)!), t);
  }
  const list = parsePictures("At tick 500 of the first run of each value\n\nnot a picture\nAt the end of run 2");
  assert.equal(list.length, 2);
  assert.equal(picturesText(list), "At tick 500 of the first run of each value\nAt the end of run 2");
});

test("what Run waits for in a part, and what makes it complete", () => {
  const p = {
    name: "Part A", instructions: "", parameters: [], locked: [], metrics: [], repetitions: 4, stopTick: 1000,
    questions: ["Variable Chosen (in Step 3)", "What happened?"],
    picks: [{ question: "Variable Chosen (in Step 3)", options: ["mean energy"], reporters: ["mean-energy"] }],
  };
  const notes = { hypothesis: "", reasoning: "", answers: [] as { question: string; answer: string }[] };
  assert.deepEqual(runMissing(p, notes), ["your hypothesis", "your reasoning", "your choice of Variable Chosen (in Step 3)"]);
  notes.hypothesis = "More food, more energy.";
  notes.answers.push({ question: "Variable Chosen (in Step 3)", answer: "mean energy" });
  assert.deepEqual(runMissing(p, notes), ["your reasoning"]);
  assert.deepEqual(runMissing({ ...p, beforeRun: ["hypothesis"] }, notes), []);
  assert.deepEqual(nextNeeds(p), ["runs", "pictures", "answers"]);
  assert.deepEqual(nextNeeds({ ...p, beforeNext: ["runs"] }), ["runs"]);
  assert.equal(joinWords(["a", "b", "c"]), "a, b and c");
  assert.equal(joinWords(["a"]), "a");
});

test("an answer key keeps the keys with an expected answer, for the questions still there, in their order", () => {
  const k = (question: string, expected: string) => ({ question, expected, tolerance: 1, percent: false });
  const keys = [k("Second?", "2"), k("Gone?", "9"), k("First?", "1"), k("Empty?", "  ")];
  assert.deepEqual(keysFor(["First?", " Second? ", "Empty?", "New?"], keys).map((x) => x.question), ["First?", "Second?"]);
  assert.deepEqual(keysFor(["First?"], undefined), []);
});

test("a new sweep records an agent output beside the first monitor, when the model makes agents", () => {
  const mon = [{ display: "Rain (mm per year)", data: { kind: "monitor", source: "mean [ rain ] of patches" } }];
  assert.deepEqual(defaultSweepMetrics(mon, "to setup\n  create-turtles 100 [ setxy 0 0 ]\nend"), ["mean [ rain ] of patches", "count turtles"]);
  assert.deepEqual(defaultSweepMetrics(mon, "to setup\n  clear-all\nend"), ["mean [ rain ] of patches"], "no agents: nothing to count");
  const own = [{ display: "n", data: { kind: "monitor", source: "count turtles" } }];
  assert.deepEqual(defaultSweepMetrics(own, "to setup create-turtles 5 end"), ["count turtles"], "already counted");
  assert.deepEqual(defaultSweepMetrics([], "breed [ farmers farmer ]"), ["count turtles"]);
});

test("the notice when a sweep finishes says what is ready, and counts the failures", () => {
  assert.equal(resultsReadyText("logit-beta sweep", 12, 0), "Results ready: logit-beta sweep finished, 12 runs. The Results tab has the table and chart.");
  assert.match(resultsReadyText("s", 1, 1), /1 run of which 1 failed/);
});

test("a new sweep is named without spaces, so NetLogo's own command line can run it", () => {
  assert.equal(defaultSweepName("tree-bonus-amount", []), "tree-bonus-amount-sweep");
  assert.equal(defaultSweepName("tree bonus", ["tree-bonus-sweep"]), "tree-bonus-sweep-2");
  assert.equal(defaultSweepName("rate", ["Rate-Sweep", "rate-sweep-2"]), "rate-sweep-3");
});


test("a sweep stops when the model stops itself if the code has a stop command", () => {
  assert.equal(modelStopsItself("to go\n  tick\n  if ticks >= 10 [ stop ]\nend"), true);
  assert.equal(modelStopsItself("to go\n  if ticks >= 10 [stop]\nend"), true);
  // A comment, a string and a name that only contains the word are not the command.
  assert.equal(modelStopsItself("to go\n  tick ; stop here\n  print \"stop\"\nend"), false);
  assert.equal(modelStopsItself("to go\n  set bus-stop 1\n  stop-all\nend"), false);
});
