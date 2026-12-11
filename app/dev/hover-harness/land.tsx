// The Landscape tab with hover cards on a fake host, for looking at them in a browser: a 60 by 60 world of hills with farm families
// (turtles of the breed `farmers`). `?theme=dark`; `?natural=1` for the natural look. The fake host answers the patch grid, the agent state and
// `[ x ] of turtle n`; it runs no model.

import "../../src/styles.css";
import { render } from "preact";
import { model, outline, refreshTheme, settings, ticks } from "../../src/state";
import { LandscapeTab } from "../../src/landscape/tab";
import { installHost } from "../host";

const q = new URLSearchParams(location.search);
const N = 60;
const CODE = `breed [farmers farmer]
farmers-own [wealth household]
patches-own [elevation]
${q.get("natural") ? "; @view3d look=natural\n" : ""}; @view3d height=elevation color=elevation
; @view-hover farmers wealth "Wealth" "bushels" decimals=0
; @view-hover farmers household "Household" "people"
; @view-hover turtles who "Number"
to setup
  clear-all
end
`;

let seed = 1935;
const rnd = () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296);
const FARMS = Array.from({ length: 40 }, (_, i) => ({ who: i, x: 8 + rnd() * 44, y: 8 + rnd() * 44, wealth: Math.round(100 + rnd() * 500), household: 2 + Math.floor(rnd() * 9) }));
const hill = (x: number, y: number) => 40 + 30 * Math.sin(x / 9) * Math.cos(y / 11) + 20 * Math.exp(-((x - 30) ** 2 + (y - 30) ** 2) / 300);

/** JSON padded with spaces so what follows it sits on a multiple of 4 bytes. */
function pad(j: string, extra: number): string { let k = j; while ((k.length + 12 + extra) % 4) k += " "; return k; }

function gridBytes(count: number): ArrayBuffer {
  const desc = new TextEncoder().encode(pad(JSON.stringify({ ticks: 3, errors: Array(count).fill(null) }), 0));
  const n = N * N;
  const buf = new ArrayBuffer(12 + desc.length + count * n * 4);
  const v = new DataView(buf);
  v.setUint32(0, desc.length, true); v.setUint32(4, count, true); v.setUint32(8, n, true);
  new Uint8Array(buf, 12, desc.length).set(desc);
  for (let c = 0; c < count; c++) {
    const col = new Float32Array(buf, 12 + desc.length + c * n * 4, n);
    for (let r = 0; r < N; r++) for (let k = 0; k < N; k++) col[r * N + k] = hill(k, r);
  }
  return buf;
}

function agentBytes(): ArrayBuffer {
  const n = FARMS.length;
  const desc = new TextEncoder().encode(pad(JSON.stringify({ ticks: 3, sequence: 1 }), 0));
  const buf = new ArrayBuffer(8 + desc.length + n * 41);
  const v = new DataView(buf);
  v.setUint32(0, desc.length, true); v.setUint32(4, n, true);
  new Uint8Array(buf, 8, desc.length).set(desc);
  let at = 8 + desc.length;
  const put = (bytes: number, f: (i: number, o: number) => void) => { FARMS.forEach((_, i) => f(i, at + i * bytes)); at += n * bytes; };
  put(8, (i, o) => v.setFloat64(o, FARMS[i].who, true));
  put(8, (i, o) => v.setFloat64(o, FARMS[i].x, true));
  put(8, (i, o) => v.setFloat64(o, N - 1 - FARMS[i].y, true));
  put(4, (i, o) => v.setFloat32(o, 0, true));
  put(4, (i, o) => v.setFloat32(o, 2.5, true));
  put(4, (i, o) => { v.setUint8(o, 200); v.setUint8(o + 1, 60); v.setUint8(o + 2, 40); v.setUint8(o + 3, 255); });
  put(2, (i, o) => v.setUint16(o, 0, true));
  put(2, (i, o) => v.setUint16(o, 1, true));
  put(1, (i, o) => v.setUint8(o, 0));
  return buf;
}

function answer(expr: string): { text: string; ok: boolean } {
  const t = /^\[ (.+) \] of turtle (\d+)$/.exec(expr);
  const f = t && FARMS[Number(t[2])];
  if (!t || !f) return { text: "That turtle is gone", ok: false };
  if (t[1] === "breed") return { text: "farmers", ok: true };
  if (t[1] === "precision (wealth) 0") return { text: String(f.wealth), ok: true };
  if (t[1] === "household") return { text: String(f.household), ok: true };
  if (t[1] === "who") return { text: String(f.who), ok: true };
  return { text: "Nothing named that", ok: false };
}

installHost({
  model_observe: (a) => ({ ticks: 3, values: (a.reporters as string[]).map(answer) }),
  model_patch_grid: (a) => gridBytes((a.reporters as string[]).length),
  model_agent_state: () => agentBytes(),
  model_turtle_shapes: () => [],
  themes_list: () => [],
  landscape_world_info: () => null,
  maplibre_status: () => ({ installed: null }),
});

settings.value = { ...settings.value, theme: q.get("theme") ?? "light" };
refreshTheme();
outline.value = [{ kind: "variables", group: "patches-own", name: "elevation" }] as any;
model.value = {
  id: 1, path: "C:/demo/Farms.nlogox", name: "Farms.nlogox", info: "", compiled: true, errors: [], dirty: false, code: CODE,
  widgets: [{ index: 0, element: "view", x: 10, y: 10, width: 300, height: 300, oldSize: false, display: null, problems: [],
    data: { kind: "view", minPxcor: 0, maxPxcor: N - 1, minPycor: 0, maxPycor: N - 1, patchSize: 5, wrapX: false, wrapY: false, fontSize: 10, updateMode: 0, showTickCounter: true, frameRate: 30 } }],
} as any;
ticks.value = 3;

render(
  <div style="display: flex; flex-direction: column; height: 100vh; background: var(--bg-panel); color: var(--text)">
    <LandscapeTab />
  </div>,
  document.getElementById("app")!,
);

// `?at=x,y` points the mouse at a place on the page once the picture is up (for a still frame in headless Chrome).
const at = q.get("at")?.split(",").map(Number);
if (at && at.length === 2) {
  // Points again every half second until the card is up: the picture may not be drawn yet.
  const timer = setInterval(() => {
    if (document.querySelector(".hover-card")) { clearInterval(timer); return; }
    const v = document.querySelector(".ls3d-view");
    for (const dx of [-12, 0]) v?.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: at[0] + dx, clientY: at[1], pointerType: "mouse" }));
  }, 500);
}
