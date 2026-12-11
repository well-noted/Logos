import { test } from "node:test";
import assert from "node:assert/strict";
import { altEscape, infoLine } from "../render.mjs";

// LaTeX in, the alt text the tool prints. The doubled backslashes are on purpose: Markdown reads a
// backslash before punctuation as an escape (`\,` is a plain comma), so the tool writes `\\,`,
// which Logos reads back as `\,` (app/tests/infolatex-roundtrip.test.ts is the other half).
const CASES = [
  [String.raw`a\,b`, String.raw`a\\,b`],
  [String.raw`a\;b`, String.raw`a\\;b`],
  [String.raw`a\!b`, String.raw`a\\!b`],
  [String.raw`\{a\}`, String.raw`\\{a\\}`],
  [String.raw`a \\ b`, String.raw`a \\\ b`],
  [String.raw`x\_1`, String.raw`x\\_1`],
  [String.raw`\mathrm{align}\,(q - p)`, String.raw`\mathrm{align}\\,(q - p)`],
  [String.raw`\alpha \propto \beta`, String.raw`\alpha \propto \beta`], // a letter after the backslash: nothing to escape
];

test("the alt text doubles a backslash only where Markdown would read an escape", () => {
  for (const [latex, alt] of CASES) assert.equal(altEscape(latex), alt, latex);
  for (const [latex, alt] of CASES) assert.equal(infoLine(latex, "file:info/e.png"), `![latex: ${alt}](file:info/e.png)`);
});

test("an img tag's alt text is HTML, not Markdown: no doubled backslashes", () => {
  const line = infoLine(String.raw`a\,b`, "file:info/e.png", { width: 100, scale: 2 });
  assert.equal(line, String.raw`<img src="file:info/e.png" alt="latex: a\,b" width="50">`);
});
