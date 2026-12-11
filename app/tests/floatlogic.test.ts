// The floating assistant's running line and its model list.
import { test } from "node:test";
import assert from "node:assert/strict";
import { describeStep, modelChoices, noteUsed, readUsed, stepChoice } from "../src/assistant/floatlogic";

test("a tool's step reads as a short line with what it works on", () => {
  assert.equal(describeStep("model.code"), "Reading the code");
  assert.equal(describeStep("model.set_procedure", "abandon-land"), "Changing abandon-land");
  assert.equal(describeStep("model.add_widget"), "Adding to the Interface");
  assert.equal(describeStep("model.delete_widget", "families left"), "Removing families left");
  assert.equal(describeStep("experiment.run", "New Deal policies"), "Running New Deal policies");
  assert.equal(describeStep("experiment.start"), "Running the experiment");
  assert.equal(describeStep("data.read", "dustbowl-data/rain.csv"), "Reading dustbowl-data/rain.csv");
  assert.equal(describeStep("notebook.run_cell"), "Running the notebook");
  assert.equal(describeStep("model.export_nlogox"), "Exporting the model");
  assert.equal(describeStep("something_new.look"), "Reading something new");
  assert.equal(describeStep("model.code", "  "), "Reading the code");
});

test("Ctrl+Alt+M moves through the model in use, the configured ones and those used before", () => {
  const list = modelChoices(
    { provider: "anthropic", model: "claude-sonnet-5-5" },
    [{ kind: "anthropic", model: "claude-sonnet-5-5" }, { kind: "openai", model: "gpt-x" }, { kind: "ollama", model: "" }],
    [{ provider: "anthropic", model: "claude-opus-5-5" }, { provider: "openai", model: "gpt-x" }],
  );
  assert.deepEqual(list.map((c) => `${c.provider}:${c.model}`), ["anthropic:claude-sonnet-5-5", "openai:gpt-x", "anthropic:claude-opus-5-5"]);
  assert.deepEqual(modelChoices(null, []), []);
  assert.equal(stepChoice(3, 0, 1), 1);
  assert.equal(stepChoice(3, 2, 1), 0);
  assert.equal(stepChoice(3, 0, -1), 2);
  assert.equal(stepChoice(0, 0, 1), 0);
});

test("models used before are kept newest first, each once", () => {
  const a = { provider: "anthropic", model: "a" }, b = { provider: "openai", model: "b" };
  assert.deepEqual(noteUsed([a, b], b), [b, a]);
  assert.deepEqual(noteUsed([], a, 1), [a]);
  assert.deepEqual(readUsed([a, { provider: 1 }, null, b]), [a, b]);
  assert.deepEqual(readUsed("nonsense"), []);
});
