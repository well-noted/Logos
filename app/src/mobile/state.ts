// What the phone shows: the companion's state (experiments, approval cards), the models open on
// the desktop, and the model being looked at, kept current by the event stream.

import { signal } from "@preact/signals";
import type { Widget } from "../ipc";
import { applyPlots, type PlotData } from "../interface/plots";
import { ApiError, api, follow, token } from "./api";

export type Level = "view" | "run" | "edit";

export interface Change { summary?: string; line?: number; removed?: string; inserted?: string }
export interface Card {
  id: number; kind: string; actor: string; capability?: string | null; summary: string;
  project?: string | null; change?: Change | null;
  /** For a `result` card (local-only): exactly what would be sent. */
  result?: string | null;
}
export interface Experiment {
  id: number; name: string; state: string; total: number; done: number; failed: number;
  elapsed: number; error?: string | null; model?: string | null;
  running: { run: number; steps: number; settings: string }[];
}
export interface CompanionState { experiments: Experiment[]; approvals: Card[]; device: string; level: Level }
export interface ModelEntry { id: number; name: string; running: boolean; ticks: number | null; dirty: boolean }
export interface MonitorValue { index: number; text: string; error: boolean }
export interface Model {
  id: number; name: string; widgets: Widget[]; info: string; running: boolean; button: number | null;
  ticks: number | null; monitors: MonitorValue[]; plots: PlotData[]; dirty: boolean;
  /** The speed slider, 0 to 100; 50 is NetLogo's normal speed. */
  speed: number;
  /** The Interface's background (`#rrggbb`): the model's own choice, else the desktop's default. */
  background?: string | null;
}

/** An open model as shown: the model, with monitors by widget index and plots by name. */
export interface Shown {
  model: Model;
  monitors: Map<number, MonitorValue>;
  plots: Map<string, PlotData>;
  output: string;
  error: string | null;
}

export const state = signal<CompanionState | null>(null);
export const models = signal<ModelEntry[] | null>(null);
export const current = signal<number | null>(null);
export const shown = signal<Shown | null>(null);
/** Whether the event stream is connected, for the header. */
export const live = signal(false);
export const problem = signal<string | null>(null);
/** The chat's listeners for the assistant's events (`chat.tsx`). */
export const chatListeners = new Set<(name: string, data: any) => void>();
/** Listeners for every event, for the views that read their own data (Code, Flowchart). */
export const listeners = new Set<(name: string, data: any) => void>();

const OUTPUT_LIMIT = 8000;

function report(e: unknown) {
  problem.value = e instanceof Error ? e.message : String(e);
}

export async function refreshState() {
  try {
    state.value = await api<CompanionState>("GET", "/api/state");
    problem.value = null;
  } catch (e) {
    if (!(e instanceof ApiError && e.status === 401)) report(e);
  }
}

export async function refreshModels() {
  try {
    const list = await api<ModelEntry[]>("GET", "/api/models");
    models.value = list;
    if (current.value === null || !list.some((m) => m.id === current.value)) {
      const first = list[0]?.id ?? null;
      if (first !== current.value) await choose(first);
    }
  } catch (e) {
    if (!(e instanceof ApiError && e.status === 401)) report(e);
  }
}

export async function choose(id: number | null) {
  current.value = id;
  if (id === null) { shown.value = null; return; }
  await refreshModel();
}

export async function refreshModel() {
  const id = current.value;
  if (id === null) return;
  try {
    const m = await api<Model>("GET", `/api/model?id=${id}`);
    if (current.value !== id) return;
    const before = shown.value?.model.id === id ? shown.value : null;
    shown.value = {
      model: m,
      monitors: new Map(m.monitors.map((v) => [v.index, v])),
      plots: applyPlots(new Map(), true, m.plots),
      output: before?.output ?? "",
      error: before?.error ?? null,
    };
  } catch (e) {
    if (e instanceof ApiError && e.status === 404) { await refreshModels(); return; }
    if (!(e instanceof ApiError && e.status === 401)) report(e);
  }
}

/** Applies one of the app's events to what is shown. */
function apply(name: string, data: any) {
  for (const l of listeners) l(name, data);
  if (name === "approval-request" || name === "approval-done") { void refreshState(); return; }
  if (name === "companion-models") { void refreshModels(); return; }
  if (name === "assistant-live" || name === "companion-chat") {
    for (const l of chatListeners) l(name, data);
    return;
  }
  const s = shown.value;
  if (!s || data?.model !== s.model.id) {
    if (name === "model-run") void refreshModels();
    return;
  }
  const next: Shown = { ...s, model: { ...s.model } };
  switch (name) {
    case "model-run":
      next.model.running = !!data.running;
      next.model.button = data.running ? (data.button ?? null) : null;
      if (data.error) next.error = data.error.message ?? String(data.error);
      else if (data.running) next.error = null;
      void refreshModels();
      break;
    case "model-ticks":
      next.model.ticks = data.ticks ?? null;
      break;
    case "model-monitors":
      next.model.ticks = data.ticks ?? next.model.ticks;
      next.monitors = new Map(s.monitors);
      for (const v of data.values as MonitorValue[]) next.monitors.set(v.index, v);
      break;
    case "model-plots":
      next.plots = applyPlots(s.plots, !!data.full, data.plots ?? []);
      break;
    case "model-output":
      if (data.outputArea) next.output = (s.output + data.text).slice(-OUTPUT_LIMIT);
      break;
    case "model-speed":
      next.model.speed = data.speed;
      break;
    case "model-error":
      next.error = data.error?.message ?? "The model stopped with an error.";
      break;
    case "model-widgets":
    case "model-applied":
      void refreshModel();
      return;
    default:
      return;
  }
  shown.value = next;
}

let stopFollowing: (() => void) | null = null;
let timers: number[] = [];

/** Starts following Logos: the event stream, and the state and model list every few seconds. */
export function start() {
  stop();
  void refreshState();
  void refreshModels();
  const connect = () => {
    if (!token.value) return;
    stopFollowing = follow(apply, () => {
      live.value = false;
      stopFollowing = null;
      // Reconnects, and reads everything again, since events may have been missed.
      window.setTimeout(() => {
        if (!token.value || stopFollowing) return;
        void refreshState();
        void refreshModel();
        connect();
      }, 2000);
    });
    live.value = true;
  };
  connect();
  timers = [
    window.setInterval(() => void refreshState(), 5000),
    window.setInterval(() => void refreshModels(), 10000),
  ];
}

export function stop() {
  stopFollowing?.();
  stopFollowing = null;
  live.value = false;
  timers.forEach((t) => window.clearInterval(t));
  timers = [];
}

export async function act(body: Record<string, unknown>) {
  const id = current.value;
  if (id === null) return;
  try {
    await api("POST", "/api/act", { id, ...body });
    problem.value = null;
  } catch (e) {
    report(e);
    await refreshModel();
  }
}
