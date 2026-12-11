// The Code tab's typing on its way to the host (codesync.ts). Apply flushes it first, so the
// code applied is the code typed, and the "Code applied" toast and the status bar agree.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createCodeSync } from "../src/editor/codesync";

const later = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** A host that answers each send after `ms`, and remembers what it got. */
function host(ms: number) {
  const got: string[] = [];
  let code = "";
  return {
    got,
    code: () => code,
    send: async (text: string) => { await later(ms); got.push(text); code = text; },
  };
}

test("typing goes after the pause, the last text only", async () => {
  const h = host(0);
  const sync = createCodeSync(h.send, 20);
  sync.typed("a");
  sync.typed("ab");
  assert.equal(sync.waiting, true);
  await later(60);
  assert.deepEqual(h.got, ["ab"]);
  assert.equal(sync.waiting, false);
});

test("Apply right after typing applies what was typed, with nothing sent after it", async () => {
  const h = host(10);
  const sync = createCodeSync(h.send, 250);
  // A Ctrl+Shift+Enter within the pause after the last key.
  sync.typed("to setup end");
  await sync.flush();
  const applied = h.code();
  assert.equal(applied, "to setup end");
  // No send of that typing is left to come after Apply and mark the code not applied.
  await later(300);
  assert.deepEqual(h.got, ["to setup end"]);
});

test("flush waits for a send already on its way", async () => {
  const h = host(40);
  const sync = createCodeSync(h.send, 5);
  sync.typed("old");
  await later(15); // the pause is over; the send is out but not answered
  assert.deepEqual(h.got, []);
  await sync.flush();
  assert.deepEqual(h.got, ["old"]);
});

test("sends reach the host in the order typed", async () => {
  const answers = [30, 0];
  const got: string[] = [];
  const sync = createCodeSync(async (t) => { await later(answers.shift() ?? 0); got.push(t); }, 0);
  sync.typed("first");
  await sync.flush();
  sync.typed("second");
  await sync.flush();
  assert.deepEqual(got, ["first", "second"]);
});

test("a failed send doesn't stop the next", async () => {
  const got: string[] = [];
  let fail = true;
  const sync = createCodeSync(async (t) => { if (fail) { fail = false; throw new Error("no"); } got.push(t); }, 0);
  sync.typed("x");
  await sync.flush();
  sync.typed("y");
  await sync.flush();
  assert.deepEqual(got, ["y"]);
});

test("cancel drops typing not yet sent", async () => {
  const h = host(0);
  const sync = createCodeSync(h.send, 10);
  sync.typed("for another model");
  sync.cancel();
  await later(30);
  await sync.flush();
  assert.deepEqual(h.got, []);
});
