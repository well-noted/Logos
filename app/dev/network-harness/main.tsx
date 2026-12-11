// The network view on a fake host, for looking at it in a browser and timing it: `?theme=dark`, `?nodes=163`, `?links=10000`,
// `?floors=breed` (eight link breeds) or `?floors=year`, `?run=1` (a new tick every second, links change a little each time).
// The fake host builds the bytes `model_agent_columns` sends (crates/logos-app/src/agentcols.rs) from numbers it makes up.

import "../../src/styles.css";
import { render } from "preact";
import { model, outline, refreshTheme, settings, ticks } from "../../src/state";
import { View3DTab } from "../../src/view3d/tab";
import type { OutlineEntry, Widget, WidgetData } from "../../src/ipc";
import { installHost, quietHandlers, widget as w } from "../host";

const q = new URLSearchParams(location.search);
const N = Number(q.get("nodes") ?? 163), L = Number(q.get("links") ?? 1000);
const byYear = q.get("floors") === "year";
// `?alaska=1`: the Alaska model's own 66 link breeds and hint lines (copied beside the page by build.mjs).
const alaska = q.get("alaska");
const ALASKA_HINTS = alaska ? await fetch("alaska-floor-hints.txt").then((r) => r.text()) : "";
const ALASKA_BREEDS = alaska ? (await fetch("alaska-link-breeds.txt").then((r) => r.text())).split("\n").map((x) => x.trim()).filter(Boolean) : [];
const BREEDS = alaska ? ALASKA_BREEDS : ["beluga-links", "bowhead-links", "seal-links", "caribou-links", "geese-links", "sheep-links", "char-links", "help-links"];
const YEARS = ["1998", "1999", "2000", "2001"];
const pad = (n: number) => Math.ceil(n / 8) * 8;

function rng(seed: number) { let s = seed >>> 0; return () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296); }

function encode(kind: "turtles" | "links", count: number, own: Float64Array[], breed: Uint16Array | null, directed: Uint8Array | null, cols: { kind: "num" | "cat"; num?: Float64Array; idx?: Uint32Array; words?: string[] }[]): ArrayBuffer {
  const desc = new TextEncoder().encode(JSON.stringify({ ticks: ticks.value, kind, columns: cols.map((c) => ({ kind: c.kind, words: c.words, error: null })) }));
  const dl = pad(desc.length);
  let size = 8 + dl + own.length * count * 8;
  if (breed) size += pad(count * 2) + pad(count);
  for (const c of cols) size += c.kind === "num" ? count * 8 : pad(count * 4);
  const buf = new ArrayBuffer(size), dv = new DataView(buf), u8 = new Uint8Array(buf);
  dv.setUint32(0, dl, true); dv.setUint32(4, count, true);
  u8.fill(32, 8, 8 + dl); u8.set(desc, 8);
  let at = 8 + dl;
  for (const o of own) { new Float64Array(buf, at, count).set(o); at += count * 8; }
  if (breed) { new Uint16Array(buf, at, count).set(breed); at += pad(count * 2); new Uint8Array(buf, at, count).set(directed!); at += pad(count); }
  for (const c of cols) {
    if (c.kind === "num") { new Float64Array(buf, at, count).set(c.num!); at += count * 8; } else { new Uint32Array(buf, at, count).set(c.idx!); at += pad(count * 4); }
  }
  return buf;
}

function nodes(asks: { text: string }[]) {
  const r = rng(7), who = new Float64Array(N);
  const cols = asks.map((a) => {
    const v = new Float64Array(N);
    for (let i = 0; i < N; i++) {
      if (a.text === "xcor") v[i] = Math.cos((2 * Math.PI * i) / N) * 16;
      else if (a.text === "ycor") v[i] = Math.sin((2 * Math.PI * i) / N) * 16;
      else v[i] = r() < 0.3 ? 0 : Math.floor(r() * r() * 25000);
    }
    return { kind: "num" as const, num: v };
  });
  for (let i = 0; i < N; i++) who[i] = i;
  return encode("turtles", N, [who], null, null, cols);
}

function links(asks: { text: string; kind: string }[]) {
  const r = rng(11 + (ticks.value ?? 0));
  const e1 = new Float64Array(L), e2 = new Float64Array(L), br = new Uint16Array(L), dir = new Uint8Array(L);
  const pound = new Float64Array(L), floor = new Uint32Array(L);
  for (let i = 0; i < L; i++) {
    e1[i] = Math.floor(r() * N); e2[i] = Math.floor(r() * N);
    br[i] = byYear ? 0 : 1 + (i % BREEDS.length); dir[i] = byYear ? 0 : 1;
    pound[i] = 1 + Math.floor(r() * r() * 3000); floor[i] = i % YEARS.length;
  }
  const cols = asks.map((a) => a.kind === "cat" ? { kind: "cat" as const, idx: floor, words: YEARS } : { kind: "num" as const, num: pound });
  return encode("links", L, [e1, e2], br, dir, cols);
}

// `?real=link-breeds`: the bytes a real run of NetLogo's Link Breeds Example gave through the host's own read (the Rust test
// `link_breeds_example_gives_its_network_in_one_read` writes them with V3D_DUMP=<folder>/real-link-breeds.bin).
const real = q.get("real");
const realBytes = real ? await fetch(`real-${real}.bin`).then((r) => r.arrayBuffer()) : null;

function both(a: { nodeReporters: { text: string }[]; linkReporters: { text: string; kind: string }[] }, names: string[] = BREEDS): ArrayBuffer {
  const n = nodes(a.nodeReporters), l = links(a.linkReporters);
  const nm = new TextEncoder().encode(JSON.stringify(names)), nl = pad(nm.length);
  const out = new Uint8Array(16 + nl + n.byteLength + l.byteLength);
  const dv = new DataView(out.buffer);
  dv.setBigUint64(0, BigInt(n.byteLength), true); dv.setBigUint64(8, BigInt(nl), true);
  out.fill(32, 16, 16 + nl); out.set(nm, 16); out.set(new Uint8Array(n), 16 + nl); out.set(new Uint8Array(l), 16 + nl + n.byteLength);
  return out.buffer;
}

installHost({
  model_network_columns: (a) => realBytes ?? both(a as Parameters<typeof both>[0]),
  model_agent_columns: (a) => { const r = a.reporters as { text: string; kind: string }[]; return a.agents === "links" ? links(r) : nodes(r); },
  ...quietHandlers,
});

settings.value = { ...settings.value, theme: q.get("theme") ?? "light" };
refreshTheme();
const REAL_BREEDS = [{ name: "red-links", group: "directed-link-breed" }, { name: "blue-links", group: "undirected-link-breed" }];
const breedEntry = (name: string, group: string, detail: string): OutlineEntry => ({ name, kind: "breed", group, detail, start: 0, end: 0, line: 1 });
outline.value = alaska ? ALASKA_BREEDS.map((b) => breedEntry(b, "directed-link-breed", "")) : real ? REAL_BREEDS.map((b) => breedEntry(b.name, b.group, "")) : byYear ? [] : BREEDS.map((b) => breedEntry(b, "directed-link-breed", b.replace(/s$/, "")));
const hints = alaska ? ALASKA_HINTS : q.get("off") ? "; @view3d off\n" : q.get("lifted") ? "; @view3d-network height=given weight=pounds size=given\n" : real ? '; @view3d-network floors=breed\n; @view3d-floor red-links "Red links" #c0392b\n; @view3d-floor blue-links "Blue links" #1b6fb0\n' : byYear
  ? "; @view3d-network floors=year weight=pounds size=given\n"
  : `; @view3d-network of=households floors=breed weight=pounds size=given top=${q.get("top") ?? 60} order=group\n; @view3d-floor beluga-links "Beluga" marine\n; @view3d-floor bowhead-links "Bowhead" marine\n; @view3d-floor seal-links "Seal" marine\n; @view3d-floor caribou-links "Caribou" land\n; @view3d-floor geese-links "Geese" land\n; @view3d-floor sheep-links "Sheep" land\n; @view3d-floor char-links "Char" river\n; @view3d-floor help-links "Cash and equipment" #6b7280 help\n`;
model.value = {
  id: 1, path: "C:/demo/Demo.nlogox", name: "Demo.nlogox", info: "", compiled: true, errors: [], dirty: false,
  code: `${hints}to setup\n  clear-all\nend\n`,
  widgets: [
    w(0, "button", 10, 10, 80, 40, "setup", { kind: "button", source: "setup", forever: false, agentKind: "Observer", disableUntilTicks: false }),
    w(1, "button", 100, 10, 80, 40, "go", { kind: "button", source: "go", forever: true, agentKind: "Observer", disableUntilTicks: true }),
  ],
};
ticks.value = 1;
if (q.get("run")) setInterval(() => { ticks.value = (ticks.value ?? 0) + 1; }, 1000);

render(<div style="display: flex; flex-direction: column; height: 100vh; background: var(--bg-panel); color: var(--text)"><View3DTab /></div>, document.getElementById("app")!);
