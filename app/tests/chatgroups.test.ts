// Which model a chat is about, when several models share a folder.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chatModel, fileOf, groupChats, otherModelNote } from "../src/assistant/chatgroups";

const list = [
  { id: "c3", title: "Add a slider", updated: "2026-10-29", turns: 1, modelFile: "Agent-Test.nlogox" },
  { id: "c2", title: "Looking at this chart", updated: "2026-10-28", turns: 6, modelFile: "Dust-Bowl.nlogox" },
  { id: "c1", title: "Please fill out this flowchart", updated: "2026-10-27", turns: 2 },
  { id: "c0", title: "Policies", updated: "2026-10-26", turns: 3, modelFile: "Dust-Bowl-fixed.nlogox" },
];

test("the open model's chats come first, the folder's others apart", () => {
  const { mine, others } = groupChats(list, fileOf("C:\\Users\\t\\my-models\\Dust-Bowl-fixed.nlogox"));
  assert.deepEqual(mine.map((s) => s.id), ["c0"]);
  assert.deepEqual(others.map((s) => s.id), ["c3", "c2", "c1"]);
  assert.equal(fileOf("/home/t/models/Fishery.nlogox"), "Fishery.nlogox");
});

test("a chat about another model says so; an empty one or this model's doesn't", () => {
  const file = "Dust-Bowl-fixed.nlogox";
  assert.equal(otherModelNote(chatModel({ id: "c2" }, list), file, true),
    "This chat was about Dust-Bowl.nlogox. What you send now is about Dust-Bowl-fixed.nlogox.");
  assert.match(otherModelNote(chatModel({ id: "c1" }, list), file, true) ?? "", /didn't record which model/);
  assert.equal(otherModelNote(chatModel({ id: "c0" }, list), file, true), null);
  assert.equal(otherModelNote(null, file, false), null);
  // What the chat records wins over the list.
  assert.equal(chatModel({ id: "c2", modelFile: file }, list), file);
});
