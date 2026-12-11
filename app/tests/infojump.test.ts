import { test } from "node:test";
import assert from "node:assert/strict";
import { codeOffset, headingSlug, parseTarget } from "../src/info/jump";
import { renderInfo } from "../src/info/markdown";

const none = () => false;

test("a jump comment is a link in Logos, with its label as text and its target in a data attribute", () => {
  const html = renderInfo("Before.\n\n<!--jump: See the setup code | code:setup-->\n\nAfter.", none);
  assert.match(html, /<a class="info-jump" href="#" data-info-jump="code:setup" title="Jumps to code:setup">See the setup code<\/a>/);
  assert.doesNotMatch(html, /<!--/);
});

test("a jump comment inside a line of text is a link there", () => {
  const html = renderInfo("Go to <!--jump: the Code tab | tab:code--> and on, <!--jump: a heading | #later--> end.", none);
  assert.match(html, /<p>Go to <a class="info-jump"[^>]*data-info-jump="tab:code"[^>]*>the Code tab<\/a> and on, <a class="info-jump"[^>]*data-info-jump="#later"[^>]*>a heading<\/a> end\.<\/p>/);
});

test("a label or target can't add markup or an attribute", () => {
  const html = renderInfo(`<!--jump: <b>x</b> "q" & <script>a</script> | tab:code" onclick="alert(1)-->`, none);
  assert.doesNotMatch(html, /<script|<b>|onclick=/);
  // Quotes and ampersands in a label are text; a target's quote can't leave its attribute.
  const quoted = renderInfo('<!--jump: "q" & more | tab:code" onclick="alert(1)-->', none);
  assert.doesNotMatch(quoted, /onclick="/);
  assert.match(quoted, /info-jump-broken/);
  assert.match(quoted, />"q" &amp; more<\/a>/);
});

test("a target that names nothing is drawn dimmed", () => {
  assert.match(renderInfo("<!--jump: x | tab:nowhere-->", none), /info-jump-broken/);
  assert.match(renderInfo("<!--jump: x | somewhere else-->", none), /info-jump-broken/);
  assert.doesNotMatch(renderInfo("<!--jump: x | tab:interface-->", none), /info-jump-broken/);
});

test("other comments still draw nothing, and the text around a jump is still filtered", () => {
  const html = renderInfo("<!-- note to self -->visible <b>bold</b> <!--jump: go | #top--> <script>alert(1)</script>", none);
  assert.doesNotMatch(html, /note to self|<script|alert/);
  assert.match(html, /visible <b>bold<\/b>/);
});

test("targets: a heading, a tab, a place in the code", () => {
  assert.deepEqual(parseTarget("#Setup & go"), { kind: "heading", id: "info-setup-go" });
  assert.deepEqual(parseTarget("tab: Code"), { kind: "tab", tab: "code" });
  assert.deepEqual(parseTarget("tab:Flowchart"), { kind: "tab", tab: "flowchart" });
  assert.deepEqual(parseTarget("code:go"), { kind: "code", name: "go" });
  assert.deepEqual(parseTarget("procedure: setup-wolves"), { kind: "code", name: "setup-wolves" });
  for (const bad of ["", "#", "tab:", "tab:settings", "http://example.org", "go"]) assert.equal(parseTarget(bad), null, bad);
});

test("headings get ids a link can name, repeated ones numbered", () => {
  const html = renderInfo("# Wolves & sheep\n\n## Setup\n\n## Setup\n\n### Étude 2", none);
  assert.match(html, /<h1 id="info-wolves-sheep">Wolves &amp; sheep<\/h1>/);
  assert.match(html, /<h2 id="info-setup">Setup<\/h2>/);
  assert.match(html, /<h2 id="info-setup-2">Setup<\/h2>/);
  assert.match(html, /<h3 id="info-étude-2">/);
  assert.equal(headingSlug("Setup & go"), "info-setup-go");
  assert.equal(headingSlug("!!!"), "info-section");
});

test("a place in the code is found by name, ignoring case", () => {
  const outline = [{ name: "setup", start: 10 }, { name: "Go", start: 90 }];
  assert.equal(codeOffset("GO", outline), 90);
  assert.equal(codeOffset("missing", outline), null);
});

test("a jump reaches a heading by its text or by its id without the prefix, and a repeated one by its number", () => {
  const html = renderInfo("## Setup & go\n\n## Setup\n\n## Setup", () => false);
  const ids = [...html.matchAll(/<h2 id="([^"]*)"/g)].map((m) => m[1]);
  assert.deepEqual(ids, ["info-setup-go", "info-setup", "info-setup-2"]);
  for (const target of ["#Setup & go", "#setup-go", "#SETUP-GO"]) assert.deepEqual(parseTarget(target), { kind: "heading", id: "info-setup-go" }, target);
  assert.deepEqual(parseTarget("#setup-2"), { kind: "heading", id: "info-setup-2" });
});
