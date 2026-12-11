// A slider with long Units text keeps its name: both shorten with an ellipsis, the value first,
// and the value's whole text is in its tooltip.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("../src/styles.css", import.meta.url), "utf8");
const iface = readFileSync(new URL("../src/interface/tab.tsx", import.meta.url), "utf8");

test("a slider's label and value both shorten instead of one pushing the other out", () => {
  assert.match(css, /\.w-slider \.row > label \{[^}]*text-overflow: ellipsis/);
  assert.match(css, /\.w-slider \.row > \.val \{[^}]*max-width: 60%[^}]*text-overflow: ellipsis/);
});

test("the slider's whole value, with its units, is its tooltip", () => {
  assert.match(iface, /class="val" data-widest=\{widest\} title=\{valueText\}/);
});

test("the interface toolbar's buttons keep their word on one line", () => {
  assert.match(css, /\.toolbar\.iface-bar \.btn \{[^}]*white-space: nowrap/);
});
