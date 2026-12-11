import { test } from "node:test";
import assert from "node:assert/strict";
import { embedOf, pastedMarkdown, pastedName, render, renderInfo } from "../src/info/markdown";

// What the Info tab allows to load (infoorigin.ts): everything, or nothing remote.
const all = () => true;
const none = () => false;

test("images and videos keep their address for the host to fill in", () => {
  const html = renderInfo("![Dust](file:Black%20Sunday.png) ![Map](plains)\n\n![Storm](file:storm.mp4)", none);
  assert.match(html, /<img data-info-src="file:Black%20Sunday.png" alt="Dust">/);
  assert.match(html, /<img data-info-src="plains" alt="Map">/);
  assert.match(html, /<video controls preload="metadata" data-info-src="file:storm.mp4" aria-label="Storm">/);
  assert.doesNotMatch(html, / src=/);
});

test("an img tag keeps its size, and a script is dropped", () => {
  const html = renderInfo('<img src="wolf-sheep" alt="Wolf Sheep" width="100" onerror="alert(1)" />\n\n<script>alert(1)</script>', none);
  assert.match(html, /<img data-info-src="wolf-sheep" alt="Wolf Sheep" width="100">/);
  assert.doesNotMatch(html, /onerror|<script/);
  assert.doesNotMatch(html, /alert/);
});

test("images and videos on the web load in place, when allowed", () => {
  const html = renderInfo("![NetLogo](https://ccl.northwestern.edu/netlogo/images/netlogo-title-new.jpg)\n\n![Clip](https://example.org/storm.webm)", all);
  assert.match(html, /<img src="https:\/\/ccl.northwestern.edu\/netlogo\/images\/netlogo-title-new.jpg" data-info-web="NetLogo" alt="NetLogo" referrerpolicy="no-referrer">/);
  assert.match(html, /<video controls preload="metadata" src="https:\/\/example.org\/storm.webm" data-info-web="Clip"/);
  assert.doesNotMatch(html, /data-info-src/);
});

test("YouTube and Vimeo pages become their players; a plain link stays a link", () => {
  const nocookie = "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ";
  for (const page of [
    "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=30s",
    "https://youtu.be/dQw4w9WgXcQ",
    "https://m.youtube.com/shorts/dQw4w9WgXcQ",
  ]) {
    assert.equal(embedOf(page), nocookie, page);
  }
  assert.equal(embedOf("https://vimeo.com/76979871"), "https://player.vimeo.com/video/76979871");
  assert.equal(embedOf("https://example.org/watch?v=x"), null);
  assert.equal(embedOf("file:storm.mp4"), null);
  const html = renderInfo("![Black Sunday](https://youtu.be/dQw4w9WgXcQ) and [the page](https://youtu.be/dQw4w9WgXcQ)", all);
  assert.match(html, /<iframe class="info-embed" src="https:\/\/www.youtube-nocookie.com\/embed\/dQw4w9WgXcQ" title="Black Sunday"/);
  assert.match(html, /<a href="https:\/\/youtu.be\/dQw4w9WgXcQ">the page<\/a>/);
});

test("notes and notebook cells keep web images as links", () => {
  const html = render("![Map](https://example.org/map.png) ![Dot](data:image/png;base64,iVBORw==)");
  assert.match(html, /<a href="https:\/\/example.org\/map.png">Map<\/a>/);
  assert.match(html, /<img src="data:image\/png;base64,iVBORw==" alt="Dot">/);
});

test("pasted files keep their names, and a copied picture gets the time", () => {
  const at = new Date(2026, 9, 28, 14, 5, 9);
  assert.equal(pastedName("Black Sunday.jpg", "image/jpeg", at), "Black Sunday.jpg");
  assert.equal(pastedName("image.png", "image/png", at), "Pasted 2026-10-28 140509.png");
  assert.equal(pastedName("", "image/jpeg", at), "Pasted 2026-10-28 140509.jpg");
  assert.equal(pastedName("", "image/svg+xml", at), "Pasted 2026-10-28 140509.svg");
  assert.equal(pastedMarkdown("Black Sunday.jpg", "file:m%20files/Black%20Sunday.jpg"), "![Black Sunday](file:m%20files/Black%20Sunday.jpg)");
  assert.equal(pastedMarkdown("storm.mp4", "file:m%20files/storm.mp4"), "![storm](file:m%20files/storm.mp4)");
  assert.equal(pastedMarkdown("notes [draft].pdf", "file:m%20files/notes.pdf"), "[notes draft.pdf](file:m%20files/notes.pdf)");
  // What it pastes renders as the Info tab shows it.
  assert.match(renderInfo(pastedMarkdown("storm.mp4", "file:m%20files/storm.mp4"), none), /<video [^>]*data-info-src="file:m%20files\/storm.mp4"/);
});

test("a Markdown note renders a pipe table as a table, and raw HTML in it stays text", () => {
  const html = render("| Color | Meaning |\n|---|---|\n| blue | families |\n| cyan | land |\n\n<table><tr><td>x</td></tr></table>");
  assert.match(html, /<table>[\s\S]*<th>Color<\/th>[\s\S]*<td>families<\/td>/);
  assert.match(html, /&lt;table&gt;/);
});
