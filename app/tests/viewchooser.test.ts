// The first-run card "How should the data panel look?": the two option cards select, the keyboard
// moves between them, and the "Use" buttons still record the choice. The app has no DOM test
// environment, so the logic is run directly and the components are checked by their source.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { arrowTarget, primaryUseButton } from "../src/datastep/viewoptionslogic";

const read = (f: string) => readFileSync(new URL(`../src/datastep/${f}`, import.meta.url), "utf8");
const chooser = read("ViewChooser.tsx");
const options = read("ViewOptions.tsx");

test("arrow keys move within the two cards and wrap; other keys do nothing", () => {
  assert.equal(arrowTarget(0, 2, "ArrowRight"), 1);
  assert.equal(arrowTarget(1, 2, "ArrowRight"), 0);
  assert.equal(arrowTarget(0, 2, "ArrowLeft"), 1);
  assert.equal(arrowTarget(1, 2, "ArrowUp"), 0);
  assert.equal(arrowTarget(0, 2, "ArrowDown"), 1);
  assert.equal(arrowTarget(0, 2, "Tab"), null);
  assert.equal(arrowTarget(0, 2, "Enter"), null);
});

test("the primary Use button follows the selected card", () => {
  assert.equal(primaryUseButton("eras"), "era");
  assert.equal(primaryUseButton("sources"), "source");
});

test("the chooser's cards can be selected, and the Use buttons still answer", () => {
  assert.match(chooser, /<ViewOptions value=\{selected\} onPick=\{setSelected\}/);
  assert.match(chooser, /answerChooser\("era"\)/);
  assert.match(chooser, /answerChooser\("source"\)/);
  assert.match(chooser, /answerChooser\("not-now"\)/);
  // The selection is only on screen: nothing is stored when a card is pressed.
  assert.doesNotMatch(chooser, /onPick=\{[^}]*(setView|saveSettings)/);
});

test("a card is a radio button with a name, a description, a roving tab stop and a click that picks it", () => {
  assert.match(options, /role="radio"/);
  assert.match(options, /aria-checked=\{on\}/);
  assert.match(options, /aria-labelledby=\{`\$\{name\}-\$\{c\.v\}-title`\}/);
  assert.match(options, /aria-describedby=\{`\$\{name\}-\$\{c\.v\}-text`\}/);
  assert.match(options, /tabIndex=\{on \? 0 : -1\}/);
  assert.match(options, /onClick=\{\(\) => onPick\(c\.v\)\}/);
  const ids = [...options.matchAll(/id=\{`\$\{name\}-\$\{c\.v\}-(title|text)`\}/g)].map((m) => m[1]);
  assert.deepEqual(ids.sort(), ["text", "title"]);
});

test("a focused card is outlined", () => {
  assert.match(read("datastep.css"), /\.ds-opt:not\(\.static\):focus-visible/);
});
