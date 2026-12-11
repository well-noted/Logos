// The conversation view on a fake host, for looking at it in a browser: `?theme=dark`, `?data=sim` (two simulated speakers) or `?data=three`
// (a three-speaker transcript, which has a third meaning axis), `?upto=60` (the turns the model has taken so far), `?run=1` (one more turn
// every second). The fake host answers `model_list_columns` with lists the real Pink Noise model reported (its own `view3d-x` ... `view3d-gap`
// reporters, run in NetLogo 7.0.4), read from `pinknoise.json` beside the page: { hints, sim: {...}, three: {...} }.

import "../../src/styles.css";
import { render } from "preact";
import { model, refreshTheme, settings, ticks } from "../../src/state";
import { View3DTab } from "../../src/view3d/tab";
import { installHost, quietHandlers, widget as w } from "../host";

const q = new URLSearchParams(location.search);
const raw = await (await fetch("pinknoise.json")).json();
const data = raw[q.get("data") ?? "sim"] as { x: number[]; y: number[]; z: number[]; gap: number[]; group: string[]; label: string[] };
let upto = Number(q.get("upto") ?? data.x.length);

installHost({
  model_list_columns: (a) => {
    const n = Math.min(upto, data.x.length);
    return {
      ticks: ticks.value,
      columns: (a.reporters as { text: string; kind: string }[]).map((r) => {
        const list = r.text === "view3d-x" ? data.x : r.text === "view3d-y" ? data.y : r.text === "view3d-z" ? data.z : r.text === "view3d-gap" ? data.gap : r.text === "view3d-group" ? data.group : data.label;
        return r.kind === "nums" ? { kind: "nums", values: list.slice(0, n) } : { kind: "words", values: list.slice(0, n) };
      }),
    };
  },
  ...quietHandlers,
});

settings.value = { ...settings.value, theme: q.get("theme") ?? "light" };
refreshTheme();
model.value = {
  id: 1, path: "C:/demo/conversation-noise.nlogox", name: "conversation-noise.nlogox", info: "", compiled: true, errors: [], dirty: false,
  code: `${raw.hints}to setup\n  clear-all\nend\n`,
  widgets: [
    w(0, "button", 10, 10, 80, 40, "setup", { kind: "button", source: "setup", forever: false, agentKind: "Observer", disableUntilTicks: false }),
    w(1, "button", 100, 10, 80, 40, "go", { kind: "button", source: "go", forever: true, agentKind: "Observer", disableUntilTicks: true }),
  ],
};
ticks.value = upto;
if (q.get("run")) setInterval(() => { upto += 1; ticks.value = upto; }, 1000);

render(<div style="display: flex; flex-direction: column; height: 100vh; background: var(--bg-panel); color: var(--text)"><View3DTab /></div>, document.getElementById("app")!);
