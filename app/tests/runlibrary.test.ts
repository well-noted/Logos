// The run library: the host's entries, their order, the settings in plain words, the dates and the folder names.
import { test } from "node:test";
import assert from "node:assert/strict";
import { changedSettings, defaultName, folderName, keptWhen, lengthWords, readEntry, settingsLine, sortRuns } from "../src/landscape/runlibrary";

test("entries read the same from camelCase or snake_case", () => {
  const a = readEntry({ kind: "kept", folder: "runs/a", name: "A", created: "2026-11-13T15:42:00Z", settings: { "soil-conservation?": false }, seed: 4117, steps: 120, stale: false, hasFrames: true, hasPicture: true });
  const b = readEntry({ kind: "kept", folder: "runs/a", name: "A", created: "2026-11-13T15:42:00Z", settings: { "soil-conservation?": false }, seed: 4117, steps: 120, stale: false, has_frames: true, has_picture: true });
  assert.deepEqual(a, b);
  assert.equal(readEntry({ kind: "reference", folder: "reference/conservation" }).name, "reference/conservation");
});

test("the authors' runs first, then kept runs newest first", () => {
  const e = (kind: string, folder: string, created: string | null) => readEntry({ kind, folder, created });
  const s = sortRuns([e("kept", "runs/old", "2026-11-01T00:00:00Z"), e("reference", "reference/c", null), e("kept", "runs/new", "2026-11-13T00:00:00Z")]);
  assert.deepEqual(s.map((r) => r.folder), ["reference/c", "runs/new", "runs/old"]);
});

test("settings, dates and lengths in plain words", () => {
  const plain = (n: string) => ({ "soil-conservation?": "soil conservation", "rain-mm": "rain" }[n] ?? n);
  assert.equal(settingsLine({ "soil-conservation?": false, "rain-mm": 8 }, plain), "Rain: 8 · Soil conservation: off");
  assert.equal(settingsLine({ "soil-conservation?": 1 }, plain), "Soil conservation: on");
  assert.equal(keptWhen(null), "Made by the model's authors");
  assert.match(keptWhen("2026-11-13T15:42:00Z"), /^Kept Nov 13, 2026/);
  assert.equal(lengthWords(120, "month"), "120 months");
  assert.equal(lengthWords(1, "step"), "1 step");
});

test("folder names are safe on every system", () => {
  assert.equal(folderName("My run, no conservation"), "my-run-no-conservation");
  assert.equal(folderName("Année sèche: 1934!"), "annee-seche-1934");
  assert.equal(folderName("CON"), "con-run");
  assert.equal(folderName("   "), "run");
  assert.equal(folderName("x".repeat(80)).length, 48);
  assert.match(defaultName(null, new Date("2026-11-13T15:42:00Z")), /^My run, Nov 13/);
  assert.equal(defaultName("no conservation", new Date()), "My run, no conservation");
});

test("a run's card lists only the settings it changed from the model's own", () => {
  const defaults = { "end-with-period?": false, "soil-conservation?": false, "rain-scale": 1, "policy-years": "whole run" };
  assert.deepEqual(changedSettings({ "end-with-period?": true, "soil-conservation?": false, "rain-scale": 1, "policy-years": "whole run" }, defaults), ["end-with-period?"]);
  assert.deepEqual(changedSettings({ "soil-conservation?": 0, "rain-scale": "1", "policy-years": "\"whole run\"" }, defaults), []);
  assert.deepEqual(changedSettings({ "new-slider": 3 }, defaults), ["new-slider"]);
});
