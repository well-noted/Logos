import { test } from "node:test";
import assert from "node:assert/strict";
import "../src/info/katex";
import { renderNotebookMarkdown, takeMath } from "../src/notebook/math";

const count = (html: string, cls: string) => html.split(cls).length - 1;
const katexCount = (html: string) => count(html, 'class="katex"');

test("inline and display math from the shipped notebooks are typeset", () => {
  const md = [
    "The rate is $x$ and the cap $Q_{\\max}$.",
    "",
    "$$x = \\mathrm{WF}\\cdot \\mathrm{EF}\\cdot \\mathrm{SF}$$",
    "",
    "$$Q(d) = Q_{\\max}\\left(1 - e^{-(d/s)^{2}}\\right)$$",
  ].join("\n");
  const html = renderNotebookMarkdown(md);
  assert.equal(katexCount(html), 4);
  assert.equal(count(html, "katex-display"), 2);
  assert.equal(count(html, 'class="info-latex-block"'), 2, "a display equation alone is a block");
  assert.ok(!html.includes("$"), html);
  assert.ok(!html.includes("LOGOSMATH"));
});

test("commands: mathrm, cdot, left/right, qquad, prime, sub and superscripts", () => {
  for (const tex of [
    "\\mathrm{WF}", "a\\cdot b", "\\left(1 - e^{-x}\\right)", "a\\qquad b", "f^{\\prime}(x)", "f'(x)",
    "x_i^2", "x_{i,j}^{n+1}", "\\frac{a}{b}", "\\sum_{i=1}^{n} x_i", "\\alpha + \\beta", "\\sqrt{x}", "\\max", "\\propto",
  ]) {
    const html = renderNotebookMarkdown(`before $${tex}$ after`);
    assert.equal(katexCount(html), 1, tex);
    assert.ok(!html.includes("nb-math-raw"), tex);
  }
});

test("math is kept out of the Markdown: underscores and stars are not emphasis", () => {
  const html = renderNotebookMarkdown("A $a_1 * b_2$ and $c_3$ and *emphasis*.");
  assert.equal(katexCount(html), 2);
  assert.ok(html.includes("<em>emphasis</em>"));
  assert.ok(!html.includes("<em>1 "), html);
});

test("a dollar sign in prose is not math", () => {
  for (const prose of ["It costs $5.", "Costs $5 and $6 each.", "Pay $ 5 or $ 6.", "A lone $ sign.", "Price: $5, tip $1"]) {
    const html = renderNotebookMarkdown(prose);
    assert.equal(katexCount(html), 0, prose);
    assert.ok(html.includes("$"), prose);
  }
  assert.equal(takeMath("costs $5 and $6").spans.length, 0);
  // An escaped dollar sign and a math span next to prose with a price.
  const html = renderNotebookMarkdown("Cost \\$5 for $x$.");
  assert.equal(katexCount(html), 1);
  assert.ok(html.includes("5"));
});

test("code is left alone", () => {
  const md = "Use `$x$` in code.\n\n```python\nprice = '$a$'\n```\n\nAnd $y$.";
  const html = renderNotebookMarkdown(md);
  assert.equal(katexCount(html), 1);
  assert.ok(html.includes("$x$") && html.includes("$a$"));
});

test("an inline span does not run across a blank line, a display one may run across lines", () => {
  assert.equal(takeMath("a $b\n\nc$ d").spans.length, 0);
  const t = takeMath("$$\nx = 1\n+ 2\n$$");
  assert.equal(t.spans.length, 1);
  assert.equal(t.spans[0]!.latex, "x = 1\n+ 2");
  assert.equal(t.spans[0]!.display, true);
});

test("LaTeX KaTeX cannot read is shown as written, not lost", () => {
  const html = renderNotebookMarkdown("Broken $\\notacommand{x}$ here.");
  assert.equal(katexCount(html), 0);
  assert.ok(html.includes("nb-math-raw") && html.includes("\\notacommand"), html);
});

test("a cell without math renders as before", () => {
  const md = "# Title\n\nPlain **text** with a list:\n\n- one\n- two";
  assert.equal(renderNotebookMarkdown(md, (s) => `<x>${s}</x>`), `<x>${md}</x>`);
});
