import { test } from "node:test";
import assert from "node:assert/strict";
import { type HeldStore, InfoOrigins } from "../src/info/origin";
import { hostOf, isRemote, remoteMedia, render, renderInfo } from "../src/info/markdown";

/** A store in memory, standing in for the webview's. */
function memory(): HeldStore & { all: Map<string, string[]> } {
  const all = new Map<string, string[]>();
  return {
    all,
    get: (path) => all.get(path) ?? [],
    set: (path, held) => { if (held.length) all.set(path, held); else all.delete(path); },
  };
}

const OPENED = "https://ccl.northwestern.edu/netlogo/images/netlogo-title-new.jpg";
const TYPED = "https://example.org/my-chart.png";
const WRITTEN = "https://collector.example/p.png?d=pay%2013300";

const shown = (o: InfoOrigins, id: number, md: string) => renderInfo(md, (s) => o.allows(id, s));
const loads = (html: string, src: string) => html.includes(`src="${src.replace(/&/g, "&amp;")}"`);

test("web images that were in the model when it was opened load", () => {
  const o = new InfoOrigins(memory());
  const md = `# Dust\n\n![NetLogo](${OPENED})`;
  o.opened(1, "C:/m/dust.nlogox", md);
  const html = shown(o, 1, md);
  assert.ok(loads(html, OPENED));
  assert.doesNotMatch(html, /info-held/);
});

test("web images the user types or pastes in the Info editor load", () => {
  const o = new InfoOrigins(memory());
  const before = "# Dust";
  o.opened(1, "C:/m/dust.nlogox", before);
  const after = `${before}\n\n<img src="${TYPED}" width="200">`;
  o.typed(1, before, after);
  assert.ok(loads(shown(o, 1, after), TYPED));
});

test("a web image the assistant writes is a placeholder naming its host, and nothing loads", () => {
  const store = memory();
  const o = new InfoOrigins(store);
  const before = `![NetLogo](${OPENED})`;
  o.opened(1, "C:/m/dust.nlogox", before);
  // model.set_info, or any change that didn't come from the Info editor.
  const after = `${before}\n\n![](${WRITTEN})`;
  assert.deepEqual(o.seen(1, after), [WRITTEN]);
  const html = shown(o, 1, after);
  assert.ok(loads(html, OPENED));
  assert.ok(!loads(html, WRITTEN));
  assert.doesNotMatch(html, /<img[^>]+collector\.example/);
  assert.match(html, /class="info-held"/);
  assert.match(html, /from <b>collector\.example<\/b>, not loaded/);
  assert.match(html, /data-info-load>Load images<\/button>/);
  // Editing elsewhere in the text doesn't make it the user's.
  const edited = `# Notes\n\n${after}`;
  o.typed(1, after, edited);
  assert.ok(!loads(shown(o, 1, edited), WRITTEN));
  // Videos and YouTube pages the assistant writes are held the same way.
  const videos = `${after}\n\n![Clip](https://collector.example/c.webm)\n\n![Tube](https://youtu.be/abc123)`;
  const vhtml = shown(o, 1, videos);
  assert.doesNotMatch(vhtml, /<video|<iframe/);
  assert.match(vhtml, /Video "Tube" from <b>www\.youtube-nocookie\.com<\/b>/);
});

test("after Load images, what the Info shows loads", () => {
  const o = new InfoOrigins(memory());
  o.opened(1, "C:/m/dust.nlogox", "");
  const md = `![](${WRITTEN})`;
  o.seen(1, md);
  assert.ok(!loads(shown(o, 1, md), WRITTEN));
  o.loadAll(1, md);
  assert.ok(loads(shown(o, 1, md), WRITTEN));
  assert.deepEqual(o.seen(1, md), []);
  // A later one is held again.
  const more = `${md}\n\n![](https://collector.example/q.png)`;
  assert.deepEqual(o.seen(1, more), ["https://collector.example/q.png"]);
});

test("what is held stays held when the model is saved and opened again, or saved as another file", () => {
  const store = memory();
  const md = `![NetLogo](${OPENED})\n\n![](${WRITTEN})`;
  let o = new InfoOrigins(store);
  o.opened(1, "C:/m/dust.nlogox", `![NetLogo](${OPENED})`);
  o.seen(1, md);
  assert.deepEqual(store.get("C:/m/dust.nlogox"), [WRITTEN]);
  o.closed(1);
  // The next run of the app: it was in the file when opened, but it was held.
  o = new InfoOrigins(store);
  o.opened(7, "C:/m/dust.nlogox", md);
  assert.ok(loads(shown(o, 7, md), OPENED));
  assert.ok(!loads(shown(o, 7, md), WRITTEN));
  o.moved(7, 8, "C:/m/dust 2.nlogox");
  o.opened(8, "C:/m/dust 2.nlogox", md);
  assert.ok(!loads(shown(o, 8, md), WRITTEN));
  assert.deepEqual(store.get("C:/m/dust 2.nlogox"), [WRITTEN]);
  // Loading clears it from the store.
  o.loadAll(8, md);
  assert.deepEqual(store.get("C:/m/dust 2.nlogox"), []);
});

test("a model nobody opened loads nothing remote", () => {
  const o = new InfoOrigins(memory());
  assert.ok(!loads(shown(o, 3, `![](${OPENED})`), OPENED));
});

test("addresses a browser would fetch from another computer count as remote", () => {
  for (const s of [
    "https://h.example/x.png", "//h.example/x.png", "\\\\h.example\\x.png", "/\\h.example/x.png",
    "https:/\\h.example/x.png", "HTTP://h.example", "ftp://h.example/x.png", "ht\ttps://h.example/x",
    "file://server/share/x.png", "file:\\\\server\\x.png", "file:%5C%5Cserver%5Cx.png",
  ]) assert.ok(isRemote(s), s);
  for (const s of ["file:Black%20Sunday.png", "file:img/x.png", "plains", "data:image/png;base64,AA", "C:/x.png"]) {
    assert.ok(!isRemote(s), s);
  }
  assert.equal(hostOf("\\\\h.example\\x.png"), "h.example");
  assert.equal(hostOf("file://server/share/x.png"), "server");
  assert.equal(hostOf("https:/\\h.example/x.png"), "h.example");
  assert.deepEqual(remoteMedia(`![a](${OPENED}) <img src="//h.example/y.png"> ![b](file:x.png) [link](https://l.example)`),
    [OPENED, "//h.example/y.png"]);
});

test("notes, notebook cells and the phone's Info and chat never fetch a remote image", () => {
  for (const src of [WRITTEN, "\\\\\\\\h.example\\\\x.png", "https:/\\\\h.example/x.png", "//h.example/x.png"]) {
    const html = render(`![x](${src})`);
    assert.doesNotMatch(html, /<img/, src);
    assert.match(html, /<a href=/, src);
  }
});
