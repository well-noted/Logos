import { test } from "node:test";
import assert from "node:assert/strict";
import { startScreenEngine } from "../src/engine/enginelabel";
import type { EngineStatus } from "../src/ipc";

const st = (state: EngineStatus["state"], error?: string): EngineStatus => ({ state, installs: [], error });

test("native chosen with a stale NetLogo failure or no NetLogo asks for one restart", () => {
  assert.deepEqual(startScreenEngine("native", st("failed", "The bridge jar wasn't found.")), { native: true, ready: false, restart: true });
  assert.equal(startScreenEngine("native", st("notFound")).restart, true);
});

test("native chosen and ready, or failing on its own, needs no restart", () => {
  assert.deepEqual(startScreenEngine("native", st("ready")), { native: true, ready: true, restart: false });
  assert.equal(startScreenEngine("native", st("failed", "The native engine didn't start: x")).restart, false);
  assert.equal(startScreenEngine("native", st("starting")).restart, false);
});

test("with NetLogo chosen nothing changes", () => {
  for (const chosen of [undefined, "netlogo"]) {
    assert.deepEqual(startScreenEngine(chosen, st("failed", "x")), { native: false, ready: false, restart: false });
    assert.deepEqual(startScreenEngine(chosen, st("notFound")), { native: false, ready: false, restart: false });
  }
});
