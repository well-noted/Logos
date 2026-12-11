import { test } from "node:test";
import assert from "node:assert/strict";
import "../src/info/katex";
import { latexOf, typesetLatex } from "../src/info/latex";
import { renderInfo } from "../src/info/markdown";

const none = () => false;
const PINK = String.raw`S(f) \propto 1/f^{\alpha}`;
const line = (latex: string, src = "file:info/eq.png") => `![latex: ${latex}](${src})`;

test("alt text that starts with latex: is an equation", () => {
  assert.equal(latexOf("latex: a^2"), "a^2");
  assert.equal(latexOf("  LaTeX:   a^2  "), "a^2");
  assert.equal(latexOf("a picture of latex: a^2"), null);
  assert.equal(latexOf("latex:"), null);
  assert.equal(latexOf(""), null);
});

test("an equation is typeset in place, with no picture to load", () => {
  const html = renderInfo(`Inline ${line(PINK)} in a sentence.`, none);
  assert.match(html, /<span class="info-latex"[^>]*><span class="katex">/);
  assert.doesNotMatch(html, /<img/);
  assert.doesNotMatch(html, /katex-display/); // inline, not display
});

test("the alt text reads back as the LaTeX: brackets and escaped backslashes", () => {
  const latex = String.raw`a \{b\} \\ c_{[1]} \propto \alpha`;
  // What tools/latex-png writes: a bracket, and a backslash before punctuation, get a backslash.
  const alt = latex.replace(/\\(?=[!-/:-@[-`{-~])|[[\]]/g, (c) => "\\" + c);
  assert.notEqual(alt, latex);
  const html = renderInfo(line(alt), none);
  assert.match(html, /info-latex/);
  const direct = typesetLatex(latex, true)!;
  assert.ok(direct.length > 100);
  assert.ok(html.includes(direct), "typesetting the alt text gives what typesetting the LaTeX gives");
});

test("an equation alone in its paragraph is display style", () => {
  const html = renderInfo(`Before.\n\n${line(PINK)}\n\nAfter.`, none);
  assert.match(html, /<div class="info-latex-block"><span class="info-latex"[^>]*><span class="katex-display">/);
});

test("an img tag with latex: alt text is an equation too, display when alone in its block", () => {
  const inline = renderInfo(`See <img src="file:info/eq.png" alt="latex: x^2"> here.`, none);
  assert.match(inline, /info-latex/);
  assert.doesNotMatch(inline, /katex-display/);
  const block = renderInfo(`<img src="file:info/eq.png" alt="latex: x^2" width="100">`, none);
  assert.match(block, /katex-display/);
});

test("LaTeX KaTeX can't typeset falls back to the picture", () => {
  const html = renderInfo(line(String.raw`\frac{a`), none);
  assert.doesNotMatch(html, /class="info-latex"/);
  assert.match(html, /<img data-info-src="file:info\/eq.png" alt="latex: \\frac\{a">/);
  assert.match(renderInfo(line(String.raw`\nosuchmacro{x}`), none), /<img data-info-src=/);
  assert.equal(typesetLatex(String.raw`\frac{a`, false), null);
});

test("LaTeX can't smuggle in a link, a picture, HTML, or a runaway macro", () => {
  for (const evil of [
    String.raw`\href{javascript:alert(1)}{x}`,
    String.raw`\includegraphics{https://example.org/x.png}`,
    String.raw`\url{https://example.org}`,
    String.raw`\htmlClass{a}{x}`,
  ]) {
    const html = renderInfo(line(evil), none);
    assert.doesNotMatch(html, /<a |href=|<img|<script|<iframe|class="a"/, evil);
  }
  // A macro that expands without end is stopped, and the picture shows instead.
  assert.match(renderInfo(line(String.raw`\def\a{\a\a}\a`), none), /<img data-info-src=/);
  assert.match(renderInfo(line("a < b & c > d"), none), /info-latex/);
});

test("ordinary images stay images", () => {
  assert.match(renderInfo("![Dust](file:storm.png)", none), /<img data-info-src="file:storm.png" alt="Dust">/);
});
