// After a one-at-a-time or grid experiment: the runs a setting needs and the next design.
import { test } from "node:test";
import assert from "node:assert/strict";
import { finalsByCombination, oatOrGrid, planNext, replicatesNeeded, settlesAt } from "../src/experiments/nextstep";

test("the coefficient of variation settles by the rule", () => {
  // Constant values: the CV is 0 from the second run on.
  assert.equal(settlesAt([5, 5, 5, 5]), 2);
  // A late outlier keeps it from settling until the end.
  assert.equal(settlesAt([10, 10.1, 9.9, 10, 10.05, 30]), 6);
  assert.equal(settlesAt([1, 2]), null);
  assert.equal(settlesAt([0, 0, 0]), null);
});

test("the runs needed are the most any combination needs", () => {
  const r = replicatesNeeded([[5, 5, 5, 5], [10, 10.1, 9.9, 10, 10.05, 30]]);
  assert.deepEqual(r, { runs: 6, settled: false, had: 6 });
  assert.deepEqual(replicatesNeeded([[5, 5, 5]]), { runs: 2, settled: true, had: 3 });
  assert.deepEqual(replicatesNeeded([[1, 2]]), { runs: 10, settled: false, had: 2 });
});

test("an OAT or grid is one or two numbers with several values, replicates aside", () => {
  const swept = [
    { name: "rate", values: ["0.1", "0.2", "0.3"] },
    { name: "logos-replicate", values: ["1", "2", "3", "4"] },
    { name: "paradigm", values: ['"a"', '"b"', '"c"'] },
  ];
  assert.deepEqual(oatOrGrid(swept), [{ name: "rate", min: 0.1, max: 0.3 }]);
  assert.equal(oatOrGrid([{ name: "logos-replicate", values: ["1", "2", "3"] }]), null);
  const three = ["a", "b", "c"].map((name) => ({ name, values: ["1", "2", "3"] }));
  assert.equal(oatOrGrid(three), null);
});

test("the next design counts its rows, repetitions and runs", () => {
  // Sobol, 2 variables: 64 × 4 rows; 12 runs a setting with 4 replicate values is 3 repetitions.
  assert.deepEqual(planNext("sobol", 2, 12, 4, 1), { method: "sobol", samples: 64, rows: 256, repetitions: 3, runs: 3072 });
  // Morris, 1 variable: 20 × 2 rows, 5 repetitions, crossed with 3 paradigms.
  assert.deepEqual(planNext("morris", 1, 5, 1, 3), { method: "morris", samples: 20, rows: 40, repetitions: 5, runs: 600 });
});

test("final values are grouped by the swept variables that aren't replicates", () => {
  const columns = ["[run number]", "rate", "logos-replicate", "[step]", "y"];
  const finals = [[2, 0.1, 2, 10, 4], [1, 0.1, 1, 10, 3], [3, 0.2, 1, 10, 7], [4, 0.2, 2, 10, null]];
  assert.deepEqual(finalsByCombination(columns, finals, "y", ["rate", "logos-replicate"]), [[3, 4], [7]]);
});
