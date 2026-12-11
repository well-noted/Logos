// Observations under a chart: reading them from a cell's output, the prompt, and the draft mark.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DRAFT_MARK, isDraft, observationsIn, prosePrompt, undraft } from "../src/notebook/observations";

const printed = "Loaded 70 rows\n\nObservations:\n- Final count is highest with p = a (3 ± 1) and lowest with p = b (1 ± 0.5): a difference of 2.\n- Run-to-run spread (CV) is largest with p = a (0.33).\n";

test("the sentences under Observations: are read from a cell's output", () => {
  assert.deepEqual(observationsIn(["Loaded 70 rows\n", printed.slice(15)]), [
    "Final count is highest with p = a (3 ± 1) and lowest with p = b (1 ± 0.5): a difference of 2.",
    "Run-to-run spread (CV) is largest with p = a (0.33).",
  ]);
  assert.equal(observationsIn(["no observations here\n"]), null);
  assert.equal(observationsIn(["Observations:\n\nmore\n"]), null);
});

test("the prompt asks for prose from these numbers only, in a draft cell after the chart", () => {
  const p = prosePrompt("analysis.ipynb", 4, "Metrics over time", ["A.", "B."]);
  assert.ok(p.includes("cell 5 (Metrics over time)"));
  assert.ok(p.includes("- A.\n- B."));
  assert.ok(p.includes("at index 5"));
  assert.ok(p.endsWith(DRAFT_MARK));
});

test("a draft stays a draft until the researcher edits it", () => {
  const draft = `${DRAFT_MARK}\n\nThe counts differ.`;
  assert.ok(isDraft(draft));
  assert.ok(!isDraft("The counts differ."));
  assert.equal(undraft(draft, draft), draft);
  assert.equal(undraft(draft, `${DRAFT_MARK}\n\nThe counts differ a lot.`), "The counts differ a lot.");
  assert.equal(undraft(draft, "Rewritten."), "Rewritten.");
  assert.equal(undraft("Mine.", "Mine, edited."), "Mine, edited.");
});
