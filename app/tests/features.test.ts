// The feature switch in the front end: an entry registered with `feature: "llm-and-publishing"` is
// absent while the build lacks the feature and present when it has it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { buildFeatures, featureOn, shown } from "../src/features";

const entries = [
  { id: "open", title: "Open" },
  { id: "probe", title: "Gated probe", feature: "llm-and-publishing" },
];

test("a build without the feature hides the entry", () => {
  assert.deepEqual(shown(entries, []).map((e) => e.id), ["open"]);
  assert.deepEqual(shown(entries, ["gpu"]).map((e) => e.id), ["open"]);
});

test("a build with the feature shows it", () => {
  assert.deepEqual(shown(entries, ["llm-and-publishing"]).map((e) => e.id), ["open", "probe"]);
});

test("until the host has said, nothing gated shows", () => {
  buildFeatures.value = [];
  assert.deepEqual(shown(entries).map((e) => e.id), ["open"]);
  assert.equal(featureOn("llm-and-publishing"), false);
  buildFeatures.value = ["llm-and-publishing"];
  assert.deepEqual(shown(entries).map((e) => e.id), ["open", "probe"]);
  assert.equal(featureOn("llm-and-publishing"), true);
  buildFeatures.value = [];
});
