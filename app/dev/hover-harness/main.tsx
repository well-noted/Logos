// The 2D view with hover cards on a fake host, for looking at them in a browser: a wrapping 33 by 33 world with settlements (turtles) and
// exchanges (links), one of them crossing the edge. `?theme=dark` picks a theme; `?show=link|turtle` opens a card at once. The fake host
// answers `[ x ] of turtle n` and `[ x ] of link a b` from a table; it runs no model.

import "../../src/styles.css";
import { render } from "preact";
import { model, monitors, refreshTheme, settings } from "../../src/state";
import { InterfaceTab } from "../../src/interface/tab";
import { frames, type AgentState } from "../../src/view2d/frames";
import { installHost, widget as w } from "../host";

const q = new URLSearchParams(location.search);
const CODE = `breed [settlements settlement]
undirected-link-breed [exchanges exchange]
settlements-own [people]
; @view-hover settlements people "People" "households" decimals=0
; @view-hover settlements "count my-links" "Exchange partners"
; @view-hover exchanges goods "Goods carried"
; @view-hover exchanges "link-length" "Length" "patches" decimals=1
; @view-hover villages age "Age"
; @widget-wrap "Story so far"
; @widget-wrap "No such monitor"
to setup
  clear-all
end
`;

const SETTLE: [number, number][] = [[-12, 10], [-4, 12], [6, 11], [13, 6], [-10, 0], [0, 2], [9, -2], [-13, -9], [-3, -10], [7, -12], [15, 0], [-15, 0]];
const LINKS: [number, number][] = [[0, 1], [1, 2], [2, 3], [0, 4], [1, 5], [5, 6], [4, 7], [7, 8], [8, 9], [6, 9], [10, 11]];
const GOODS = ["amber", "flint axes", "copper", "salt", "pottery"];

const W = 33, PX = 16;
function frameOf(): AgentState {
  const n = SETTLE.length, ln = LINKS.length;
  const cv = document.createElement("canvas");
  cv.width = cv.height = W * PX;
  const g = cv.getContext("2d")!;
  g.fillStyle = "#e9e4cf"; g.fillRect(0, 0, W * PX, W * PX);
  const sx = (x: number) => (x + 16.5) * PX, sy = (y: number) => (16.5 - y) * PX;
  g.strokeStyle = "#7a5c2e"; g.lineWidth = 2;
  for (const [a, b] of LINKS) {
    const [x0, y0] = SETTLE[a], [x1, y1] = SETTLE[b];
    const cross = Math.abs(x1 - x0) > W / 2;
    g.beginPath();
    if (cross) {
      const s = x1 < x0 ? W : -W;
      g.moveTo(sx(x0), sy(y0)); g.lineTo(sx(x1 + s), sy(y1));
      g.moveTo(sx(x0 - s), sy(y0)); g.lineTo(sx(x1), sy(y1));
    } else { g.moveTo(sx(x0), sy(y0)); g.lineTo(sx(x1), sy(y1)); }
    g.stroke();
  }
  g.fillStyle = "#b5422b";
  for (const [x, y] of SETTLE) { g.beginPath(); g.arc(sx(x), sy(y), 7, 0, 7); g.fill(); }
  const img = g.getImageData(0, 0, W * PX, W * PX);
  frames.view = { seq: 1, ticks: 5, width: W * PX, height: W * PX, pixels: img.data as unknown as Uint8ClampedArray<ArrayBuffer> };
  const who = new Float64Array(n), xcor = new Float64Array(n), ycor = new Float64Array(n);
  SETTLE.forEach(([x, y], i) => { who[i] = i; xcor[i] = x; ycor[i] = y; });
  const lcolor = new Uint32Array(ln).fill(0x2e5c7a);
  return {
    seq: 1, ticks: 5, minPx: -16, maxPx: 16, minPy: -16, maxPy: 16, pw: W, ph: W, n, patches: new Uint8ClampedArray(0),
    who, xcor, ycor, heading: new Float64Array(n), size: new Float64Array(n).fill(1), color: new Uint32Array(n), shape: new Uint16Array(n),
    breed: new Uint16Array(n).fill(1), hidden: new Uint8Array(n),
    links: { n: ln, end1: Float64Array.from(LINKS.map((l) => l[0])), end2: Float64Array.from(LINKS.map((l) => l[1])), thickness: new Float64Array(ln), color: lcolor, shape: new Uint16Array(ln), breed: new Uint16Array(ln).fill(1), hidden: new Uint8Array(ln), directed: new Uint8Array(ln) },
  };
}

function answer(expr: string): { text: string; ok: boolean } {
  const t = /^\[ (.+) \] of turtle (\d+)$/.exec(expr), l = /^\[ (.+) \] of link (\d+) (\d+)$/.exec(expr);
  if (t) {
    const who = Number(t[2]), what = t[1];
    if (what === "breed") return { text: who < SETTLE.length ? "settlements" : "", ok: who < SETTLE.length };
    if (what === "precision (people) 0") return { text: String(120 + who * 17), ok: true };
    if (what === "count my-links") return { text: String(LINKS.filter((k) => k.includes(who)).length), ok: true };
  }
  if (l) {
    const [a, b] = [Number(l[2]), Number(l[3])], what = l[1];
    if (what === "breed") return { text: "exchanges", ok: LINKS.some((k) => k[0] === a && k[1] === b) };
    if (what === "goods") return { text: GOODS[(a + b) % GOODS.length], ok: true };
    if (what === "precision (link-length) 1") { const dx = Math.abs(SETTLE[a][0] - SETTLE[b][0]), dy = SETTLE[a][1] - SETTLE[b][1]; return { text: Math.hypot(Math.min(dx, W - dx), dy).toFixed(1), ok: true }; }
  }
  return { text: "Nothing named that", ok: false };
}

installHost({
  model_observe: (a) => ({ ticks: 5, values: (a.reporters as string[]).map(answer) }),
  themes_list: () => [],
});

settings.value = { ...settings.value, theme: q.get("theme") ?? "light" };
refreshTheme();
model.value = {
  id: 1, path: "C:/demo/Exchange.nlogox", name: "Exchange.nlogox", info: "", compiled: true, errors: [], dirty: false, code: CODE,
  widgets: [w(1, "monitor", 560, 10, 230, 90, "Story so far", { kind: "monitor", source: "story", precision: 3, fontSize: 12 }), w(2, "monitor", 560, 110, 230, 45, "Same text, not wrapped", { kind: "monitor", source: "story", precision: 3, fontSize: 12 }), w(0, "view", 10, 10, 540, 540, null, { kind: "view", minPxcor: -16, maxPxcor: 16, minPycor: -16, maxPycor: 16, patchSize: 16, wrapX: true, wrapY: true, fontSize: 10, updateMode: 0, showTickCounter: true, frameRate: 30 })],
};
monitors.value = { 1: { text: "The exchange network had grown to twelve settlements by the third century, and amber moved along every link.", error: false }, 2: { text: "The exchange network had grown to twelve settlements by the third century, and amber moved along every link.", error: false } };
frames.agents = frameOf();
frames.agentVersion++;

render(
  <div style="display: flex; flex-direction: column; height: 100vh; background: var(--bg-panel); color: var(--text)">
    <InterfaceTab />
  </div>,
  document.getElementById("app")!,
);

// `?at=x,y` points the mouse at a place on the page (for a still frame in headless Chrome).
const at = q.get("at")?.split(",").map(Number);
if (at && at.length === 2) {
  // Points again every half second until the card is up: the picture may not be drawn yet.
  const timer = setInterval(() => {
    if (document.querySelector(".hover-card")) { clearInterval(timer); return; }
    const v = document.querySelector(".w-view canvas");
    for (const dx of [-12, 0]) v?.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: at[0] + dx, clientY: at[1], pointerType: "mouse" }));
  }, 500);
}
