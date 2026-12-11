// The Info tab's live preview rules (infopreview.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  INFO_VIEWS, infoViewOf, previewDelay, syncedTop, shouldRefresh,
  isLeaveKey, showsEditor, showsPreview, syncsScroll,
} from "../src/info/preview";

test("INFO_VIEWS order", () => {
  assert.deepEqual([...INFO_VIEWS], ["editor", "split", "preview"]);
});

test("infoViewOf accepts known values and falls back to split", () => {
  for (const v of INFO_VIEWS) assert.equal(infoViewOf(v), v);
  for (const v of [undefined, null, "", "Split", 1, {}, "preview "]) {
    assert.equal(infoViewOf(v), "split");
  }
});

test("pane visibility per view", () => {
  assert.deepEqual([showsEditor("editor"), showsPreview("editor")], [true, false]);
  assert.deepEqual([showsEditor("split"), showsPreview("split")], [true, true]);
  assert.deepEqual([showsEditor("preview"), showsPreview("preview")], [false, true]);
  assert.equal(syncsScroll("split"), true);
  assert.equal(syncsScroll("editor"), false);
  assert.equal(syncsScroll("preview"), false);
});

test("previewDelay grows and caps", () => {
  assert.equal(previewDelay(0), 150);
  assert.equal(previewDelay(999), 150);
  assert.equal(previewDelay(1000), 151);
  assert.equal(previewDelay(100_000), 250);
  assert.equal(previewDelay(450_000), 600);
  assert.equal(previewDelay(10_000_000), 600);
});

test("previewDelay tolerates bad input", () => {
  assert.equal(previewDelay(-5), 150);
  assert.equal(previewDelay(NaN), 150);
  assert.equal(previewDelay(Infinity), 150);
});

test("syncedTop is proportional and clamped", () => {
  assert.equal(syncedTop(0, 100, 400), 0);
  assert.equal(syncedTop(50, 100, 400), 200);
  assert.equal(syncedTop(100, 100, 400), 400);
  assert.equal(syncedTop(150, 100, 400), 400);
  assert.equal(syncedTop(-10, 100, 400), 0);
  assert.equal(syncedTop(1, 3, 10), 3);
});

test("syncedTop guards zero and non-finite ranges", () => {
  assert.equal(syncedTop(10, 0, 400), 0);
  assert.equal(syncedTop(10, 100, 0), 0);
  assert.equal(syncedTop(10, -1, 400), 0);
  assert.equal(syncedTop(NaN, 100, 400), 0);
  assert.equal(syncedTop(10, Infinity, 400), 0);
});

test("shouldRefresh waits for composition and skips unchanged text", () => {
  assert.equal(shouldRefresh(true, "a", "ab"), false);
  assert.equal(shouldRefresh(false, "a", "ab"), true);
  assert.equal(shouldRefresh(false, "ab", "ab"), false);
  assert.equal(shouldRefresh(false, "", ""), false);
});

test("isLeaveKey ignores Escape during IME composition", () => {
  assert.equal(isLeaveKey("Escape", false), true);
  assert.equal(isLeaveKey("Escape", true), false);
  assert.equal(isLeaveKey("Escape", false, 229), false);
  assert.equal(isLeaveKey("Enter", false), false);
});

