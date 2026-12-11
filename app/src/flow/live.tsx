// Running the model from the Flowchart and watching it. The
// run bar has the model's own setup and go buttons, Step, Pause and the speed. "Watch the
// flow" compiles a copy of the code with a marker before each statement of setup and go that
// runs steps (the model is unchanged); the Flowchart then shows which steps are running, and
// below normal speed it pauses at each one. Each observation also reads the agent counts,
// the globals and the outputs, which the blocks show with a short history.

import { signal } from "@preact/signals";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "../icons";
import { errorText, on } from "../ipc";
import { model, pressButton, running, setSpeed, showToast, speed, stepModel, stopModel, ticks } from "../state";
import { onChart } from "./charts";
import type { Diagram } from "./types";

/** The model whose flow is being watched. */
export const watching = signal<number | null>(null);
/** The steps running now: an entry procedure's block id and the indices of its steps. */
export const live = signal<{ entry: string; steps: number[] } | null>(null);
/** The last value of each reporter, and the numbers before it (oldest first). */
export const values = signal<Record<string, { text: string; history: number[] }>>({});

const HISTORY = 60;
let listening = false;

/** Listens to the run's events once for the app's lifetime. */
export function listenToFlow() {
  if (listening) return;
  listening = true;
  void on("flow-step", (e) => {
    if (e.model !== watching.value) return;
    live.value = e.steps.length > 0 ? { entry: e.entry, steps: e.steps } : null;
  });
  void on("flow-values", (e) => {
    if (e.model !== watching.value) return;
    const next = { ...values.value };
    for (const v of e.values) {
      const before = next[v.reporter]?.history ?? [];
      next[v.reporter] = {
        text: v.text,
        history: v.number === null ? before : [...before, v.number].slice(-HISTORY),
      };
    }
    values.value = next;
  });
  void on("flow-watch", (e) => {
    if (e.model !== watching.value || e.on) return;
    watching.value = null;
    live.value = null;
    if (e.reason) showToast(`Stopped watching the flow: ${e.reason}`);
  });
  void on("model-run", (e) => {
    if (!e.running) live.value = null;
  });
}

/** The reporters the blocks show, with the block each one is for: agent counts, globals,
 * the mean of an agent or patch variable that a concept chart's state was built into, and the
 * outputs that are reporters. */
export function reportersOf(d: Diagram): { reporter: string; block: string }[] {
  const out: { reporter: string; block: string }[] = [];
  const built = new Set(d.blocks.filter((b) => b.id.startsWith("concept:") && b.code).map((b) => b.code!));
  for (const b of d.blocks) {
    if (b.state !== "bound") continue;
    if (b.kind === "agent" && b.id !== "agent:OBSERVER") out.push({ reporter: `count ${b.name}`, block: b.id });
    if (b.kind === "variable" && b.owner === "agent:OBSERVER") out.push({ reporter: b.name, block: b.id });
    if (b.kind === "variable" && b.owner && b.owner !== "agent:OBSERVER" && built.has(b.id)) {
      const of = d.blocks.find((o) => o.id === b.owner)?.name ?? b.owner.replace(/^agent:/, "").toLowerCase();
      out.push({
        reporter: b.name.endsWith("?") ? `count ${of} with [ ${b.name} ]` : `ifelse-value any? ${of} [ mean [ ${b.name} ] of ${of} ] [ 0 ]`,
        block: b.id,
      });
    }
    if (b.kind === "metric") {
      const m = /^metric:(monitor|experiment):(.+)$/.exec(b.id);
      if (m) out.push({ reporter: m[2], block: b.id });
    }
  }
  return out.slice(0, 80);
}

export async function setWatching(on: boolean, d: Diagram) {
  const m = model.value;
  if (!m) return;
  try {
    values.value = {};
    live.value = null;
    await invoke("flow_watch", { ...onChart(m.id), on, reporters: on ? reportersOf(d).map((r) => r.reporter) : [] });
    watching.value = on ? m.id : null;
  } catch (e) {
    watching.value = null;
    showToast(errorText(e));
  }
}

/** Keeps the watched reporters in step with the diagram. */
export function updateReporters(d: Diagram) {
  const m = model.value;
  if (!m || watching.value !== m.id) return;
  void invoke("flow_reporters", { id: m.id, reporters: reportersOf(d).map((r) => r.reporter) }).catch(() => {});
}

function speedText(v: number) {
  return v >= 100 ? "full speed" : v === 50 ? "normal" : v > 50 ? "faster" : "slower";
}

/** The run bar: the model's buttons that run entry procedures, Step, Pause, the speed, the
 * tick counter, and Watch the flow. */
export function RunBar({ diagram }: { diagram: Diagram | null }) {
  const m = model.value;
  if (!m) return null;
  const entries = new Set((diagram?.blocks ?? []).filter((b) => b.entry).map((b) => b.name.toLowerCase()));
  const buttons = m.widgets
    .map((w, i) => ({ w, i }))
    .filter(({ w }) => w.data.kind === "button" && w.data.source.trim().split(/\s+/).some((t) => entries.has(t.toLowerCase())));
  const r = running.value;
  const isRunning = !!r;
  return (
    <div class="fc-run" role="group" aria-label="Run">
      {buttons.map(({ w, i }) => {
        const d = w.data.kind === "button" ? w.data : null;
        const name = w.display || d?.source.trim().split("\n")[0] || "button";
        return (
          <button class={`btn small${r?.button === i ? " primary" : ""}`} aria-pressed={d?.forever ? r?.button === i : undefined}
            title={d?.forever ? `${name}: runs until pressed again` : `${name}: runs once`} onClick={() => void pressButton(i)}>
            {d?.forever && <Icon name="forever" />} {name}
          </button>
        );
      })}
      <button class="icon-btn" title="Step one tick (F10)" aria-label="Step one tick" disabled={isRunning} onClick={() => void stepModel()}><Icon name="step" /></button>
      <button class="icon-btn" title="Pause (F6)" aria-label="Pause" disabled={!isRunning} onClick={() => void stopModel()}><Icon name="pause" /></button>
      <label for="fc-speed">Speed</label>
      <input id="fc-speed" class="speed" type="range" min={0} max={100} step={1} value={speed.value}
        aria-valuetext={speedText(speed.value)} onInput={(e) => void setSpeed(Number((e.target as HTMLInputElement).value))} />
      <span class="muted fc-speedtext">{speedText(speed.value)}</span>
      <span class="fc-ticks" aria-live="off">ticks: {ticks.value ?? "–"}</span>
      {diagram && (
        <button class="btn small" title="Stop watching: NetLogo runs the model's own code again, and this bar and the steps of go close"
          onClick={() => void setWatching(false, diagram)}>Stop watching</button>
      )}
    </div>
  );
}

/** A small line of the recent numbers. */
export function Sparkline({ data, x, y, w, h }: { data: number[]; x: number; y: number; w: number; h: number }) {
  if (data.length < 2) return null;
  const lo = Math.min(...data), hi = Math.max(...data);
  const span = hi - lo || 1;
  const pts = data.map((v, i) => `${x + (i / (data.length - 1)) * w},${y + h - ((v - lo) / span) * h}`).join(" ");
  return <polyline class="fc-spark" points={pts} />;
}
