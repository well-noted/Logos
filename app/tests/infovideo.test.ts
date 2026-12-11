import { test } from "node:test";
import assert from "node:assert/strict";
import { renderInfo, videoTitle } from "../src/info/markdown";

const none = () => false;

test("an image titled video:<path> becomes a video with the still as its poster", () => {
  const html = renderInfo('![Dust storm, 1936](file:info/still-8s.png "video:info/dust-storm-1936.mp4")', none);
  assert.match(html, /<video controls preload="metadata" data-info-src="info\/dust-storm-1936\.mp4" data-info-poster="file:info\/still-8s\.png" aria-label="Dust storm, 1936"><\/video>/);
  assert.doesNotMatch(html, /<img/);
  assert.doesNotMatch(html, /video:/, "the marker title is not shown as a tooltip");
});

test("file: after the colon, spaces and an <img> tag with the same title work alike", () => {
  assert.match(renderInfo('![a](x.png "video:file:info/a b.mp4")', none), /data-info-src="file:info\/a b\.mp4" data-info-poster="x\.png"/);
  assert.match(renderInfo('<img src="file:x.png" alt="a" title="video:info/a.mp4" width="300">', none), /<video[^>]*data-info-src="info\/a\.mp4"[^>]*data-info-poster="file:x\.png"[^>]* width="300"/);
});

test("an image with an ordinary title is unchanged", () => {
  const html = renderInfo('![Map](file:info/map.png "A map of the county")', none);
  assert.equal(html.trim(), '<p><img data-info-src="file:info/map.png" alt="Map" title="A map of the county"></p>');
  assert.equal(videoTitle("A video of dust"), null);
  assert.equal(videoTitle(null), null);
});

test("a video file written as an image, and a web address in the title, keep their old behavior", () => {
  assert.match(renderInfo('![v](file:info/a.mp4 "video:info/b.mp4")', none), /<video controls preload="metadata" data-info-src="file:info\/a\.mp4"/);
  assert.doesNotMatch(renderInfo('![v](file:info/a.mp4 "video:info/b.mp4")', none), /data-info-poster/);
  assert.doesNotMatch(renderInfo('![a](file:x.png "video:https://example.org/v.mp4")', none), /<video/);
});

test("the Info text is not rewritten, so the title survives an edit round trip and NetLogo still sees the still", () => {
  const md = 'Before.\n\n![Dust storm, 1936](file:info/still-8s.png "video:info/dust-storm-1936.mp4")\n\nAfter.\n';
  const copy = md;
  renderInfo(md, none);
  assert.equal(md, copy);
  assert.match(md, /"video:info\/dust-storm-1936\.mp4"\)/);
});
