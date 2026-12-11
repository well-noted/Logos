// Closing the active tab goes back to the tab active before it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { afterClose, touch } from "../src/shell/tabhistory";

test("the most recently active tab comes first", () => {
  let order: string[] = [];
  for (const id of ["model", "a", "b", "a", "c"]) order = touch(order, id);
  assert.deepEqual(order, ["c", "a", "b", "model"]);
});

test("closing the active tab goes back to the one active before it, not a neighbour", () => {
  // Opened model, a, b, c in that order, then went back to a and on to c.
  const order = ["c", "a", "b", "model"];
  const open = ["model", "a", "b", "c"];
  assert.equal(afterClose(order, "c", open), "a");
  // a, closed next, gives way to b, then b to the model.
  assert.equal(afterClose(["a", "b", "model"], "a", ["model", "a", "b"]), "b");
  assert.equal(afterClose(["b", "model"], "b", ["model", "b"]), "model");
});

test("a tab already closed, or never active, isn't chosen", () => {
  // b was active once but has since closed; d was opened in the background and never shown.
  assert.equal(afterClose(["c", "b", "a"], "c", ["model", "a", "c", "d"]), "a");
  assert.equal(afterClose(["c"], "c", ["d", "c"]), "d");
  assert.equal(afterClose([], "c", ["c"]), "model");
});
