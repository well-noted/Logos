// The Record button's choices and words.
import { test } from "node:test";
import assert from "node:assert/strict";
import { defaultFileName, everyTicksFor, recordAvailability, recordNote, recordPath, summaryText } from "../src/experiments/recordlogic";

test("recording needs a model, on either engine, and says what NetLogo's leaves out", () => {
  assert.equal(recordAvailability(false, null, false).enabled, false);
  const netlogo = recordAvailability(true, "netlogo", false);
  assert.equal(netlogo.enabled, true);
  assert.match(netlogo.tip, /NetLogo's view/);
  assert.match(netlogo.tip, /600 frames or 64 MiB/);
  assert.match(netlogo.tip, /overlays are drawn only on the native engine/);
  assert.match(recordAvailability(true, "netlogo", true).tip, /Stop recording/);
  assert.equal(recordAvailability(true, "native", false).enabled, true);
  assert.match(recordAvailability(true, "native", false).tip, /600 frames or 64 MiB/);
  // Under way, the button stops it, whatever the engine.
  assert.match(recordAvailability(true, "native", true).tip, /Stop recording/);
});

test("frames come at each display, or at each tick", () => {
  assert.equal(everyTicksFor("display"), null);
  assert.equal(everyTicksFor("ticks"), 1);
});

test("the file name starts from the model's", () => {
  assert.equal(defaultFileName("Fire.nlogox", "gif"), "Fire-run.gif");
  assert.equal(defaultFileName("a/b:c.nlogo", "mp4"), "a-b-c-run.mp4");
  assert.equal(defaultFileName("", "gif"), "model-run.gif");
});

test("the path ends in .gif or .mp4", () => {
  assert.equal(recordPath("C:\\x\\run", "gif"), "C:\\x\\run.gif");
  assert.equal(recordPath("run.", "mp4"), "run.mp4");
  assert.equal(recordPath("run.MP4", "gif"), "run.MP4");
  assert.equal(recordPath("run.gif", "mp4"), "run.gif");
});

test("a saved recording says what it holds, and why it stopped early", () => {
  const a = summaryText({ path: "C:\\x\\run.gif", frames: 12, width: 400, height: 300, bytes: 2097152 });
  assert.equal(a.ok, true);
  assert.equal(a.text, "Saved run.gif: 12 frames, 400×300, 2.0 MiB.");
  assert.match(summaryText({ path: "r.gif", frames: 600, bytes: 5000, truncated: "frameCap" }).text, /limit of 600 frames/);
  assert.match(summaryText({ path: "r.gif", frames: 9, bytes: 70e6, truncated: "sizeLimit" }).text, /limit of 64 MiB/);
  assert.match(summaryText({ path: "r.gif", frames: 1, bytes: 10 }).text, /1 frame,/);
});

test("errors and empty recordings are not called saved", () => {
  const e = summaryText({ path: "r.gif", frames: 3, bytes: 0, error: "disk full" });
  assert.equal(e.ok, false);
  assert.match(e.text, /disk full/);
  assert.equal(summaryText({ path: "r.gif", frames: 0, bytes: 0 }).ok, false);
});

test("the phone note repeats the tooltip only while Record is off", () => {
  assert.equal(recordNote(false, null, false), recordAvailability(false, null, false).tip);
  assert.match(recordNote(false, "native", false) ?? "", /Open a model first/);
  assert.equal(recordNote(true, "native", false), null);
  assert.equal(recordNote(true, "netlogo", false), null);
  assert.equal(recordNote(true, "native", true), null);
});
