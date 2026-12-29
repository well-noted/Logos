// The run table's setting columns.
import { test } from "node:test";
import assert from "node:assert/strict";
import { pickSettings, shownSettings } from "../src/experiments/runcolumns";

test("each cell is its own column's setting when runs have different settings", () => {
  const rows: { settings: [string, string][] }[] = [
    { settings: [["a", "1"], ["b", "2"], ["d", "8"]] },
    { settings: [["a", "1"], ["b", "3"], ["e", "6"]] },
    { settings: [["a", "1"], ["e", "7"]] },
  ];
  const names = shownSettings(rows);
  assert.deepEqual(names, ["b", "d", "e"]);
  assert.deepEqual(rows.map((r) => pickSettings(r, names).map(([, v]) => v)), [
    ["2", "8", ""],
    ["3", "", "6"],
    ["", "", "7"],
  ]);
});

test("with nothing differing, the first four settings are shown", () => {
  const settings: [string, string][] = [["a", "1"], ["b", "2"], ["c", "3"], ["d", "4"], ["e", "5"]];
  assert.deepEqual(shownSettings([{ settings }, { settings }]), ["a", "b", "c", "d"]);
  assert.deepEqual(shownSettings([]), []);
});
