// An assignment's Markdown: the safe renderer, the toolbar's edits and the handout.
import { test } from "node:test";
import assert from "node:assert/strict";
import { handoutHtml, heading, insertBlock, link, picturesIn, prefixLines, renderMarkdown, withPictures, wrap } from "../src/classroom/mdformat";

test("headings, emphasis, lists and links render; raw HTML and scripts don't", () => {
  const html = renderMarkdown("## Part A\n\nSet **search-cost** to _3_.\n\n- one\n- two\n\n[NetLogo](https://ccl.northwestern.edu/netlogo/)");
  assert.match(html, /<h2>Part A<\/h2>/);
  assert.match(html, /<strong>search-cost<\/strong>/);
  assert.match(html, /<em>3<\/em>/);
  assert.match(html, /<li>two<\/li>/);
  assert.match(html, /<a href="https:\/\/ccl\.northwestern\.edu\/netlogo\/">NetLogo<\/a>/);
  const bad = renderMarkdown("<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n[click](javascript:alert(1)) and [file](file:secret.txt)");
  assert.doesNotMatch(bad, /<script|<img src=x|onerror="|href="javascript|href="file/);
  assert.match(bad, /&lt;script&gt;/);
  assert.match(bad, /click/);
});

test("pictures come only from files beside the model; one on the web is a link", () => {
  const html = renderMarkdown("![Map](file:Patch%20files/map.png)\n\n![Logo](https://example.org/logo.png)\n\n![x](data:image/png;base64,AAAA)");
  assert.deepEqual(picturesIn(html), ["file:Patch%20files/map.png"]);
  assert.match(html, /<a href="https:\/\/example\.org\/logo\.png">Logo<\/a>/);
  assert.doesNotMatch(html, /src="data:/);
  const filled = withPictures(html, { "file:Patch%20files/map.png": "data:image/png;base64,QUJD" });
  assert.match(filled, /<img src="data:image\/png;base64,QUJD" alt="Map">/);
  // Only an image's data address is used.
  assert.doesNotMatch(withPictures(html, { "file:Patch%20files/map.png": "javascript:alert(1)" }), /javascript/);
});

test("the toolbar's edits", () => {
  assert.deepEqual(wrap({ text: "set it", from: 4, to: 6 }, "**", "bold"), { text: "set **it**", from: 6, to: 8 });
  assert.deepEqual(wrap({ text: "a ", from: 2, to: 2 }, "_", "italic"), { text: "a _italic_", from: 3, to: 9 });
  assert.equal(heading({ text: "x\nPart A\ny", from: 3, to: 3 }).text, "x\n## Part A\ny");
  assert.equal(heading({ text: "## Part A", from: 0, to: 0 }).text, "Part A");
  assert.equal(prefixLines({ text: "one\ntwo", from: 0, to: 7 }, "- ").text, "- one\n- two");
  assert.equal(prefixLines({ text: "- one\n- two", from: 0, to: 11 }, "- ").text, "one\ntwo");
  assert.equal(prefixLines({ text: "one\n\ntwo", from: 0, to: 8 }, "", true).text, "1. one\n\n3. two");
  const l = link({ text: "see NetLogo", from: 4, to: 11 });
  assert.equal(l.text, "see [NetLogo](https://)");
  assert.equal(l.text.slice(l.from, l.to), "https://");
  assert.equal(insertBlock({ text: "before\nafter", from: 6, to: 6 }, "![m](file:m.png)").text, "before\n\n![m](file:m.png)\n\nafter".replace("\n\n\n", "\n\n"));
});

test("the handout lays out each part and ends with the credit", () => {
  const page = handoutHtml("Patch <Choice>", "<p>Do both parts.</p>", [{
    name: "Part B", instructionsHtml: "<p>Vary the foragers.</p>", varies: "init-foragers", values: ["1", "5", "20"], range: null,
    repetitions: 1, stop: "at tick 500", locked: [{ name: "max-ticks", value: "500" }], questions: ["Compare <the> results.", "2. Describe changes."],
  }], "Model: A. Modeler.", "Instructor, ABC 101");
  assert.match(page, /<h1>Patch &lt;Choice&gt;<\/h1>/);
  assert.match(page, /<h2>1\. Part B<\/h2>/);
  assert.match(page, /<code>init-foragers<\/code>: 1, 5, 20/);
  assert.match(page, /<th>Runs per value<\/th><td>1<\/td>/);
  assert.match(page, /<code>max-ticks<\/code> = 500/);
  assert.match(page, /<ol><li>Compare &lt;the&gt; results\.<\/li><li>Describe changes\.<\/li><\/ol>/);
  assert.ok(page.indexOf("Assignment by Instructor") > page.indexOf("Describe changes"));
  // Who made the assignment, then the model's credit, a line each.
  assert.match(page, /<footer class="credit"><p>Assignment by Instructor, ABC 101<\/p><p>Model: A\. Modeler\.<\/p><\/footer>/);
  // A question written with its number isn't numbered twice.
  assert.doesNotMatch(page, /<li>2\. /);
  // Every table is ruled, the instructions' too.
  assert.match(page, /th,td\{border:1px solid/);
});

test("the handout shows a part where the student chooses once, with its choices", () => {
  const page = handoutHtml("Patch", "", [{
    name: "Part A", instructionsHtml: "", varies: "", values: [], range: null, repetitions: 4, stop: "at tick 1000",
    locked: [], questions: [], choices: ["move-dist (1, 10, from 1 to 10; otherwise held at 1)", "search-cost (1, 3, 20; otherwise held at 3)"],
  }], "");
  assert.equal(page.match(/<h2>/g)?.length, 1);
  assert.match(page, /one setting the student chooses, the others held at their values:<ul><li>move-dist \(1, 10/);
  assert.match(page, /<li>search-cost/);
  assert.doesNotMatch(page, /values you choose/);
});

test("the handout shows an observation part's moments, without runs or a stop", () => {
  const page = handoutHtml("Wolves", "", [{
    name: "Part C", instructionsHtml: "", varies: "", values: [], range: null, repetitions: 1, stop: "when the model stops itself",
    locked: [], questions: ["What happens?"], observe: ["At tick 100: How many wolves?", "When the wolves peak"],
  }], "");
  assert.match(page, /<th>Observe<\/th><td>run the model on the Interface tab and take a snapshot at each of these:<ul><li>At tick 100: How many wolves\?/);
  assert.doesNotMatch(page, /Runs per value|Each run stops|<th>Varies/);
});

test("a bold full stop from an older Word import shows as a full stop", () => {
  assert.match(renderMarkdown("run it 4 times**.** Each run"), /run it 4 times\. Each run/);
  assert.match(renderMarkdown("**Bold** stays."), /<strong>Bold<\/strong> stays\./);
});
