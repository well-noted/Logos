// The Interface tab's background (interfacebg.ts): a model's own color is a comment line in its
// code, the Settings default is the fallback, and low contrast is reported, never corrected.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  backgroundProblems, backgroundWarning, effectiveBackground, normalizeColor, parseBackground, stripBackground, textOn,
} from "../src/interface/background";
import { BUILT_IN } from "../src/themes";

const light = BUILT_IN.find((t) => t.id === "light")!.tokens;
const dark = BUILT_IN.find((t) => t.id === "dark")!.tokens;

test("a model's background is the first valid comment line, as logos_project::background reads it", () => {
  assert.equal(parseBackground("to go\nend\n"), null);
  assert.equal(parseBackground("; @logos:background #FFEEDD\nto go\nend\n"), "#ffeedd");
  assert.equal(parseBackground(";; @logos:background   #102030  \r\n"), "#102030");
  assert.equal(parseBackground("; @logos:background red\n; @logos:background #abc\n; @logos:background #0a0b0c\n"), "#0a0b0c");
  assert.equal(parseBackground("; @logos:backgrounds #000000\n"), null);
  assert.equal(parseBackground("to go ; @logos:background #000000\nend\n"), null);
});

test("stripping takes the lines out and leaves other code alone", () => {
  const code = "; a comment\nto go\n  tick ; @logos:background #000000\nend\n";
  assert.equal(stripBackground(code), code);
  assert.equal(stripBackground("to go\nend\n\n; @logos:background #123456\n"), "to go\nend\n\n");
  assert.equal(stripBackground("; @logos:background nope\nx\n"), "x\n");
});

test("the model's color wins over the default, which wins over the theme's own", () => {
  const code = "to go\nend\n; @logos:background #223344\n";
  assert.deepEqual(effectiveBackground(code, "#ffffff"), { color: "#223344", source: "model" });
  assert.deepEqual(effectiveBackground("to go\nend\n", "#FFFFFF"), { color: "#ffffff", source: "default" });
  assert.deepEqual(effectiveBackground("to go\nend\n", undefined), { color: null, source: "theme" });
  // A setting that isn't a color is no setting.
  assert.deepEqual(effectiveBackground("", "blue"), { color: null, source: "theme" });
  assert.deepEqual(effectiveBackground("", null), { color: null, source: "theme" });
  assert.equal(normalizeColor(" #ABCDEF "), "#abcdef");
  assert.equal(normalizeColor("#abc"), null);
});

test("contrast is checked against the theme's note text, widget borders and focus marks", () => {
  // The theme's own panel color reads well in both themes.
  assert.deepEqual(backgroundProblems("#ffffff", light), []);
  assert.deepEqual(backgroundProblems("#28292d", dark), []);
  assert.equal(backgroundWarning([]), null);
  // A mid-gray: the dark note text, the borders and the focus marks all fail.
  const bad = backgroundProblems("#7a7a75", light);
  assert.deepEqual(bad.map((p) => p.what), ["Note text", "Widget borders", "Selection marks in Edit mode"]);
  assert.ok(bad.every((p) => p.ratio < p.needed));
  const said = backgroundWarning(bad)!;
  assert.match(said, /note text \(\d+(\.\d+)?:1, needs 4\.5:1\)/);
  // No choice, nothing to check.
  assert.deepEqual(backgroundProblems(null, light), []);
});

test("plain text on the phone takes the color that reads better", () => {
  assert.equal(textOn("#ffffff"), "#111111");
  assert.equal(textOn("#000000"), "#f5f5f5");
  assert.equal(textOn("#1a3a5a"), "#f5f5f5");
  assert.equal(textOn("#ffeedd"), "#111111");
});

test("@interface-background is the neutral spelling; @logos:background is still read", () => {
  assert.equal(parseBackground("; @interface-background #FFEEDD\nto go\nend\n"), "#ffeedd");
  assert.equal(parseBackground(";; @interface-background   #102030  \r\n"), "#102030");
  assert.equal(parseBackground("; @interface-backgrounds #000000\n"), null);
  assert.equal(parseBackground("to go ; @interface-background #000000\nend\n"), null);
  assert.equal(stripBackground("to go\nend\n\n; @interface-background #123456\n"), "to go\nend\n\n");
});
