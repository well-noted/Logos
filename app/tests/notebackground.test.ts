// A note widget's background (ARGB, one for each theme) is drawn behind plain and Markdown notes.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { noteBackground } from "../src/interface/background";

const iface = readFileSync(new URL("../src/interface/tab.tsx", import.meta.url), "utf8");

test("a note's background follows the theme and keeps its alpha", () => {
  const d = { backgroundLight: 0xffff8000 | 0, backgroundDark: 0x80102030 | 0 };
  assert.equal(noteBackground(d, false), "rgba(255,128,0,1)");
  assert.equal(noteBackground(d, true), `rgba(16,32,48,${128 / 255})`);
});

test("alpha 0 and a missing background paint nothing", () => {
  for (const c of [0, 0x00ffffff, null, undefined]) {
    assert.equal(noteBackground({ backgroundLight: c, backgroundDark: c }, false), undefined);
    assert.equal(noteBackground({ backgroundLight: c, backgroundDark: c }, true), undefined);
  }
});

test("plain and Markdown notes both draw it", () => {
  assert.equal(iface.match(/style=\{(noteStyle\}|\{ \.\.\.noteStyle,)/g)?.length, 2);
});
