// Calibration's arithmetic: cost in runs, the surrogate offer, how fits read, the runs' spread.
import { test } from "node:test";
import assert from "node:assert/strict";
import { LARGE_CALIBRATION, MEASURES, type Spec, badRuns, costOf, dimsOf, fitText, histogram, mixWeights, nestedMixes, profileSpec, seriesProblems, settingsOf, surrogateFor } from "../src/calibration/logic";

test("a calibration costs its settings times the runs of each", () => {
  // ABC: 100 particles × 5 waves; each setting runs 10 repetitions × 7 paradigms.
  const abc = costOf({ kind: "abc-smc", particles: 100, waves: 5, quantile: 0.5 }, 2, 10, 7);
  assert.deepEqual(abc, { settings: 500, perSetting: 70, runs: 35000, large: true });
  // Janssen, DeCaro and Lee: 9 × 41 settings × 30 runs is 11,070.
  assert.equal(costOf({ kind: "sample", settings: 369 }, 2, 30, 1).runs, 11070);
  assert.equal(settingsOf({ kind: "profile", center: [1, 2], steps: 9 }, 2), 19);
});

test("the surrogate is offered for a large calibration, but not to itself", () => {
  const ei = surrogateFor(3);
  assert.deepEqual(ei, { kind: "gp-ei", initial: 15, batch: 5, waves: 6 });
  assert.equal(costOf(ei, 3, 100, 1).large, false);
  assert.ok(costOf(ei, 3, 100, 1).runs > LARGE_CALIBRATION);
  assert.equal(costOf({ kind: "nsga2", population: 40, generations: 10 }, 2, 1, 1).large, false);
});

test("a fit reads as a distance or as the fit index", () => {
  assert.equal(fitText(0.15, "index"), "fit index 0.85");
  assert.equal(fitText(0.123456, "distance"), "distance 0.123");
  assert.equal(fitText(0.5, undefined), "distance 0.5");
  assert.equal(fitText(Infinity, "index"), "–");
});

test("a profile keeps the spec and starts at the best", () => {
  const spec = { method: { kind: "nsga2" as const, population: 4, generations: 1 }, parameters: [], targets: [], seed: 1, fit: "index" as const };
  assert.deepEqual(profileSpec(spec, [0.5, 3]), { ...spec, method: { kind: "profile", center: [0.5, 3], steps: 9 } });
});

test("the runs' fits are binned and the bad ones counted", () => {
  const runs = [0.1, 0.12, 0.11, 0.1, 0.9, Infinity];
  const h = histogram(runs, 4);
  assert.equal(h.missing, 1);
  assert.deepEqual(h.bins, [4, 0, 0, 1]);
  assert.equal(h.lo, 0.1);
  // The 0.9 run and the one without a number.
  assert.equal(badRuns(runs), 2);
  assert.equal(badRuns([0.01, 0.02, 0.03]), 0);
});

test("a mix's weights are found by breed, and its fractions count as dimensions", () => {
  const mixes = mixWeights(["a", "homesteads-weight-satisficing", "homesteads-weight-q-learning", "logos-cows-weight-consumat", "fence-weight-steel"]);
  assert.deepEqual(mixes.map((m) => [m.breed, m.prefix, m.weights.map((w) => w.paradigm)]),
    [["homesteads", "", ["satisficing", "q-learning"]], ["cows", "logos-", ["consumat"]]]);
  const spec: Spec = { method: { kind: "sample", settings: 50 }, parameters: [{ name: "rate", min: 0, max: 1 }], targets: [], seed: 1,
    shares: [{ label: "homesteads mix", weights: ["w1", "w2", "w3"], off: ["w4"] }] };
  assert.equal(dimsOf(spec), 3);
  // A mix of one paradigm and nothing else: one setting.
  assert.equal(costOf({ kind: "abc-smc", particles: 100, waves: 5, quantile: 0.5 }, 0, 10, 1).runs, 10);
});

test("nested mixes add one paradigm at a time and hold the rest at 0", () => {
  const spec: Spec = { method: { kind: "gp-ei", initial: 10, batch: 5, waves: 6 }, parameters: [], targets: [], seed: 1 };
  const group = { label: "homesteads mix", weights: ["w-a", "w-b", "w-c"], off: ["w-d"] };
  const specs = nestedMixes(spec, group, (w) => w.slice(2));
  assert.deepEqual(specs.map((s) => s.shares), [
    [{ label: "homesteads mix", weights: ["w-a"], off: ["w-b", "w-c", "w-d"] }],
    [{ label: "homesteads mix", weights: ["w-a", "w-b"], off: ["w-c", "w-d"] }],
    [{ label: "homesteads mix", weights: ["w-a", "w-b", "w-c"], off: ["w-d"] }],
  ]);
  assert.deepEqual(specs.map((s) => s.label), ["homesteads mix of 1: a", "homesteads mix of 2: a, b", "homesteads mix of 3: a, b, c"]);
  assert.deepEqual(specs.map(dimsOf), [0, 1, 2]);
});

test("recorded series need a file and columns, and rules a series and a number", () => {
  const s = { metric: "count", file: "obs.csv", stepColumn: "year", valueColumn: "count" };
  assert.equal(seriesProblems([s], [{ series: 0, measure: "rms", op: "<=", value: 2 }]), null);
  assert.equal(seriesProblems([{ ...s, valueColumn: "" }], []), "Give the file and its step and value columns for the recorded count.");
  assert.equal(seriesProblems([s], [{ series: 1, measure: "rms", op: "<=", value: 2 }]), "Each rule needs a recorded series.");
  assert.equal(seriesProblems([s], [{ series: 0, measure: "rms", op: "<=", value: NaN }]), "Give each rule a number.");
  // A ratio's rule starts as "within 10% of 1".
  assert.deepEqual(MEASURES.find((m) => m.value === "peak-height"), { value: "peak-height", label: "peak height (model / recorded)", op: "within", value0: 0.1 });
});

test("the hybrid and Morris screening count their runs", () => {
  // 3 parameters: the default population is 4 + floor(3 ln 3) = 7.
  const hybrid = { kind: "hybrid-evolutionary", generations: 10, restarts: 1, population: null, sigma: 0.3, local_search: "nelder-mead", polish_waves: 20 } as const;
  assert.equal(settingsOf(hybrid, 3), 10 * 7 + 20);
  assert.equal(settingsOf({ ...hybrid, local_search: "none", population: 12 }, 3), 120);
  const morris = { kind: "morris-fit", trajectories: 10, levels: 4, keep: 0.1, then: { kind: "differential-evolution", population: 20, f: 0.7, cr: 0.9, generations: 15 } } as const;
  assert.equal(settingsOf(morris, 3), 10 * 4 + 300);
});

test("simulated annealing and differential evolution count their runs; replication replaces the repetitions", () => {
  assert.equal(settingsOf({ kind: "simulated-annealing", iterations: 200, initial_temperature: 1, cooling_rate: 0.98, step_size: 0.2 }, 2), 200);
  assert.equal(settingsOf({ kind: "differential-evolution", population: 20, f: 0.7, cr: 0.9, generations: 15 }, 2), 300);
  const abc = { kind: "abc-smc", particles: 10, waves: 2, quantile: 0.5 } as const;
  assert.equal(costOf(abc, 2, 10, 1).runs, 200);
  assert.equal(costOf(abc, 2, 1, 1, { replicates: 5, commonRandomNumbers: true }).runs, 100);
  // Adaptive replicates are costed at their cap.
  assert.equal(costOf(abc, 2, 1, 2, { replicates: 5, commonRandomNumbers: true, adaptive: { halfWidth: 0.1, maxReplicates: 20 } }).runs, 800);
});
