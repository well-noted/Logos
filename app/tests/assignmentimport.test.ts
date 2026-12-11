// Reading a whole assignment written in Word: the title, the instructions, the parts with
// their settings, runs, records and questions, and what was found, guessed or missing.
import { test } from "node:test";
import assert from "node:assert/strict";
import { addNote, countFindings, noAiWords, plain, readAssignment, reporterFor, type ModelFacts } from "../src/classroom/assignmentimport";

const facts: ModelFacts = {
  globals: [
    { name: "move-dist", kind: "slider", value: "1", min: 1, max: 10 },
    { name: "init-foragers", kind: "slider", value: "10", min: 1, max: 20 },
    { name: "search-cost", kind: "slider", value: "3", min: 0, max: 10 },
    { name: "food-value", kind: "slider", value: "30", min: 1, max: 50 },
    { name: "reproduce", kind: "switch", value: "false" },
    { name: "max-ticks", kind: "input", value: "0" },
    { name: "label", kind: "input", value: '"run 1"' },
  ],
  monitors: [
    { label: "Forager Energy", reporter: "forager-energy" },
    { label: "Time in Patch", reporter: "time-in-patch" },
    { label: "Foraging Costs", reporter: "foraging-costs" },
    { label: "Active Foragers", reporter: "count foragers" },
  ],
  breeds: ["foragers"],
};

// Built like a course's Word template, as the Word import writes it.
const DOC = `# **Foraging Model Assignment**

## **Overview**

Fill in the fields and hand it in.

### **A) Open experiments**

**Step 1:** Set the sliders to the values in the chart.

| **Name of parameter (slider)** | **Value** |
| --- | --- |
| Move-dist (cells a forager moves) | 1 |
| Init-foragers (do NOT change in this part) | 10 (do not change) |
| Search-cost (cost of searching) | 3 |
| Food-value (calories) | 16 |

**Step 2:** Choose a parameter to change of the ones not marked “do not change.”

**Step 3:** Choose one variable to record:

1. “mean energy per forager”
2. “average time in patch”

**Step 4:** Change it to 3 different values, and run the simulation 4 times for each. Each run lasts 1000 ticks.

_Name, Date_

**Parameter Chosen (in Step 2):**

**Variable Chosen (in Step 3):**

**Hypothesis:**

|  | **Value 1:** | **Value 2:** |
| --- | --- | --- |
| **Result 1** |  |  |

1. What happened to the variable?
2. Did it match your hypothesis?

### **B) Directed experiments**

**Step 1:** Increasing the number of foragers from 1 to 5 to 20 will change the “average time in patch.”

1. Make sure the “number of foragers” (init-foragers) is at 1.
2. Set all other parameters to the values listed in chart above.
3. Set max-tick to 500. Run the model until it stops.

| **Values to record at the end of the simulation** | **1 forager** | **5 foragers** |
| --- | --- | --- |
| “Average time in patch” |  |  |
| Number of ticks |  |  |
| Number of foragers remaining |  |  |

## Answer the Questions

1. What might explain the results?

_Max 500 words._
`;

test("a document's title, instructions and parts", () => {
  const r = readAssignment(DOC, facts);
  assert.equal(r.title, "Foraging Model Assignment");
  assert.equal(r.instructions, "## Overview\n\nFill in the fields and hand it in.");
  // Part A lets students choose the parameter: one part where they choose.
  assert.deepEqual(r.presets.map((p) => p.preset.name), ["Part A", "Part B"]);
  assert.ok(r.presets.every((p) => p.complete));
  const c = countFindings(r);
  assert.ok(c.found > 0 && c.guessed > 0, JSON.stringify(c));
});

test("a part where students choose the parameter", () => {
  const a = readAssignment(DOC, facts).presets[0].preset;
  // The settings not marked "do not change", each with its starting values, range and the
  // chart's value it is held at when another is chosen; none varied yet.
  assert.deepEqual(a.parameters, []);
  assert.deepEqual(a.choices, [
    // At an end of its range, the middle is added for a third value.
    { name: "move-dist", values: ["1", "5", "10"], min: 1, max: 10, value: "1" },
    { name: "search-cost", values: ["0", "3", "10"], min: 0, max: 10, value: "3" },
    { name: "food-value", values: ["1", "16", "50"], min: 1, max: 50, value: "16" },
  ]);
  assert.equal(a.repetitions, 4);
  assert.equal(a.stopTick, 1000);
  assert.deepEqual(a.metrics, ["forager-energy", "time-in-patch"]);
  // Locked: "do not change", and what the chart leaves out at the model's values.
  assert.deepEqual(a.locked, [
    { name: "init-foragers", value: "10" }, { name: "reproduce", value: "false" }, { name: "max-ticks", value: "1000" },
  ]);
  // The fields students fill in become questions, but the preset names its own parameter, and
  // the hypothesis has its own field.
  assert.deepEqual(a.questions, ["Variable Chosen (in Step 3)", "What happened to the variable?", "Did it match your hypothesis?"]);
  assert.doesNotMatch(a.instructions, /Result 1|Name, Date|Hypothesis:|What happened/);
  assert.match(a.instructions, /^### A\) Open experiments\n\n\*\*Step 1:\*\*/);
  assert.match(a.instructions, /\| Food-value \(calories\) \| 16 \|/);
});

test("a part that names its slider and values, and takes the chart above", () => {
  const r = readAssignment(DOC, facts);
  const b = r.presets[1];
  assert.deepEqual(b.preset.parameters, [{ name: "init-foragers", values: ["1", "5", "20"], min: 1, max: 20 }]);
  assert.equal(b.preset.stopTick, 500);
  assert.equal(b.preset.repetitions, 1);
  assert.deepEqual(b.preset.metrics, ["time-in-patch", "ticks", "count foragers"]);
  assert.ok(b.preset.locked.some((l) => l.name === "food-value" && l.value === "16"));
  assert.ok(!b.preset.locked.some((l) => l.name === "init-foragers"));
  // The questions after the last part go to it, and the note after them to its instructions.
  assert.deepEqual(b.preset.questions, ["What might explain the results?"]);
  assert.match(b.preset.instructions, /_Max 500 words\._$/);
  const status = (what: string) => b.findings.filter((f) => f.what === what).map((f) => f.status);
  assert.deepEqual(status("Varies"), ["found"]);
  assert.deepEqual(status("Settings"), ["guessed"]);
  assert.ok(status("Runs per value").includes("missing"));
});

test("monitors are matched by their words", () => {
  assert.deepEqual(reporterFor("average time in patch", facts), { reporter: "time-in-patch", status: "found", note: "“average time in patch” is the monitor Time in Patch" });
  assert.equal(reporterFor("mean energy per forager", facts)?.status, "found");
  assert.equal(reporterFor("average search costs", facts)?.reporter, "foraging-costs");
  assert.equal(reporterFor("average search costs", facts)?.status, "guessed");
  assert.equal(reporterFor("Number of ticks", facts)?.reporter, "ticks");
  assert.equal(reporterFor("setup", facts), null);
  assert.equal(reporterFor("do not change", facts), null);
});

test("experiments as parts, names matched loosely, and numbers from the text as guesses", () => {
  const doc = "# Lab\n\n## Experiment 1\n\n| Setting | Value |\n| --- | --- |\n| Search Cost: per step | 5 |\n| INIT_FORAGERS (agents) | 10% |\n\n"
    + "Vary move-dist from 1 to 2 to 3, and run it 3 times for 200 ticks.\n\n1. What changed?\n";
  const r = readAssignment(doc, facts);
  const p = r.presets[0];
  assert.equal(p.preset.name, "Experiment 1");
  assert.deepEqual(p.preset.locked.slice(0, 2), [{ name: "search-cost", value: "5" }, { name: "init-foragers", value: "10" }]);
  assert.deepEqual(p.preset.parameters[0].values, ["1", "2", "3"]);
  assert.equal(p.preset.repetitions, 3);
  assert.equal(p.preset.stopTick, 200);
  assert.deepEqual(p.preset.questions, ["What changed?"]);
  for (const what of ["Values", "Runs per value", "Each run stops"]) {
    assert.equal(p.findings.find((f) => f.what === what)?.status, "guessed", what);
  }
  // A count of runs after the values isn't one of them.
  const b = readAssignment("# L\n\n## Part B\n\nRun move-dist from 10 to 50 to 100 to 200, 4 times each, for 500 ticks.\n", facts).presets[0].preset;
  assert.deepEqual(b.parameters[0].values, ["10", "50", "100", "200"]);
  assert.equal(b.repetitions, 4);
});

test("a document without parts is all instructions", () => {
  const r = readAssignment("# Notes\n\nRead the **Info** tab.\n", facts);
  assert.equal(r.title, "Notes");
  assert.equal(r.instructions, "Read the **Info** tab.");
  assert.deepEqual(r.presets, []);
  assert.equal(r.findings.find((f) => f.what === "Parts")?.status, "missing");
  assert.equal(plain("**Bold** and _it_ \\*x\\*"), "Bold and it *x*");
  // A page header's picture, which the Word import puts before the title, stays in the instructions.
  const logo = "![logo](file:Lab%20files/logo.jpeg)";
  assert.equal(readAssignment(`${logo}\n\n# Notes\n\nRead it.\n`, facts).instructions, `${logo}\n\nRead it.`);
  assert.match(readAssignment(`${logo}\n\n${DOC}`, facts).instructions, /^!\[logo\]\(file:Lab%20files\/logo\.jpeg\)\n\n## Overview/);
});

test("a part that asks students to watch, with no runs or values, is guessed an observation part", () => {
  const doc = "# Lab\n\n## Part C: Watching\n\nWatch one run. At tick 100 and at tick 300, look at the sheep and the wolves.\n\n1. What do the sheep do after the wolves peak?\n";
  const p = readAssignment(doc, facts).presets[0];
  assert.equal(p.preset.kind, "observe");
  assert.deepEqual(p.preset.snapshots, [{ name: "At tick 100", questions: [] }, { name: "At tick 300", questions: [] }]);
  assert.deepEqual(p.preset.questions, ["What do the sheep do after the wolves peak?"]);
  assert.deepEqual(p.preset.parameters, []);
  assert.equal(p.findings.find((f) => f.what === "Kind")?.status, "guessed");
  assert.ok(p.complete);
});

test("the form a part has the student fill in, and the variable they choose", () => {
  const [a, b] = readAssignment(DOC, facts).presets.map((p) => p.preset);
  // "Choose one variable to record" with its list: a pick, answering the form's field.
  assert.deepEqual(a.picks, [{
    question: "Variable Chosen (in Step 3)",
    options: ["“mean energy per forager”", "“average time in patch”"],
    reporters: ["forager-energy", "time-in-patch"],
  }]);
  assert.ok(a.questions.includes("Variable Chosen (in Step 3)"));
  // The outline in the document's order: the fields, the table of runs, the questions.
  assert.deepEqual(a.form, [
    { kind: "field", label: "Name, Date", fills: "name" },
    { kind: "field", label: "Parameter Chosen (in Step 2)", fills: "parameter" },
    { kind: "field", label: "Variable Chosen (in Step 3)", fills: "answer", question: "Variable Chosen (in Step 3)" },
    { kind: "field", label: "Hypothesis", fills: "hypothesis" },
    { kind: "runs", columns: ["Value 1:", "Value 2:"], rows: ["Result 1"] },
    { kind: "question", question: "What happened to the variable?" },
    { kind: "question", question: "Did it match your hypothesis?" },
  ]);
  // Part B's chart of values to record stays a grid, each row its measure; the questions after
  // the last part are its.
  assert.deepEqual(b.form, [
    { kind: "grid", corner: "Values to record at the end of the simulation", columns: ["1 forager", "5 foragers"],
      rows: ["“Average time in patch”", "Number of ticks", "Number of foragers remaining"], reporters: ["time-in-patch", "ticks", "count foragers"] },
    { kind: "question", question: "What might explain the results?" },
  ]);
  // A part with nothing to fill in but questions keeps the plain layout.
  const plainPart = readAssignment("# L\n\n## Part A\n\nVary move-dist from 1 to 5.\n\n1. What changed?\n", facts).presets[0].preset;
  assert.equal(plainPart.form, undefined);
});

test("a hypothesis the student chooses is a pick, placed where the document asks it", () => {
  const doc = "# L\n\n## Part B\n\n**Step 1:** Choose which one of the following hypotheses you want to support.\n\n"
    + "1. More foragers will **increase** the time in patch.\n2. More foragers will **decrease** it.\n\n"
    + "**Step 2:** Vary init-foragers from 1 to 5 to 20.\n\n"
    + "| **Values to record** | **1 forager** | **5 foragers** | **20 foragers** |\n| --- | --- | --- | --- |\n| Number of ticks |  |  |  |\n";
  const p = readAssignment(doc, facts).presets[0].preset;
  assert.deepEqual(p.picks, [{ question: "Hypothesis chosen (in Step 1)", options: ["More foragers will increase the time in patch.", "More foragers will decrease it."] }]);
  assert.equal(p.questions[0], "Hypothesis chosen (in Step 1)");
  assert.deepEqual(p.form?.map((f) => f.kind), ["field", "grid"]);
  assert.deepEqual(p.form?.[0], { kind: "field", label: "Hypothesis chosen (in Step 1)", fills: "answer", question: "Hypothesis chosen (in Step 1)" });
});

test("steps Logos does and charts elsewhere are flagged with a note to add", () => {
  const r = readAssignment(DOC, facts);
  const b = r.presets[1];
  const notes = b.flags.map((f) => f.note).join(" ");
  // "Set all other parameters to the values listed in chart above" and "Set max-tick to 500".
  assert.match(notes, /Logos sets the sliders to the part's values/);
  assert.match(notes, /The chart is in Part A/);
  assert.match(notes, /Each run stops at tick 500 by itself/);
  assert.match(notes, /One Run runs every value of init-foragers/);
  assert.ok(b.flags.every((f) => f.quote && f.anchor));
  // Part A's "Set the sliders to the values in the chart" too; the instructor's text is unchanged.
  assert.ok(r.presets[0].flags.some((f) => /Set the sliders/.test(f.quote)));
  assert.match(r.presets[1].preset.instructions, /Set all other parameters to the values listed in chart above\./);
  // Adding a note puts it after the block, quoted, and leaves the rest.
  const md = "**Step 2:**\n\n1. Set max-tick to 500.\n2. Run it.\n\n**Step 3:** Next.";
  assert.equal(addNote(md, "1. Set max-tick to 500.", "Each run stops at tick 500 by itself."),
    "**Step 2:**\n\n1. Set max-tick to 500.\n2. Run it.\n\n> **In Logos:** Each run stops at tick 500 by itself.\n\n**Step 3:** Next.");
  assert.match(addNote("Only.", "nothing like it", "N."), /^Only\.\n\n> \*\*In Logos:\*\* N\.\n$/);
});

test("pictures of the view a part asks for, placed where the document asks", () => {
  const doc = "# Lab\n\n## Experiment 1\n\nVary move-dist from 1 to 2 to 3, and run it 2 times for 600 ticks.\n\n"
    + "Take a screenshot of the view at tick 500 of the first run of each value.\n\n"
    + "| | Value 1 | Value 2 |\n| --- | --- | --- |\n| Result 1 | | |\n\n"
    + "Also include a picture of the world at the end of run 2.\n\n1. What changed?\n";
  const p = readAssignment(doc, facts).presets[0];
  assert.deepEqual(p.preset.pictures, [{ tick: 500, runs: "first of each value" }, { tick: null, runs: "2" }]);
  // The stop is still the run's 600 ticks, not a picture's tick.
  assert.equal(p.preset.stopTick, 600);
  assert.deepEqual(p.findings.filter((f) => f.what === "Pictures").map((f) => f.status), ["guessed", "guessed"]);
  assert.match(p.findings.find((f) => f.what === "Pictures")!.note, /^At tick 500 of the first run of each value, read from “Take a screenshot/);
  // In the form, each where the document asks for it.
  const kinds = p.preset.form!.map((f) => f.kind);
  assert.deepEqual(kinds, ["pictures", "runs", "pictures", "question"]);
  assert.deepEqual(p.preset.form![0], { kind: "pictures", label: "Take a screenshot of the view at tick 500 of the first run of each value" });

  // A run not named: the first of each value; the pictures alone are no form.
  const q = readAssignment("# Lab\n\n## Part B\n\nRun move-dist from 1 to 5, 3 times each. Take a screenshot at tick 200.\n", facts).presets[0];
  assert.deepEqual(q.preset.pictures, [{ tick: 200, runs: "first of each value" }]);
  assert.equal(q.preset.form, undefined);
  assert.match(q.findings.find((f) => f.what === "Pictures")!.note, /no run named/);

  // A part that only watches is still an observation part, with no pictures of runs.
  const o = readAssignment("# Lab\n\n## Part C\n\nWatch one run and take a screenshot at tick 100.\n", facts).presets[0];
  assert.equal(o.preset.kind, "observe");
  assert.equal(o.preset.pictures, undefined);
  // Words about pictures that ask for none are left alone.
  assert.equal(readAssignment("# Lab\n\n## Part D\n\nVary move-dist from 1 to 5. The picture above shows the sliders.\n", facts).presets[0].preset.pictures, undefined);
});


test("a document that says students may not use AI guesses the assistant off", () => {
  assert.match(noAiWords("# Lab\n\nWork alone. **Do not use AI** tools to write your answers.") ?? "", /^“Do not use AI tools to write your answers\.”/);
  assert.ok(noAiWords("You may not use ChatGPT or other chatbots."));
  assert.ok(noAiWords("Answer without generative AI."));
  assert.equal(noAiWords("Use the model's AI agents to explore."), undefined);
  assert.equal(noAiWords("No foragers remain at the end."), undefined);
  assert.ok(readAssignment("# Lab\n\nDo not use AI.\n\n## Part A\n\nVary move-dist from 1 to 2.\n", facts).assistantOff);
  assert.equal(readAssignment(DOC, facts).assistantOff, undefined);
});
