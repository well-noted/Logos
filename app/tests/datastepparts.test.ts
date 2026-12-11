// The arithmetic behind the data panel's shared parts: bar positions and gradients, ribbon steps.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bandEdges, bandGradient, bandLabelColumns, barSpeech, fractionOf, pct, ribbonStepsFor, widthPct } from "../src/datastep/partslogic";
import { CONFIDENCE_BANDS, defaultAxis, makeAxis } from "../src/datastep/logic";
import { DUSTBOWL_WORLD } from "../dev/app-harness/datastep-fixtures";

test("a value sits at its share of the bar, held inside it; a log scale bends it", () => {
  assert.equal(fractionOf(0.5, 0, 1), 0.5);
  assert.equal(fractionOf(-3, 0, 1), 0);
  assert.equal(fractionOf(9, 0, 1), 1);
  assert.equal(fractionOf(NaN, 0, 1), 0);
  const log = (v: number) => Math.log(v / 1000) / Math.log(4000);
  assert.ok(Math.abs(fractionOf(63_245, 1000, 4_000_000, log) - 0.5) < 0.001);
});

test("the confidence bands run low to high over 40 percent, 30 and 30", () => {
  const e = bandEdges(CONFIDENCE_BANDS, 0, 1);
  assert.deepEqual(e.map((b) => [b.from, b.to, b.tone]), [[0, 0.4, "low"], [0.4, 0.7, "mid"], [0.7, 1, "high"]]);
  assert.equal(bandGradient(CONFIDENCE_BANDS, 0, 1), "linear-gradient(90deg, var(--ds-low) 0.00% 40.00%, var(--ds-mid) 40.00% 70.00%, var(--ds-high) 70.00% 100.00%)");
  assert.match(bandLabelColumns(CONFIDENCE_BANDS, 0, 1), /^40\.00fr 30\.00fr 30\.00fr$/);
});

test("what a screen reader hears for a bar", () => {
  assert.equal(barSpeech(0.69, CONFIDENCE_BANDS, (v) => v.toFixed(2)), "0.69, partly supported");
  assert.equal(barSpeech(0.7, CONFIDENCE_BANDS, (v) => v.toFixed(2)), "0.70, well supported");
  assert.equal(barSpeech(null, CONFIDENCE_BANDS), "not available");
});

test("the ribbon of a world is steps between its recorded variants, split halfway, with the best era marked", () => {
  const axis = defaultAxis(1900, 2026);
  const wind = DUSTBOWL_WORLD.layers.find((l) => l.name === "wind")!;
  const r = ribbonStepsFor(wind, 1935, axis);
  assert.deepEqual(r.notches, [1935, 2017]);
  assert.equal(r.steps.length, 2);
  assert.equal(r.steps[0].from, 1900);
  assert.equal(r.steps[0].to, (1935 + 2017) / 2);
  assert.equal(r.steps[1].to, 2026);
  assert.equal(r.best, 1935, "equal scores: the earlier era");
  const relief = ribbonStepsFor(DUSTBOWL_WORLD.layers[0], 1935, axis);
  assert.equal(relief.steps.length, 1);
  assert.equal(relief.steps[0].value, 0.95);
});

test("a layer with no recorded score has notches but no steps and no best era: nothing is invented", () => {
  const axis = defaultAxis(1900, 2026);
  const census = DUSTBOWL_WORLD.layers.find((l) => l.name === "census")!;
  const r = ribbonStepsFor(census, 1935, axis);
  assert.deepEqual(r.steps, []);
  assert.equal(r.best, null);
  assert.deepEqual(r.notches, [1935]);
});

test("positions along an axis are percentages, and a one-year span stays visible", () => {
  const a = makeAxis([[0, 0], [100, 1]]);
  assert.equal(pct(a, 25), "25.00%");
  assert.equal(widthPct(a, 10, 30), "20.00%");
  assert.equal(widthPct(a, 10, 10), "0.60%");
});
