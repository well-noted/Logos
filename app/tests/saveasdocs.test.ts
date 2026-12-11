import { test } from "node:test";
import assert from "node:assert/strict";
import { DraftStore, afterSaveAs, folderOf } from "../src/project/saveasdocs";

const tabs = [
  { id: "model", kind: "model" }, { id: "behavior", kind: "behavior" }, { id: "ecology", kind: "ecology" },
  { id: "exp-a", kind: "experiment" }, { id: "n1", kind: "notebook" },
  { id: "nls-walk", kind: "nls" }, { id: "data-dem", kind: "data" },
];

test("a Save As in the same folder keeps every tab and the active one", () => {
  const r = afterSaveAs(tabs, "behavior", "ecology", "C:\\m\\village.nlogox", "C:\\m\\Village2.nlogox");
  assert.deepEqual(r.docs.map((d) => d.id), ["model", "behavior", "ecology", "exp-a", "n1", "nls-walk", "data-dem"]);
  assert.equal(r.active, "behavior");
  assert.equal(r.side, "ecology");
});

test("a Save As to another folder keeps the tools and drops the project-bound and file-bound tabs", () => {
  // The .nls, data and notebook tabs name the original's files by full path; Save As copies none of them.
  const r = afterSaveAs(tabs, "nls-walk", "exp-a", "C:\\m\\village.nlogox", "C:\\docs\\village.nlogox");
  assert.deepEqual(r.docs.map((d) => d.id), ["model", "behavior", "ecology"]);
  assert.equal(r.active, "model");
  assert.equal(r.side, null);
});

test("folders compare across separators and case", () => {
  assert.equal(folderOf("C:\\A\\b.nlogox"), folderOf("c:/a/c.nlogox"));
  assert.equal(folderOf("b.nlogox"), "");
});

test("a draft follows the model to its new id", () => {
  const s = new DraftStore<{ rule: string }>();
  s.set(3, { rule: "q-learning" });
  s.rekey(3, 7);
  assert.equal(s.get(3), undefined);
  assert.deepEqual(s.get(7), { rule: "q-learning" });
  s.rekey(7, 7);
  assert.deepEqual(s.get(7), { rule: "q-learning" });
  s.rekey(9, 10);
  assert.equal(s.get(10), undefined);
  s.forget(7);
  assert.equal(s.get(7), undefined);
});
