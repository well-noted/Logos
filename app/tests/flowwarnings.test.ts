// A Flowchart warning's "Fix with the assistant": the message it sends to the chat.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixWarningMessage } from "../src/flow/warnings";

test("a warning's fix message names the block, keeps the warning and mentions the Flowchart", () => {
  const w = "`farmers` stand in for the patches: give `patches-own` the variables instead.";
  const m = fixWarningMessage("farmers", w);
  assert.equal(m, `The Flowchart warns about farmers: ${w} Please fix this in the code.`);
  // The Rust side makes a message naming the Flowchart a chart turn (assistant::mentions_chart).
  assert.match(m.toLowerCase(), /flowchart/);
});

test("a warning without a closing stop gets one", () => {
  assert.equal(
    fixWarningMessage("go", "  `tick` comes before `ask`  "),
    "The Flowchart warns about go: `tick` comes before `ask`. Please fix this in the code.",
  );
});
