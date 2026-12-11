// File › Open Recent and Ctrl+W.
import { test } from "node:test";
import assert from "node:assert/strict";
import { recentEntries } from "../src/project/recent";
import { tabToClose } from "../src/shell/tabhistory";

test("a recent model shows its file name and the last two folders of its path", () => {
  const [a, b, c] = recentEntries([
    "C:\\Users\\someone\\Documents\\my-models\\Dust-Bowl-fixed.nlogox",
    "/home/me/Wolf Sheep.nlogox",
    "D:\\Fire.nlogox",
  ]);
  assert.deepEqual(a, { path: "C:\\Users\\someone\\Documents\\my-models\\Dust-Bowl-fixed.nlogox", name: "Dust-Bowl-fixed.nlogox", folder: "…\\Documents\\my-models" });
  assert.deepEqual(b, { path: "/home/me/Wolf Sheep.nlogox", name: "Wolf Sheep.nlogox", folder: "home/me" });
  assert.equal(c.name, "Fire.nlogox");
  assert.equal(c.folder, "D:");
});

test("Open Recent lists at most ten, newest first", () => {
  const paths = Array.from({ length: 12 }, (_, i) => `/m/${i}.nlogox`);
  const list = recentEntries(paths);
  assert.equal(list.length, 10);
  assert.equal(list[0].name, "0.nlogox");
  assert.deepEqual(recentEntries([]), []);
});

test("Ctrl+W closes the tab in front, never the model's own tab", () => {
  assert.equal(tabToClose("exp-Sweep", ["model", "exp-Sweep", "behavior"]), "exp-Sweep");
  assert.equal(tabToClose("model", ["model", "exp-Sweep"]), null);
  assert.equal(tabToClose("model", ["model"]), null);
  // A tab that has already gone isn't closed again.
  assert.equal(tabToClose("gone", ["model"]), null);
});
