import test from "node:test";
import assert from "node:assert/strict";
import { broughtElevation } from "../src/datastep/landlogic";

test("a finished job brought elevation only when it ended well with an import result", () => {
  assert.equal(broughtElevation({ ok: true, result: { files: 1 } }), true);
  assert.equal(broughtElevation({ ok: true }), false, "rain alone has no elevation result");
  assert.equal(broughtElevation({ ok: false, result: {} }), true, "rain failed after the elevation arrived");
  assert.equal(broughtElevation({ ok: false, cancelled: true, result: {} }), true, "rain was cancelled after the elevation arrived");
  assert.equal(broughtElevation({ ok: false, cancelled: true }), false, "an elevation that was cancelled brought nothing");
});
