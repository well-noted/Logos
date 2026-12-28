// The page's side of the model's engine: starts the worker (worker.ts) from the source the page
// carries, gives it the engine (WebAssembly, carried compressed) and the label font, answers the
// app's host calls for the model with it (shim.ts), and puts what the worker sends where the
// app's own tabs read it: the view's frames, the monitors and ticks, the plots, the output, the
// run's state, as the app's session sends them as events (state.ts `init`).

import { frames } from "../view2d/frames";
import { applyPlots, clearPlots, plotData } from "../interface/plots";
import { model, monitors, output, running, runEnd, speed, ticks, viewUpdates } from "../state";
import type { ModelView, WidgetValue } from "../ipc";
import { handle } from "./shim";
import type { PageModel } from "./page";

type Pending = { resolve: (v: unknown) => void; reject: (e: unknown) => void };

let worker: Worker | null = null;
let nextId = 1;
const pending = new Map<number, Pending>();

/** What the model printed outside its output area, and errors: the page's log. */
export const printed: { text: string; kind: "output" | "error" }[] = [];
const printListeners = new Set<() => void>();
export function onPrinted(f: () => void): () => void {
  printListeners.add(f);
  return () => printListeners.delete(f);
}
export function addPrinted(text: string, kind: "output" | "error") {
  printed.push({ text, kind });
  if (printed.length > 500) printed.splice(0, printed.length - 500);
  for (const f of printListeners) f();
}

function request<T = unknown>(op: string, args: Record<string, unknown> = {}, transfer: Transferable[] = []): Promise<T> {
  const id = nextId++;
  return new Promise<T>((resolve, reject) => {
    pending.set(id, { resolve: resolve as (v: unknown) => void, reject });
    worker!.postMessage({ id, op, ...args }, transfer);
  });
}

/** The bytes a `<script type="application/octet-stream">` holds in base 64. */
export function embedded(id: string): Uint8Array<ArrayBuffer> | null {
  const el = document.getElementById(id);
  const text = el?.textContent?.trim();
  if (!text) return null;
  const raw = atob(text);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  return bytes;
}

/** The bytes of base 64 text. */
export function base64Bytes(text: string): Uint8Array<ArrayBuffer> {
  const raw = atob(text);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  return bytes;
}

async function gunzip(bytes: Uint8Array<ArrayBuffer>): Promise<ArrayBuffer> {
  if (typeof DecompressionStream === "undefined") {
    throw new Error("this browser is too old to run the model (it needs Safari 16.4, Chrome 80 or Firefox 113, or later)");
  }
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"));
  return new Response(stream).arrayBuffer();
}

/** Starts the engine: the worker, and the engine in it. */
export async function start(): Promise<void> {
  const source = document.getElementById("logos-worker")?.textContent ?? "";
  const url = URL.createObjectURL(new Blob([source], { type: "text/javascript" }));
  worker = new Worker(url);
  worker.onmessage = (e: MessageEvent) => receive(e.data);
  worker.onerror = (e) => addPrinted(`The engine stopped: ${e.message}`, "error");
  const gz = embedded("logos-wasm");
  if (!gz) throw new Error("the page has no engine");
  const wasm = await gunzip(gz);
  await request("init", { wasm }, [wasm]);
}

function receive(m: { id?: number; result?: unknown; error?: unknown; event?: string; payload?: any }) {
  if (m.id !== undefined) {
    const p = pending.get(m.id);
    pending.delete(m.id);
    if (m.error !== undefined) p?.reject(m.error);
    else p?.resolve(m.result);
    return;
  }
  const p = m.payload;
  switch (m.event) {
    case "frame": frames.receive(p as ArrayBuffer); break;
    case "monitors": {
      const next: Record<number, { text: string; error: boolean }> = {};
      for (const v of p.values as { index: number; text: string; error: boolean }[]) next[v.index] = { text: v.text, error: v.error };
      monitors.value = next;
      ticks.value = p.ticks;
      break;
    }
    case "ticks": ticks.value = p.ticks; break;
    case "plots": plotData.value = applyPlots(plotData.value, p.full, p.plots); break;
    case "output":
      if (p.outputArea) output.value = (output.value + p.text).slice(-200_000);
      else addPrinted(p.text, "output");
      break;
    case "run":
      running.value = p.running ? { button: p.button ?? null } : null;
      runEnd.value = p.running ? null : { reason: p.reason ?? null, ticks: p.ticks ?? null };
      if (!p.running && p.error) addPrinted(`Runtime error: ${p.error.message}`, "error");
      break;
  }
}

/** Opens one of the page's models: the model, then its view, monitors and plots. */
export async function open(m: PageModel, font: ArrayBuffer | null): Promise<ModelView> {
  frames.reset();
  clearPlots();
  monitors.value = {};
  output.value = "";
  ticks.value = null;
  running.value = null;
  runEnd.value = null;
  // The model's data files, each still gzip (the worker unpacks them): its file reads find them.
  const assets: [string, ArrayBuffer][] = Object.entries(m.assets ?? {}).map(([path, b64]) => [path, base64Bytes(b64).buffer]);
  const transfer: Transferable[] = [...assets.map(([, b]) => b), ...(font ? [font] : [])];
  const view = await request<ModelView>("open", { model: m.text, name: m.name, includes: m.includes, assets, font }, transfer);
  model.value = view;
  await request("speed", { speed: speed.value });
  await request("viewUpdates", { updates: viewUpdates.value });
  await request("attach");
  return view;
}

/** The media an Info tab names, carried in the page: a data address for each. */
let media: Record<string, { type: string; data: string }> = {};
export function setMedia(m: Record<string, { type: string; data: string }>) {
  media = m;
}

function mediaOf(src: string) {
  const s = src.trim();
  return media[s] ?? media[s.replace(/^file:/, "")] ?? media[decodeURI(s)] ?? null;
}

// ---- the app's host calls for the model ----------------------------------------------------------

handle("model_press", (a) => request("press", { index: a.index }));
handle("model_command", (a) => request("command", { source: a.source }));
handle("model_set_value", (a) => request("set", { index: a.index, value: a.value as WidgetValue }));
handle("model_step", () => request("step"));
handle("model_stop", () => request("stop"));
handle("model_speed", (a) => request("speed", { speed: a.speed }));
handle("model_view_updates", (a) => request("viewUpdates", { updates: a.mode, onTicks: a.onTicks }));
handle("model_observe", (a) => request("observe", { reporters: a.reporters }));
handle("model_frame_ack", () => null);
handle("model_set_info", () => ({ dirty: false, canUndo: false, canRedo: false }));
handle("assignment_locks", () => ({ locked: [], unlocked: [] }));
handle("info_media", (a) => {
  const m = mediaOf(String(a.src ?? ""));
  if (!m) throw { message: `${a.src} is not in this page` };
  return { mediaType: m.type, address: m.type.startsWith("video/") ? null : `data:${m.type};base64,${m.data}` };
});
handle("info_video", (a) => {
  const m = mediaOf(String(a.src ?? ""));
  if (!m) throw { message: `${a.src} is not in this page` };
  const raw = atob(m.data);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  return bytes.buffer;
});
