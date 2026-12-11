import { test } from "node:test";
import assert from "node:assert/strict";
import { jumpScrollTop, scrollPaneTo, takeContents } from "../src/info/jump";
import { renderInfo } from "../src/info/markdown";

const none = () => false;
const j = (n: number) => Array.from({ length: n }, (_, i) => `<!--jump: Part ${i + 1} | #Part ${i + 1}-->`).join("\n");

test("a run of 2 jump lines is not a contents block", () => {
  const md = `Intro.\n\n${j(2)}\n\n## Part 1\n`;
  assert.equal(takeContents(md).toc, null);
  assert.doesNotMatch(renderInfo(md, none), /info-toc/);
});

test("a run of 3 jump lines is a contents block, one link a line, taken out of the text", () => {
  const md = `## What is it?\n\nIntro.\n\n${j(3)}\n\n## Part 1\n\nText.\n`;
  const { rest, toc } = takeContents(md);
  assert.deepEqual(toc?.map((e) => e.label), ["Part 1", "Part 2", "Part 3"]);
  assert.doesNotMatch(rest, /jump:/);
  const html = renderInfo(md, none);
  assert.match(html, /^<nav class="info-toc" aria-label="Contents">/);
  assert.equal((html.match(/<li><a class="info-jump"/g) ?? []).length, 3);
  assert.match(html, /<div class="info-text"><h2 id="info-what-is-it">/);
  assert.doesNotMatch(html, /<!--/);
});

test("blank lines between the lines of a run are fine, other text is not", () => {
  assert.equal(takeContents(j(3).replaceAll("\n", "\n\n")).toc?.length, 3);
  const broken = `${j(2)}\n\nSome words.\n\n<!--jump: Part 3 | #Part 3-->\n`;
  assert.equal(takeContents(broken).toc, null);
});

test("an inline jump, and a lone jump line, are left as they were", () => {
  const md = "Go to <!--jump: the Code tab | tab:code--> and on, <!--jump: a | #a--> <!--jump: b | #b--> <!--jump: c | #c--> end.\n\n<!--jump: Back to top | #Title-->\n";
  assert.equal(takeContents(md).toc, null);
  const html = renderInfo(md, none);
  assert.doesNotMatch(html, /info-toc/);
  assert.match(html, /<p>Go to <a class="info-jump"/);
});

test("a run inside a code fence is code, not contents", () => {
  assert.equal(takeContents("```\n" + j(3) + "\n```\n").toc, null);
});

test("only the first run is the contents", () => {
  const { rest, toc } = takeContents(`${j(3)}\n\ntext\n\n${j(4)}\n`);
  assert.equal(toc?.length, 3);
  assert.equal((rest.match(/jump:/g) ?? []).length, 4);
});

test("a <!--toc--> line before a run makes it the contents at any length, and draws nothing itself", () => {
  const md = `Intro.\n\n<!--toc-->\n${j(2)}\n\nMore.\n`;
  assert.equal(takeContents(md).toc?.length, 2);
  const html = renderInfo(md, none);
  assert.match(html, /info-toc/);
  assert.doesNotMatch(html, /toc-->|&lt;!--/);
  // Without jumps after it, the marker is only a comment.
  assert.equal(takeContents("<!--toc-->\n\nText.\n").toc, null);
});

test("the Info text is never changed: the contents lines are comments in the source, as NetLogo reads them", () => {
  const md = `Intro.\n\n${j(3)}\n\nEnd.\n`;
  takeContents(md);
  renderInfo(md, none);
  assert.equal(md.match(/<!--jump:/g)?.length, 3);
  // A NetLogo-style rendering (comments dropped) sees the same words either way.
  const words = (s: string) => s.replace(/<!--[\s\S]*?-->/g, "").replace(/\s+/g, " ").trim();
  assert.equal(words(md), "Intro. End.");
});

// A fake scroll container: the jump may move this and nothing else.
function pane(scrollTop: number, top: number) {
  const calls: { top: number; behavior?: string }[] = [];
  return { calls, scrollTop, getBoundingClientRect: () => ({ top }), scrollTo(o: { top: number; behavior?: "auto" | "smooth" }) { calls.push(o); } };
}
const el = (top: number, previousElementSibling: unknown = {}) => ({ previousElementSibling, scrollTop: 0, getBoundingClientRect: () => ({ top }), scrollTo() { throw new Error("the target must not scroll"); } });

test("a jump scrolls the pane by the heading's offset inside it", () => {
  const p = pane(300, 50);
  scrollPaneTo(p, el(450));
  assert.deepEqual(p.calls, [{ top: 700, behavior: "smooth" }]);
});

test("a jump never scrolls above the pane, and the first element in the text goes to 0 (back to top)", () => {
  assert.equal(jumpScrollTop(pane(0, 50), el(10)), 0);
  assert.equal(jumpScrollTop(pane(900, 50), el(66, null)), 0);
});

test("scrolling the pane touches no other element", () => {
  const p = pane(0, 0);
  const target = el(120);
  scrollPaneTo(p, target, "auto");
  assert.deepEqual(p.calls, [{ top: 120, behavior: "auto" }]);
});
