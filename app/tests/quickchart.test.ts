// The run page's quick chart: what it draws for each kind of x axis and coloring.
import { test } from "node:test";
import assert from "node:assert/strict";
import { boxStats, chartNote, colorIndex, coloringFor, defaultColorBy, displayValue, isListMetric, niceTicks, parseList, planChart, type ChartData } from "../src/experiments/quickchart";

const columns = ["[run number]", "paradigm", "logos-replicate", "[step]", "count homesteads"];
/** Two paradigms, two replicates each, measured at steps 0 to 2; final counts 10, 12, 20, 24. */
function tournament(): ChartData {
  const rows: (number | string | null)[][] = [];
  const finals = [10, 12, 20, 24];
  finals.forEach((last, i) => {
    const run = i + 1;
    const paradigm = i < 2 ? "satisficing" : "q-learning";
    for (const step of [2, 0, 1]) rows.push([run, paradigm, (i % 2) + 1, step, step === 2 ? last : 5 + step]);
  });
  return { columns, rows };
}

test("a chooser's values are shown without quotes", () => {
  assert.equal(displayValue('"random-utility"'), "random-utility");
  assert.equal(displayValue("satisficing"), "satisficing");
  assert.equal(displayValue(0.1 + 0.2), "0.3");
  assert.equal(displayValue(null), "");
});

test("against a chooser, a box per value of the runs' final values", () => {
  const plan = planChart(tournament(), "count homesteads", "paradigm", null);
  assert.equal(plan.kind, "boxes");
  if (plan.kind !== "boxes") return;
  assert.deepEqual(plan.boxes.map((b) => b.label), ["satisficing", "q-learning"]);
  assert.deepEqual(plan.boxes.map((b) => b.values), [[10, 12], [20, 24]]);
  assert.equal(plan.yLabel, "count homesteads (final value)");
  assert.deepEqual(plan.coloring, { kind: "values", variable: "paradigm", values: ["satisficing", "q-learning"] });
});

test("against a number, a point per run at its final value, colored by the chooser", () => {
  const plan = planChart(tournament(), "count homesteads", "logos-replicate", "paradigm");
  assert.equal(plan.kind, "points");
  if (plan.kind !== "points") return;
  assert.deepEqual(plan.series, [
    { group: "satisficing", points: [[1, 10], [2, 12]] },
    { group: "q-learning", points: [[1, 20], [2, 24]] },
  ]);
});

test("over the steps, a line per run in step order, or one per value as a mean", () => {
  const each = planChart(tournament(), "count homesteads", "[step]", "paradigm");
  assert.equal(each.kind, "lines");
  if (each.kind !== "lines") return;
  assert.equal(each.series.length, 4);
  assert.deepEqual(each.series[0], { group: "satisficing", points: [[0, 5], [1, 6], [2, 10]] });
  assert.equal(each.yLabel, "count homesteads");
  const mean = planChart(tournament(), "count homesteads", "[step]", "paradigm", true);
  if (mean.kind !== "lines") throw new Error(mean.kind);
  assert.deepEqual(mean.series, [
    { group: "satisficing", points: [[0, 5], [1, 6], [2, 11]] },
    { group: "q-learning", points: [[0, 5], [1, 6], [2, 22]] },
  ]);
});

test("final values come from every run's last row when the rows shown stop early", () => {
  // Only run 1's rows were sent, but each run's last row was too.
  const all = tournament();
  const data: ChartData = { columns, rows: all.rows.filter((r) => r[0] === 1), finals: [4, 3, 2, 1].map((run) => all.rows.find((r) => r[0] === run && r[3] === 2)!) };
  const plan = planChart(data, "count homesteads", "paradigm", null);
  if (plan.kind !== "boxes") throw new Error(plan.kind);
  assert.deepEqual(plan.boxes.map((b) => [b.label, b.values]), [["satisficing", [12, 10]], ["q-learning", [24, 20]]]);
});

test("the chart says which runs it leaves out and when steps are thinned", () => {
  const all = tournament();
  assert.equal(chartNote(all, "[step]", 4, null), null);
  const first = { columns, rows: all.rows.filter((r) => r[0] === 1) };
  assert.equal(chartNote(first, "[step]", 4, null), "1 of 4 runs drawn: the others have no rows in these results.");
  // Final values come from every run's last row.
  assert.equal(chartNote({ ...first, finals: all.rows.filter((r) => r[3] === 2) }, "paradigm", 4, 30), null);
  assert.equal(chartNote(all, "[step]", 4, 30), "each run's steps are thinned to 30, evenly spread from its first to its last.");
});

test("a metric without numbers says so", () => {
  const data: ChartData = { columns: ["[run number]", "[step]", "label"], rows: [[1, 0, "a"], [2, 0, "b"]] };
  const plan = planChart(data, "label", "[step]", null);
  assert.equal(plan.kind, "empty");
});

test("a number with many values is colored on a scale", () => {
  const rows = Array.from({ length: 12 }, (_, i) => [i + 1, 0, i * 0.5, i]);
  const data: ChartData = { columns: ["[run number]", "[step]", "rate", "y"], rows };
  const c = coloringFor(data, "rate");
  assert.deepEqual(c, { kind: "scale", variable: "rate", min: 0, max: 5.5 });
  assert.deepEqual(colorIndex(c, "2.75"), { scale: 0.5 });
  assert.deepEqual(coloringFor(tournament(), "logos-replicate"), { kind: "values", variable: "logos-replicate", values: ["1", "2"] });
});

test("runs are colored by a chooser before a replicate number", () => {
  assert.equal(defaultColorBy(tournament(), ["logos-replicate", "paradigm"]), "paradigm");
  assert.equal(defaultColorBy(tournament(), ["logos-replicate"]), "logos-replicate");
  assert.equal(defaultColorBy(tournament(), []), null);
});

test("box statistics and ticks", () => {
  assert.deepEqual(boxStats([4, 1, 3, 2, 5]), { n: 5, min: 1, q1: 2, median: 3, q3: 4, max: 5 });
  assert.deepEqual(niceTicks(0, 1), [0, 0.25, 0.5, 0.75, 1]);
  assert.deepEqual(niceTicks(3, 97), [0, 25, 50, 75, 100].filter((v) => v >= 3 && v <= 97));
  assert.deepEqual(niceTicks(2, 2), [2]);
  assert.deepEqual(niceTicks(0.3, 0.1 + 0.2), [0.3]);
});

test("a metric that reports a list is drawn as each run's last list against its position", () => {
  const data: ChartData = {
    columns: ["[run number]", "paradigm", "[step]", "yearly"],
    rows: [
      [1, "a", 0, "[]"], [1, "a", 1, "[1 2 3]"],
      [2, "b", 0, "[]"], [2, "b", 1, "[3 4 5]"],
      [3, "b", 0, "[]"], [3, "b", 1, "[5 6]"],
    ],
  };
  assert.deepEqual(parseList("[1 2.5 -3]"), [1, 2.5, -3]);
  assert.equal(parseList("[1 [2]]"), null);
  assert.equal(parseList("12"), null);
  assert.ok(isListMetric(data, "yearly"));
  const plan = planChart(data, "yearly", "[step]", "paradigm");
  assert.equal(plan.kind, "lines");
  if (plan.kind !== "lines") return;
  assert.equal(plan.xLabel, "position in the list");
  assert.deepEqual(plan.series.map((s) => s.points), [[[0, 1], [1, 2], [2, 3]], [[0, 3], [1, 4], [2, 5]], [[0, 5], [1, 6]]]);
  const mean = planChart(data, "yearly", "paradigm", "paradigm", true);
  assert.equal(mean.kind, "lines");
  if (mean.kind !== "lines") return;
  assert.deepEqual(mean.series.find((s) => s.group === "b")?.points, [[0, 4], [1, 5], [2, 5]]);
});
