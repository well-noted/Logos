// The notebook's progress and placing, and the analysis picker's names.
import { test } from "node:test";
import assert from "node:assert/strict";
import { insertIndex, progressText } from "../src/notebook/progress";
import { needsNoExperiment, oddNotebookPath, resultsLabel, sameAnalysis } from "../src/notebook/analysisnames";

test("the kernel's status says what is running and for how long", () => {
  const t0 = 1_000_000;
  assert.equal(progressText(null, "python", t0), "Idle");
  assert.equal(progressText({ index: 4, starting: false, since: t0 }, "python", t0 + 1000), "Running cell 5");
  assert.equal(progressText({ index: 4, step: 3, of: 11, starting: false, since: t0 }, "python", t0 + 12_400), "Running cell 3 of 11, 12 s");
  assert.match(progressText({ index: 1, step: 1, of: 11, starting: true, since: t0 }, "python", t0), /^Starting Python for cell 1 of 11… \(the first run can take a minute\)$/);
  assert.match(progressText({ index: 0, starting: true, since: t0 }, "r", t0 + 40_000), /^Starting R… .*, 40 s$/);
});

test("an analysis goes at the end unless a cell was chosen, and never above the data cell", () => {
  // Nothing chosen: the end, though cell 0 shows as selected.
  assert.equal(insertIndex(11, 0, false, 1), 11);
  // Chosen: below it.
  assert.equal(insertIndex(11, 4, true, 1), 5);
  // The heading chosen, above the data cell: below the data cell instead.
  assert.equal(insertIndex(11, 0, true, 1), 2);
  assert.equal(insertIndex(0, 0, false, -1), 0);
  assert.equal(insertIndex(3, 9, true, -1), 3);
});

test("results are named by when they ran and how many runs they have", () => {
  // The label shows the computer's time zone, so fix one: on a runner in UTC the same moment is
  // already Oct 30.
  const zone = process.env.TZ;
  process.env.TZ = "America/Los_Angeles";
  try {
    resultsLabelCases();
  } finally {
    if (zone === undefined) delete process.env.TZ; else process.env.TZ = zone;
  }
});

function resultsLabelCases() {
  const now = new Date("2026-10-30T09:00:00");
  const r = { created: "2026-10-29T20:09:46.695022900-07:00", complete: true, runCount: 70, saved: 70 };
  const label = resultsLabel(r, "en-US", now);
  assert.match(label, /^Oct 29, \d{1,2}:09 [AP]M: 70 runs, finished$/);
  assert.match(resultsLabel({ ...r, complete: false, saved: 31 }, "en-US", now), /: 31 of 70 runs, not finished$/);
  assert.match(resultsLabel({ ...r, created: "2025-03-01T10:00:00Z" }, "en-US", now), /2025/);
  assert.equal(resultsLabel({ created: "not a date", complete: false }, "en-US", now), "not a date (not finished)");
}

test("an analysis with the same kind, settings and metrics is the same one", () => {
  const a = { kind: "summary_by_parameter", bindings: { target_metric: "count homesteads", control_param: "p" } };
  assert.ok(sameAnalysis(a, { ...a, bindings: { ...a.bindings, where_param: "" } }));
  assert.ok(sameAnalysis({ kind: "odd_protocol_markdown", bindings: { breed: "x", schedule: "go" } }, { kind: "odd_protocol_markdown", bindings: { breed: "x" } }));
  assert.ok(!sameAnalysis(a, { ...a, bindings: { ...a.bindings, control_param: "q" } }));
  assert.ok(!sameAnalysis(a, { ...a, kind: "line_over_ticks" }));
  assert.ok(sameAnalysis({ kind: "k", metrics: ["b", "a"] }, { kind: "k", metrics: ["a", "b"] }));
  assert.ok(!sameAnalysis({ kind: "k", metrics: ["a"] }, { kind: "k", metrics: ["a", "b"] }));
});

test("the ODD from the model needs no experiment; every other analysis does", () => {
  assert.equal(needsNoExperiment("odd_from_model"), true);
  assert.equal(needsNoExperiment("line_over_ticks"), false);
});

test("the ODD notebook sits beside the model, named after it", () => {
  assert.equal(oddNotebookPath("C:\\m\\Alaska.nlogox"), "C:\\m\\Alaska ODD.ipynb");
  assert.equal(oddNotebookPath("/m/fire.nlogo"), "/m/fire ODD.ipynb");
});
