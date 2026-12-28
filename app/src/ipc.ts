// Calls into the Tauri host (crates/logos-app) and its events. Every command the host offers
// is wrapped here with its types, so the rest of the front end never names a command string.

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { signal } from "@preact/signals";
import type { PlaceArea, PlaceSummary } from "./newplace/placelogic";
import type { ViewUpdates } from "./state";

export interface Install { path: string; version: string; source: string }

export interface EngineStatus {
  state: "searching" | "notFound" | "starting" | "ready" | "failed";
  installs: Install[];
  home?: string | null;
  version?: string | null;
  hello?: {
    netlogoVersion?: string | null; javaVersion: string; javaVendor: string;
    bridgeVersion: string; extensionsDirs: string[]; modelsDir?: string | null;
  } | null;
  error?: string | null;
  log?: string | null;
}

export interface Settings {
  netlogoHome?: string | null;
  recent: string[];
  theme: string;
  fontSize: number;
  codeFontSize: number;
  [other: string]: unknown;
}

export interface AppError { message: string; span?: [number, number]; detail?: string }

export interface UserRequest {
  model: number; request: number;
  kind: "message" | "input" | "yesOrNo" | "oneOf" | "llmServer" | "file" | "newFile" | "directory";
  prompt: string; choices?: string[] | null;
}

export type AgentKind = "Observer" | "Turtle" | "Patch" | "Link";

export interface Pen {
  display: string; interval: number; mode: number; color: number; legend: boolean;
  setup: string; update: string;
}
export interface Choice { kind: string; code: string; label: string }

export type WidgetData =
  | { kind: "view"; minPxcor: number; maxPxcor: number; minPycor: number; maxPycor: number;
      patchSize: number; wrapX: boolean; wrapY: boolean; fontSize: number; updateMode: number;
      showTickCounter: boolean; tickCounterLabel?: string | null; frameRate: number }
  | { kind: "button"; source: string; forever: boolean; agentKind: AgentKind;
      actionKey?: string | null; disableUntilTicks: boolean }
  | { kind: "slider"; variable: string; min: string; max: string; step: string; value: number;
      units?: string | null; vertical: boolean }
  | { kind: "switch"; variable: string; on: boolean }
  | { kind: "chooser"; variable: string; choices: Choice[]; current: number }
  | { kind: "input"; variable: string; inputType: string; value: string; multiline: boolean }
  | { kind: "monitor"; source: string; precision: number; fontSize: number; units?: string | null }
  | { kind: "plot"; xAxis?: string | null; yAxis?: string | null; xMin: number; xMax: number;
      yMin: number; yMax: number; autoPlotX: boolean; autoPlotY: boolean; legend: boolean;
      setup: string; update: string; pens: Pen[] }
  | { kind: "output"; fontSize: number }
  | { kind: "note"; text: string; fontSize: number; markdown: boolean;
      textColorLight?: number | null; textColorDark?: number | null;
      backgroundLight?: number | null; backgroundDark?: number | null }
  | { kind: "unknown" };

export interface Widget {
  index: number; element: string; x: number; y: number; width: number; height: number;
  oldSize: boolean; display?: string | null;
  /** A slider's or chooser's label that only Logos shows (a `; @widget-label` line in the code); NetLogo shows the variable. */
  label?: string | null;
  /** A slider's, switch's, chooser's or input box's color (a `; @widget-color` line in the code): a NetLogo color name or number, or `#rrggbb`. */
  color?: string | null;
  data: WidgetData; problems: string[];
}

export interface ModelView {
  id: number; path: string; name: string; version?: string | null; widgets: Widget[];
  code: string;
  /** The `; @view3d` lines of the `.nls` files the code includes, read beside the model's own (docs/view3d-network.md). */
  viewHintLines?: string[];
  info: string; compiled: boolean; errors: AppError[]; dirty: boolean;
  /** The engine the model runs on. */
  engine?: "native" | "netlogo";
  /** Opened from a Logos assignment that turns the assistant off. */
  assistantOff?: boolean;
  /** It can't be saved where it is: NetLogo's Models Library under Program Files, or a
   *  read-only file. Work that saves it offers a copy first (`ensureWritable`). */
  readOnly?: boolean;
}

export interface OutlineEntry {
  name: string; kind: string; detail?: string | null; start: number; end: number; line: number;
  /** For an agent variable, its declaration: `turtles-own`, `wolves-own`, ... */
  group?: string | null;
  /** For a reporter, the type it returns, where that can be told. */
  returns?: string | null;
}

export type WidgetValue =
  | { kind: "number"; value: number }
  | { kind: "bool"; value: boolean }
  | { kind: "choice"; value: number }
  | { kind: "text"; value: string };

export const ipc = {
  appInfo: () => invoke<{ version: string; dataDir: string; platform: string; netlogoVersion: string }>("app_info"),
  buildFeatures: () => invoke<string[]>("build_features"),
  startupModel: () => invoke<string | null>("startup_model"),
  engineStatus: () => invoke<EngineStatus>("engine_status"),
  engineSetHome: (path: string) => invoke<EngineStatus>("engine_set_home", { path }),
  engineRestart: () => invoke<EngineStatus>("engine_restart"),
  settingsGet: () => invoke<Settings>("settings_get"),
  settingsSet: (settings: Settings) => invoke<void>("settings_set", { settings }),
  themesList: () => invoke<{ name: string; json: string }[]>("themes_list"),
  themeSave: (name: string, json: string) => invoke<void>("theme_save", { name, json }),
  themeDelete: (name: string) => invoke<void>("theme_delete", { name }),
  open: (path: string) => invoke<ModelView>("model_open", { path }),
  /** A blank, unsaved model (empty code, 16x16 world, the widgets a new NetLogo model has; path ""). Needs the host command `model_new`. */
  newModel: () => invoke<ModelView>("model_new"),
  /** The grid a box makes at a patch size (arithmetic only: no network, no setting). */
  placeSummary: (area: PlaceArea, patchSizeM: number) => invoke<PlaceSummary>("place_summary", { area, patchSizeM }),
  /** Writes a new model for the box at `path` (with data/place.prj and logos.toml's [landscape.place]) and opens it. */
  newFromPlace: (path: string, area: PlaceArea, patchSizeM: number) => invoke<ModelView>("model_new_from_place", { path, area, patchSizeM }),
  convert: (source: string, output: string) =>
    invoke<{ outputPath: string; sourceVersion: string; warnings: string[] }>("model_convert", { source, output }),
  attachView: (id: number, onFrame: (buf: ArrayBuffer) => void) => {
    const channel = new Channel<ArrayBuffer>();
    // Each frame is acknowledged once taken: the app sends only a few ahead of the page and
    // keeps just the latest of each kind while the page is behind (framepace.rs).
    channel.onmessage = (buf) => {
      try { onFrame(buf); } finally { invoke<void>("model_frame_ack", { id, channel: channel.id }).catch(() => {}); }
    };
    return invoke<void>("model_attach_view", { id, channel });
  },
  close: (id: number) => invoke<void>("model_close", { id }),
  command: (id: number, source: string, agents: string) => invoke<void>("model_command", { id, source, agents }),
  press: (id: number, index: number) => invoke<void>("model_press", { id, index }),
  step: (id: number) => invoke<void>("model_step", { id }),
  stop: (id: number) => invoke<void>("model_stop", { id }),
  /** Runs `source` up to `steps` times, or until it stops itself or `stopWhen` reports true, as a
   * forever button runs; the end comes as `model-run` with the steps made. */
  runSteps: (id: number, source: string, steps: number | null, stopWhen: string) =>
    invoke<void>("model_run_steps", { id, source, steps, stopWhen }),
  userReply: (id: number, request: number, answer: unknown, halt: boolean) =>
    invoke<void>("model_user_reply", { id, request, answer, halt }),
  /** Starts recording the view to a .gif or .mp4, on either engine; `everyTicks` null takes frames at each display. */
  /** `clicks` "pulse" draws a fading ring where each click in the view was into the frames. */
  recordStart: (id: number, path: string, everyTicks: number | null, clicks: "invisible" | "pulse" = "invisible") =>
    invoke<unknown>("model_record_start", { id, path, everyTicks, clicks }),
  recordStop: (id: number) => invoke<import("./experiments/recordlogic").RecordSummary>("model_record_stop", { id }),
  /** The pointer over the 2D view, in world coordinates, for the model's mouse primitives (native engine; nothing on NetLogo). */
  mouse: (id: number, inside: boolean, down: boolean, x: number, y: number) => invoke<void>("model_mouse", { id, inside, down, x, y }),
  /** Starts a new journal of the run (at setup), which Replay makes again exactly. */
  journalStart: (id: number) => invoke<void>("model_journal_start", { id }),
  /** Replays the run so far, or the run whose journal a recording left in `path`; the end comes as `model-replay`. */
  replay: (id: number, path: string | null) => invoke<void>("model_replay", { id, path }),
  setValue: (id: number, index: number, value: WidgetValue) => invoke<void>("model_set_value", { id, index, value }),
  speed: (id: number, speed: number) => invoke<void>("model_speed", { id, speed }),
  viewUpdates: (id: number, mode: ViewUpdates) => invoke<void>("model_view_updates", { id, onTicks: mode === "ticks", mode }),
  observe: (id: number, reporters: string[]) =>
    invoke<{ ticks: number | null; values: { text: string; ok: boolean }[] }>("model_observe", { id, reporters }),
  setBackground: (id: number, color: string | null) => invoke<void>("model_set_background", { id, color }),
  setCode: (id: number, code: string) => invoke<{ dirty: boolean; notApplied: boolean; canUndo: boolean; canRedo: boolean }>("model_set_code", { id, code }),
  setInfo: (id: number, info: string) => invoke<{ dirty: boolean; canUndo: boolean; canRedo: boolean }>("model_set_info", { id, info }),
  save: (id: number) => invoke<void>("model_save", { id }),
  /** Save As: the model reopens from the new file, as a new id unless the path is its own. */
  saveAs: (id: number, path: string) => invoke<ModelView>("model_save_as", { id, path }),
  /** Reopens the model on NetLogo after a native run stopped: a new id, unsaved edits kept. */
  reopenNetlogo: (id: number) => invoke<ModelView>("model_reopen_netlogo", { id }),
  apply: (id: number) => invoke<ModelView>("model_apply", { id }),
  applyCheck: (id: number) => invoke<{ applied: boolean; worldCleared: boolean; losses: Loss[] }>("model_apply_check", { id }),
  pauseWhen: (id: number, condition: string) => invoke<void>("model_pause_when", { id, condition }),
  widgets: (id: number) => invoke<Widget[]>("model_widgets", { id }),
  inferUnbound: (id: number) => invoke<UnboundReport>("model_infer_unbound", { id }),
  outline: (id: number) => invoke<OutlineEntry[]>("model_outline", { id }),
};

export interface Events {
  engine: EngineStatus;
  "model-output": { model: number; text: string; outputArea?: boolean };
  /** A question the model's code asks (user-message, user-input and the rest), native engine only. */
  "model-user-request": UserRequest;
  "model-monitors": { model: number; ticks: number | null; values: { index: number; text: string; error: boolean }[] };
  /** Variables the widgets show, read at an observation, as each widget shows them (by widget index). */
  "model-widget-values": { model: number; values: { index: number; value: WidgetValue }[] };
  "model-ticks": { model: number; ticks: number | null };
  "model-run": { model: number; running: boolean; button?: number | null; reason?: string | null; ticks?: number | null; steps?: number; error?: AppError | null };
  "model-error": { model: number; error: AppError };
  /** A replay of a run started, or ended and whether it was the same run. */
  "model-replay": { model: number; running: boolean; exact?: boolean; said?: string };
  /** Where a replayed run's mouse was at the entries its reads just reached: `[read, down, inside, x, y]`. */
  "model-mouse-replayed": { model: number; entries: [number, boolean, boolean, number, number][] };
  /** A run on the native engine stopped where NetLogo would not. */
  "model-netlogo-offer": { model: number; offer: import("./engine/enginelabel").NetLogoOffer };
  "model-widgets": { model: number };
  /** The speed slider changed elsewhere (a paired phone). */
  "model-speed": { model: number; speed: number };
  "model-plots": { model: number; full: boolean; plots: import("./interface/plots").PlotData[] };
  /** The model's HubNet server started or stopped, or a client logged in or left (native engine). */
  "model-hubnet": { model: number; hubnet: import("./engine/hubnetlogic").HubNetServer };
  /** Watching the flow: the steps of an entry procedure that are running; none when it finished. */
  "flow-step": { model: number; entry: string; steps: number[] };
  /** Watching the flow: the Flowchart's reporters, read at an observation. */
  "flow-values": { model: number; ticks: number | null; values: { reporter: string; text: string; number: number | null }[] };
  /** Watching the flow stopped, and why. */
  "flow-watch": { model: number; on: boolean; reason?: string };
  /** A client of the local API edited an open model (one undo step labeled with it). */
  "model-edited": { model: number; actor: string; summary: string; edit: import("./interface/editor").WidgetEdit; change: import("./assistant/approvals").Change };
  /** A client of the local API applied a model's code. */
  "model-applied": { model: number; compiled: boolean; errors: AppError[] };
  /** A write or refusal through the local API (the capability layer's Activity entry). */
  "api-activity": { timeMs: number; actor: string; capability: string; summary: string; outcome: string };
  /** A call or a first connection waiting for the user's answer (an approval card). */
  "approval-request": import("./assistant/approvals").Card;
  "approval-done": { id: number };
  /** A client connected to or disconnected from the local API. */
  "api-clients": Record<string, never>;
  /** The mobile companion's paired phones changed. */
  "companion": Record<string, never>;
  /** A phone answered an approval card. */
  "companion-activity": { text: string };
  /** A model's Remote control switch changed (which models paired phones see). */
  "companion-models": Record<string, never>;
  /** The Get NetLogo download: progress, then done (checked), failed or cancelled. */
  "netlogo-get-progress": import("./engine/getnetlogologic").GetProgress;
}

/** Something the world loses when edited code is applied. */
export interface Loss { kind: string; name: string; breed?: string; agents?: number }

export function on<K extends keyof Events>(name: K, f: (payload: Events[K]) => void): Promise<UnlistenFn> {
  return listen<Events[K]>(name, (e) => f(e.payload));
}

/** The command a call was refused for because this host doesn't have it, or null. Tauri rejects a command it
 *  doesn't know with "Command model_new not found" (a front end newer than the host it runs in). */
export function missingCommand(e: unknown): string | null {
  const m = /\bcommand\s+([\w:|.-]+)\s+not\s+found\b/i.exec(typeof e === "string" ? e : errorText(e));
  return m ? m[1]! : null;
}

/** Host commands found missing so far this session, so their entries can say so before anything is tried again. */
export const missingCommands = signal<ReadonlySet<string>>(new Set());

/** Notes `e` when it is a missing command; true when it was one. */
export function noteMissing(e: unknown): boolean {
  const cmd = missingCommand(e);
  if (!cmd) return false;
  if (!missingCommands.value.has(cmd)) missingCommands.value = new Set([...missingCommands.value, cmd]);
  return true;
}

/** Whether `cmd` was found missing. */
export const hostLacks = (cmd: string): boolean => missingCommands.value.has(cmd);

/** Plain words for a command the host doesn't have: `what` ("environmental modules") isn't in this build yet. */
export const notInThisBuild = (what: string): string => `This build of Logos doesn't have ${what} yet.`;

/** An error's words for the user: a missing command in plain words (`what` needed it), anything else as it came. */
export function userErrorText(e: unknown, what: string): string {
  return missingCommand(e) ? notInThisBuild(what) : errorText(e);
}

/** The message of an error a command rejected with. */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) {
    const a = e as AppError;
    return a.detail && a.message !== "legacy" ? `${a.message} (${a.detail})` : a.message;
  }
  return String(e);
}

/** A name the code uses but doesn't define, a procedure nothing runs, or a monitor or
 * plot a concept chart's Build code made (role "output"). */
export interface UnboundItem {
  name: string;
  role: "parameter" | "command" | "reporter" | "output";
  widgetKind: string;
  reason: string;
  line: number;
  column: number;
  start: number;
  end: number;
  min?: string | null;
  max?: string | null;
  step?: string | null;
  defaultValue?: number | null;
  on?: boolean | null;
  /** Left out when empty. */
  choices?: string[];
  forever?: boolean | null;
  /** For a monitor or plot from a concept chart: its label, its reporter or pen code, and a plot's axes. */
  display?: string | null;
  source?: string | null;
  xAxis?: string | null;
  yAxis?: string | null;
}

export interface UnboundReport {
  parameters: UnboundItem[];
  commands: UnboundItem[];
  reporters: UnboundItem[];
  /** Monitors and plots a concept chart suggests that the model doesn't have yet. */
  chart?: UnboundItem[];
}
