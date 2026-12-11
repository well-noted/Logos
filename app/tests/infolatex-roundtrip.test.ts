import { test } from "node:test";
import assert from "node:assert/strict";
import "../src/info/katex";
import { typesetLatex } from "../src/info/latex";
import { renderInfo } from "../src/info/markdown";

// The tool's escape (tools/latex-png/render.mjs altEscape): a bracket, and a backslash before
// punctuation, get a backslash in front, because Markdown reads `\,` as a plain comma. Logos undoes
// exactly that, so the LaTeX comes out as it went in. tools/latex-png/tests/alt-text.test.mjs holds
// the tool's side, with the same cases.
const altEscape = (latex: string) => latex.trim().replace(/\s*\n\s*/g, " ").replace(/\\(?=[!-/:-@[-`{-~])|[[\]]/g, (c) => "\\" + c);

const LATEX = [
  String.raw`a\,b`,
  String.raw`a\;b`,
  String.raw`a\!b`,
  String.raw`\{a\}`,
  String.raw`a \\ b`,
  String.raw`x\_1`,
  String.raw`\mathrm{align}\,(q - p)`,
  String.raw`x_{[1]} \alpha`,
  String.raw`\left[ a \right]`,
];

const titleOf = (html: string) => /<span class="info-latex" title="([^"]*)"/.exec(html)?.[1];

test("LaTeX in, the printed line, the alt text Logos reads, the same LaTeX out", () => {
  const escaped = (s: string) => s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
  for (const latex of LATEX) {
    const line = `![latex: ${altEscape(latex)}](file:info/e.png)`;
    for (const html of [renderInfo(line, () => false), renderInfo(`See ${line} here.`, () => false)]) {
      assert.equal(titleOf(html), escaped(latex), `the alt text of ${line}`);
      assert.ok(html.includes(typesetLatex(latex, html.includes("katex-display"))!), latex);
    }
  }
});

test("the same LaTeX in an img tag's alt text is read as written, with no escapes", () => {
  for (const latex of LATEX) {
    const html = renderInfo(`<img src="file:info/e.png" alt="latex: ${latex.replace(/"/g, "&quot;")}" width="50">`, () => false);
    assert.ok(html.includes(typesetLatex(latex, true)!), latex);
  }
});
