import { test } from "node:test";
import assert from "node:assert/strict";
import {
  type NotebookEntry, defaultNotebookName, formatSize, formatWhen, isTakenError, modelBaseName, nameProblem,
  showNotebooksTab, withNotebooksTab,
} from "../src/notebook/tablogic";

const nb = (name: string, path = `analysis/${name}.ipynb`): NotebookEntry => ({ path, name, size: 12_345, modifiedMs: 0, summary: "" });
const TABS = [{ id: "interface", label: "Interface" }, { id: "info", label: "Info" }, { id: "code", label: "Code" },
  { id: "flowchart", label: "Flowchart" }, { id: "landscape", label: "3D view" }];

test("the Notebooks tab shows only when the model has a notebook", () => {
  assert.equal(showNotebooksTab([]), false);
  assert.equal(showNotebooksTab([nb("a")]), true);
  assert.deepEqual(withNotebooksTab(TABS, []).map((t) => t.id), ["interface", "info", "code", "flowchart", "landscape"]);
  const got = withNotebooksTab(TABS, [nb("a")]);
  assert.deepEqual(got.map((t) => t.label), ["Interface", "Info", "Code", "Flowchart", "3D view", "Notebooks"]);
  assert.equal(got[5]!.id, "notebooks");
});

test("sizes and times read in words", () => {
  assert.equal(formatSize(512), "512 B");
  assert.equal(formatSize(12_345), "12 KB");
  assert.equal(formatSize(1_400_000), "1.4 MB");
  const noon = new Date(2026, 10, 28, 12).getTime();
  assert.equal(formatWhen(null, noon), "");
  assert.equal(formatWhen(new Date(2026, 10, 28, 1).getTime(), noon), "today");
  assert.equal(formatWhen(new Date(2026, 10, 27, 23).getTime(), noon), "yesterday");
  assert.equal(formatWhen(new Date(2026, 10, 25, 9).getTime(), noon), "3 days ago");
  assert.equal(formatWhen(new Date(2026, 9, 5, 9).getTime(), noon), "2026-10-05");
});

test("a new notebook is named from the model and never a name already there", () => {
  assert.equal(modelBaseName("C:\\m\\Hohokam.nlogox"), "Hohokam");
  assert.equal(modelBaseName("/m/Wolf Sheep.nlogo"), "Wolf Sheep");
  assert.equal(defaultNotebookName("/m/Hohokam.nlogox", []), "Hohokam analysis");
  assert.equal(defaultNotebookName("/m/Hohokam.nlogox", [nb("hohokam ANALYSIS")]), "Hohokam analysis 2");
  assert.equal(defaultNotebookName("/m/Hohokam.nlogox", [nb("Hohokam analysis"), nb("Hohokam analysis 2")]), "Hohokam analysis 3");
});

test("names the host would refuse are caught first, and a taken name is told apart", () => {
  assert.equal(nameProblem("My notebook"), "");
  assert.equal(nameProblem("mine.ipynb"), "");
  for (const bad of ["", "  ", ".ipynb", "a/b", "a\\b", "what?", "dots."]) assert.notEqual(nameProblem(bad), "", bad);
  assert.equal(isTakenError("There is already a notebook called Mine. Pick another name."), true);
  assert.equal(isTakenError("Logos could not make the notebook in /x: denied."), false);
});
