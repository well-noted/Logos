// The Files pane's folder tree: what a click opens, the rows shown, and the keys.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  type FolderEntry, type FolderListing, actionFor, cutNote, folderOf, fullPath, mediaSrc, rowLabel, treeKey, visibleRows,
} from "../src/project/foldertree";

const f = (path: string, isDir = false, size = 10): FolderEntry => ({ name: path.split("/").pop()!, path, isDir, size, modifiedMs: null });
const listing = (path: string, entries: FolderEntry[], truncated = false): FolderListing => ({ path, entries, truncated });

test("a file opens by its kind", () => {
  assert.equal(actionFor("a-analysis.ipynb"), "notebook");
  for (const n of ["x.csv", "X.TOML", "r.md", "b.nls", "t.txt", "p.py", "j.json"]) assert.equal(actionFor(n), "text", n);
  for (const n of ["a.png", "a.JPG", "a.gif", "a.svg"]) assert.equal(actionFor(n), "image", n);
  assert.equal(actionFor("clip.mp4"), "video");
  for (const n of ["data.zip", "model.exe", "noext", ".gitignore", "a.tif"]) assert.equal(actionFor(n), "reveal", n);
});

const L = new Map<string, FolderListing>([
  ["", listing("", [f("analysis", true), f("data", true), f("README.md")])],
  ["analysis", listing("analysis", [f("analysis/a.ipynb"), f("analysis/figs", true)])],
  ["data", listing("data", [f("data/x.csv")])],
]);

test("folders start closed, and an open one shows its entries below it", () => {
  const closed = visibleRows(L, new Set());
  assert.deepEqual(closed.map((r) => r.entry.name), ["analysis", "data", "README.md"]);
  assert.ok(closed.every((r) => r.level === 1 && !r.expanded));
  const open = visibleRows(L, new Set(["analysis"]));
  assert.deepEqual(open.map((r) => `${r.level}:${r.entry.name}`), ["1:analysis", "2:a.ipynb", "2:figs", "1:data", "1:README.md"]);
  assert.equal(open[0].expanded, true);
});

test("a folder opened before its listing came is loading, and shows nothing under it yet", () => {
  const rows = visibleRows(L, new Set(["analysis", "analysis/figs"]));
  const figs = rows.find((r) => r.entry.name === "figs")!;
  assert.equal(figs.expanded, true);
  assert.equal(figs.loading, true);
  assert.equal(rows.length, 5);
  assert.equal(visibleRows(new Map(), new Set()).length, 0);
});

test("a listing that was cut says so after its last entry", () => {
  const cut = new Map(L);
  cut.set("data", listing("data", [f("data/x.csv")], true));
  const rows = visibleRows(cut, new Set(["data"]));
  assert.equal(rows.find((r) => r.entry.name === "x.csv")!.cutAfter, true);
  assert.equal(rows.find((r) => r.entry.name === "data")!.cutAfter, false);
});

test("the arrow keys move, open and close as the ARIA tree pattern says", () => {
  const rows = visibleRows(L, new Set(["analysis"]));
  // rows: analysis(0, open) a.ipynb(1) figs(2) data(3, closed) README.md(4)
  assert.deepEqual(treeKey(rows, 0, "ArrowDown"), { focus: 1 });
  assert.deepEqual(treeKey(rows, 4, "ArrowDown"), { focus: 4 });
  assert.deepEqual(treeKey(rows, 0, "ArrowUp"), { focus: 0 });
  assert.deepEqual(treeKey(rows, 2, "Home"), { focus: 0 });
  assert.deepEqual(treeKey(rows, 2, "End"), { focus: 4 });
  assert.deepEqual(treeKey(rows, 3, "ArrowRight"), { focus: 3, toggle: true });
  assert.deepEqual(treeKey(rows, 0, "ArrowRight"), { focus: 1 });
  assert.deepEqual(treeKey(rows, 1, "ArrowRight"), { focus: 1 });
  assert.deepEqual(treeKey(rows, 0, "ArrowLeft"), { focus: 0, toggle: false });
  assert.deepEqual(treeKey(rows, 2, "ArrowLeft"), { focus: 0 });
  assert.deepEqual(treeKey(rows, 3, "ArrowLeft"), { focus: 3 });
  assert.deepEqual(treeKey(rows, 4, "Enter"), { focus: 4, activate: true });
  assert.deepEqual(treeKey(rows, 3, " "), { focus: 3, activate: true });
  assert.deepEqual(treeKey([], 0, "ArrowDown"), { focus: 0 });
});

test("a screen reader hears a folder's state and a file's name", () => {
  const rows = visibleRows(L, new Set(["analysis"]));
  assert.equal(rowLabel(rows[0]), "analysis, folder, open");
  assert.equal(rowLabel(rows[3]), "data, folder, closed");
  assert.equal(rowLabel(rows[4]), "README.md");
});

test("paths, media addresses and the cut note", () => {
  assert.equal(mediaSrc("info/my clip.mp4"), "file:info/my%20clip.mp4");
  assert.equal(folderOf("C:\\m\\Model.nlogox"), "C:\\m");
  assert.equal(folderOf("/home/u/m.nlogox"), "/home/u");
  assert.equal(fullPath("C:\\m\\Model.nlogox", "data/x.csv"), "C:\\m\\data\\x.csv");
  assert.equal(fullPath("/home/u/m.nlogox", "data/x.csv"), "/home/u/data/x.csv");
  assert.equal(cutNote(5 * 1024 * 1024, 200 * 1024), "Showing the first 200 KB of 5.0 MB. The rest is in the file.");
});
