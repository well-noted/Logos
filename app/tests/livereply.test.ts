// A turn's replies as they arrive: the chat's view of `assistant-live` events.
import { test } from "node:test";
import assert from "node:assert/strict";
import { applyLive, atEnd, emptyTurn, type LivePayload } from "../src/assistant/livereply";

interface Item { role: string; text: string }
const ev = (p: Partial<LivePayload<Item>>): LivePayload<Item> => ({ model: 1, session: "s", ...p });

test("text pieces add up, and a replacement takes the place of what was shown", () => {
  let t = emptyTurn<Item>();
  t = applyLive(t, ev({ text: "Adding ", replace: false }));
  t = applyLive(t, ev({ text: "a slider", replace: false }));
  assert.equal(t.text, "Adding a slider");
  // Scrubbing a secret split between two pieces changes text already shown.
  t = applyLive(t, ev({ text: "Adding [secret KEY]", replace: true }));
  assert.equal(t.text, "Adding [secret KEY]");
  assert.deepEqual(t.items, []);
});

test("an item ends the reply that was coming, and the next step's text starts afresh", () => {
  let t = emptyTurn<Item>();
  t = applyLive(t, ev({ text: "Reading the code." }));
  t = applyLive(t, ev({ item: { role: "assistant", text: "Reading the code." } }));
  assert.equal(t.text, "");
  t = applyLive(t, ev({ text: "It has" }));
  t = applyLive(t, ev({ item: { role: "note", text: "You stopped the reply." } }));
  assert.deepEqual(t.items.map((i) => i.role), ["assistant", "note"]);
  assert.equal(t.text, "");
  // An event with neither changes nothing.
  assert.equal(applyLive(t, ev({})), t);
});

test("growing text follows the end only when the user is there", () => {
  assert.equal(atEnd({ scrollTop: 552, scrollHeight: 1000, clientHeight: 400 }), true);
  assert.equal(atEnd({ scrollTop: 100, scrollHeight: 1000, clientHeight: 400 }), false);
});
