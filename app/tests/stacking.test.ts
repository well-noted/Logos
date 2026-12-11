// What draws over what: the window's own layers (styles.css) above a code editor's contents.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync("src/styles.css", "utf8");

function zIndex(selector: string): number {
  const rule = css.split("\n").find((l) => l.startsWith(`${selector} {`));
  assert.ok(rule, `${selector} has a rule`);
  return Number(/z-index:\s*(\d+)/.exec(rule!)?.[1]);
}

test("a code editor's panels and messages stay under the palette and dialogs", () => {
  // CodeMirror's own z-indexes (up to 500 for tooltips) count only inside the editor once it
  // is a stacking context of its own; without isolation, the language server's "NetLogo was not
  // found" message
  // can draw over the command palette.
  assert.match(css, /^\.cm-editor \{ isolation: isolate; \}$/m);
  for (const layer of [".overlay", ".dialog-backdrop", ".context-menu"]) assert.ok(zIndex(layer) > 0, layer);
});
