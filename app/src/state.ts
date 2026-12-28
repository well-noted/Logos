// The app's state, as Preact signals. Components read signals; actions below change them and
// call the host.

import { applyToastText } from "./toolpanels/applylogic";
import { withLocation } from "./editor/procedurelocation";
import { computed, effect, signal } from "@preact/signals";
import { buildFeatures, featureOn } from "./features";
import { clearsWorld, type SetupMark } from "./map/featurelabels";
import { answerUser, confirmDialog } from "./shell/dialog";
import { infoOrigins } from "./info/origin";
import { DraftStore, afterSaveAs } from "./project/saveasdocs";
import { checkRecovery, diskChange } from "./project/recovery";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog, save as saveDialog, ask, message } from "@tauri-apps/plugin-dialog";
import {
  errorText, hostLacks, ipc, noteMissing, notInThisBuild, on, type AppError, type EngineStatus, type Loss, type ModelView, type OutlineEntry, type Settings, type UnboundReport, type WidgetValue,
} from "./ipc";
import { applyPlots, clearPlots, plotData } from "./interface/plots";
import { afterClose, tabToClose, touch } from "./shell/tabhistory";
import { applyTheme, customTheme, parseCustomTheme, resolveTheme, type Theme } from "./themes";
import { globalsOf, type LogEvent } from "./classroom/logic";
import { withWidgetValues } from "./interface/widgetvalues";
import { labelsOf } from "./interface/widgetlabels";
import { colorsOf } from "./interface/widgetcolors";
import { CopyRegistry, copyPath, openRefusedMessage, readOnlyMessage, unsavedOpenMessage } from "./library/librarylogic";
import { createCodeSync } from "./editor/codesync";
import { documentDir } from "@tauri-apps/api/path";
import { $t } from "./i18n";
import { drawSeed, parseSeed } from "./interface/seedlogic";

// ---- engine and settings ------------------------------------------------------------------

export const engine = signal<EngineStatus>({ state: "searching", installs: [] });
export const settings = signal<Settings>({ recent: [], theme: "", fontSize: 0, codeFontSize: 0 });
export const customThemes = signal<Theme[]>([]);
export const appInfo = signal<{ version: string; dataDir: string; platform: string; netlogoVersion: string } | null>(null);

export const theme = computed(() => resolveTheme(settings.value.theme, customThemes.value));

/** Instructor mode: shows making and checking assignments, creating presets and editing them.
 * Off until chosen. It tidies the menus and guards nothing: checking a submission catches changes. */
export const instructorMode = computed(() => settings.value.instructorMode === true);

export function refreshTheme() {
  applyTheme(theme.value, settings.value.fontSize, settings.value.codeFontSize,
    settings.value.fontFamily as string | undefined, settings.value.codeFontFamily as string | undefined);
}

export async function saveSettings(patch: Partial<Settings>) {
  settings.value = { ...settings.value, ...patch };
  refreshTheme();
  await ipc.settingsSet(settings.value);
}

export async function loadCustomThemes() {
  const list = await ipc.themesList();
  customThemes.value = list
    .map((t) => parseCustomTheme(t.json))
    .filter((f): f is NonNullable<typeof f> => f !== null)
    .map(customTheme);
  refreshTheme();
}

// ---- the open model -----------------------------------------------------------------------

export interface LogLine { time: number; level: "info" | "warning" | "error"; text: string }
export interface ActivityEntry {
  time: number; actor: string; text: string;
  /** For an edit a client made, the change, which the Activity panel can show. */
  change?: import("./assistant/approvals").Change;
}

export const model = signal<ModelView | null>(null);
// However the Info text changes (the assistant, a client, undo, a reload), a web image or video
// it gains that the user didn't type is held until the user loads it.
// Opening a model and the user's own edits tell the record first (loadView, setInfo).
effect(() => {
  const m = model.value;
  if (m) infoOrigins.seen(m.id, m.info);
});
export const dirty = signal(false);
/** Bumped each time Apply compiled and reloaded the model: views that read the world (the 3D view's heights) read it again. */
export const appliedStamp = signal(0);
export const notApplied = signal(false);
/** Whether the model's undo history (code, Info, interface, experiments) has steps. */
export const history = signal<{ canUndo: boolean; canRedo: boolean; undoActor?: string | null }>({ canUndo: false, canRedo: false });
export const running = signal<{ button: number | null } | null>(null);
export const ticks = signal<number | null>(null);
/** How the last run ended (the host's reason: "stopped" when the model executed `stop`, "halted" when paused, "condition", "error"), and its ticks; null while one runs or before any. */
export const runEnd = signal<{ reason: string | null; ticks: number | null } | null>(null);
/** The seed Logos set before the last setup (`random-seed`), so a run can be made again exactly (Keep this run); null when not known. */
export const runSeed = signal<number | null>(null);
/** What is typed in the run strip's seed field: empty, so each setup draws a fresh seed, or the seed to use at every setup press (seedlogic.ts). Not saved. */
export const seedField = signal("");
/** The last setup press (and whether it finished), so the names on the map wait for the world it makes, also in a model with no `reset-ticks`. */
export const setupMark = signal<SetupMark | null>(null);
/** A tick count that goes back to empty is a cleared world (`clear-all`): the setup press no longer stands for a world. */
function noteTicks(next: number | null) {
  if (next === null && ticks.value !== null) setupMark.value = null;
}
export const monitors = signal<Record<number, { text: string; error: boolean }>>({});
/** What the model printed to the Output widget (output-print and the like). */
export const output = signal<string>("");
/** The Command Center's log: commands typed, what print and show wrote, and errors. */
export interface CcLine { kind: "input" | "output" | "error"; text: string; agents?: string }
export const ccLines = signal<CcLine[]>([]);
function addCc(line: CcLine) {
  const lines = ccLines.value;
  const last = lines[lines.length - 1];
  // Consecutive printed text joins one block.
  if (line.kind === "output" && last?.kind === "output") {
    ccLines.value = [...lines.slice(0, -1), { ...last, text: last.text + line.text }];
  } else {
    ccLines.value = [...lines, line].slice(-2000);
  }
}
export interface Problem { text: string; source: string; span?: [number, number] }
export const problems = signal<Problem[]>([]);
export const log = signal<LogLine[]>([]);
export const activity = signal<ActivityEntry[]>([]);
export const outline = signal<OutlineEntry[]>([]);
export const unboundReport = signal<UnboundReport>({ parameters: [], commands: [], reporters: [], chart: [] });
export const unboundTrayOpen = signal<boolean>(false);
/** The speed slider, 0 to 100. It starts in the middle, NetLogo's normal speed (one view frame a
 * tick at the view's frame rate), as NetLogo opens every model; 100 runs without pacing. It paces
 * only interactive runs: experiments, headless runs and the speed tool never read it. */
export const speed = signal(50);
/** When the view is drawn during a run: after each iteration, after an iteration that ticked
 * (NetLogo's "on ticks"), or also while the code runs (NetLogo's "continuous", native engine). */
export type ViewUpdates = "iteration" | "ticks" | "continuous";
export const viewUpdates = signal<ViewUpdates>("ticks");
export const lastFrameTicks = signal<number | null>(null);

export type Inspected = { kind: "turtle"; who: number } | { kind: "patch"; x: number; y: number } | { kind: "globals" };
export const inspected = signal<Inspected | null>(null);
export interface Watch { reporter: string; values: number[]; text: string; ok: boolean }
export const watches = signal<Watch[]>([]);
export const pauseWhen = signal<string>("");
/** Why the last run paused on its "Pause when" condition, shown under the field. */
export const pauseNote = signal<string>("");

export function inspect(target: Inspected) {
  inspected.value = target;
  rightOpen.value = true;
}

export type ModelTab = "interface" | "info" | "code" | "flowchart" | "landscape" | "notebooks";

// ---- documents in the editor area ---------------------------------------------

export type Doc =
  | { id: "model"; kind: "model" }
  | { id: "project"; kind: "project" }
  | { id: "secrets"; kind: "secrets" }
  | { id: string; kind: "experiment"; name: string }
  | { id: string; kind: "sweep" } | { id: string; kind: "preset"; name?: string } | { id: string; kind: "part"; name: string }
  | { id: string; kind: "assignment" } | { id: string; kind: "submission"; path: string }
  | { id: string; kind: "data"; path: string }
  | { id: string; kind: "diff"; label: string; code: string }
  | { id: string; kind: "dashboard"; runId: number; name: string; dir?: string }
  | { id: string; kind: "calllog"; dir: string; run: number; name: string }
  | { id: "bridge"; kind: "bridge" } | { id: "behavior"; kind: "behavior" } | { id: "ecology"; kind: "ecology" } | { id: "equation"; kind: "equation" } | { id: "addhub"; kind: "addhub" } | { id: "newplace"; kind: "newplace" } | { id: "welcome"; kind: "welcome" } | { id: "library"; kind: "library" } | { id: string; kind: "notebook"; path: string } | { id: string; kind: "nls"; path: string } | { id: string; kind: "file"; path: string; how: "text" | "image" | "video" }
  | { id: string; kind: "gitdiff"; source: import("./project/git").GitDiffSource };

/** Unsent edits in the Agent behavior tab, by model id; they move with the model on Save As. */
export const behaviorDrafts = new DraftStore<{ breed: string; cfg: unknown }>();
export const docs = signal<Doc[]>([]);
export const activeDoc = signal<string>("model");
/** A second document shown beside the active one (one split). */
export const sideDoc = signal<string | null>(null);

export function openDoc(doc: Doc) {
  if (!docs.value.some((d) => d.id === doc.id)) docs.value = [...docs.value, doc];
  activeDoc.value = doc.id;
}

/** The open tabs, most recently active first, so closing the active one goes back to the one
 * before it. */
let tabOrder: string[] = [];
effect(() => { tabOrder = touch(tabOrder, activeDoc.value); });

export function closeDoc(id: string) {
  if (id === "model") return;
  docs.value = docs.value.filter((d) => d.id !== id);
  if (activeDoc.value === id) activeDoc.value = afterClose(tabOrder, id, docs.value.map((d) => d.id));
  tabOrder = tabOrder.filter((x) => x !== id);
  if (sideDoc.value === id) sideDoc.value = null;
}

/** Ctrl+W: closes the tab in front, as in VS Code. On the model's own tab it says how to
 * close the model instead of closing it. */
export function closeActiveTab() {
  const id = tabToClose(activeDoc.value, docs.value.map((d) => d.id));
  if (id) closeDoc(id);
  else showToast($t("state.ctrl_w_closes_a_tab_but"));
}

// ---- project ------------------------------------------------------------------------------

export interface ProjectView {
  dir: string; isProject: boolean; model: string; engine?: string | null; engineKind?: string | null;
  engineLabel?: { label: "verified" | "supported" | "netlogo-only"; reason: string; missing: string[] } | null;
  files: { path: string; role: string; description?: string | null; dictionary?: string | null; exists: boolean }[];
  required: string[]; optional: string[]; requirements?: string | null; interpreter?: string | null; source?: string | null;
}
export interface Finding { severity: "ok" | "warning" | "error"; subject: string; message: string }
export const project = signal<ProjectView | null>(null);
export const findings = signal<Finding[]>([]);
/** Why the project couldn't be read, so the Files panel shows text instead of waiting for ever. */
export const projectError = signal<string | null>(null);

export async function refreshProject() {
  const m = model.value;
  if (!m) { project.value = null; findings.value = []; projectError.value = null; return; }
  try {
    projectError.value = null;
    project.value = await invoke<ProjectView>("project_status", { id: m.id });
    findings.value = project.value.isProject ? await invoke<Finding[]>("project_check", { id: m.id }) : [];
    const checkProblems = findings.value
      .filter((f) => f.severity !== "ok")
      .map((f) => ({ text: `${f.subject}: ${f.message}`, source: f.severity === "error" ? "check" : "check (warning)" }));
    problems.value = [...problems.value.filter((p) => !p.source.startsWith("check")), ...checkProblems];
  } catch (e) {
    addLog("warning", `Project: ${errorText(e)}`);
    projectError.value = errorText(e);
  }
}
export const modelTab = signal<ModelTab>("interface");

// ---- layout -------------------------------------------------------------------------------

export type Activity = "model" | "files" | "search" | "experiments" | "results" | "llm" | "assistant" | "git";
/** Models for which the user clicked "Not ever" on the provider address prompt in this session. */
export const neverAskAddress = signal<string[]>([]);
// Closed until chosen (Classic); a remembered layout or Modern's mode opens it.
export const activityView = signal<Activity | null>(null);
export type BottomTab = "command" | "terminal" | "output" | "problems" | "log" | "activity";
export const sideDetached = signal(false);
export const rightDetached = signal(false);
export const bottomDetached = signal(false);
export const llmForceShown = signal(false);
export const bottomTab = signal<BottomTab>("command");
// Closed until something uses it: Ctrl+J or Ctrl+`, or the model printing or stopping on an
// error opens it.
export const bottomOpen = signal(false);
/** Whether the open model is a student's assignment, where the bottom panel stays shut. */
export const studentModel = signal(false);

/** Opens the bottom panel on `tab` when the model needs it to be seen, except for a student. */
function revealBottom(tab: BottomTab) {
  if (bottomOpen.value || studentModel.value) return;
  bottomTab.value = tab;
  bottomOpen.value = true;
}
export const rightOpen = signal(false);
export const viewPopped = signal(false);
export const paletteOpen = signal(false);
/** Whether Settings is open: `true` on the page last open, or a page's or a setting's id
 * (settings/settingspages.ts) to open on that page, scrolled to that setting. */
export const settingsOpen = signal<boolean | string>(false);
export const toast = signal<string | null>(null);

export function addLog(level: LogLine["level"], text: string) {
  if (level !== "info") invoke("ui_log", { level, text }).catch(() => {});
  log.value = [...log.value.slice(-499), { time: Date.now(), level, text }];
}

export function addActivity(text: string, actor = "user", change?: import("./assistant/approvals").Change) {
  activity.value = [...activity.value.slice(-499), { time: Date.now(), actor, text, change }];
}

/** A failed Save, kept on screen with its reason until it is dismissed or a Save works. */
export const saveFailure = signal<{ id: number; name: string; reason: string } | null>(null);

export function showToast(text: string) {
  toast.value = text;
  setTimeout(() => { if (toast.value === text) toast.value = null; }, 4000);
}

function report(e: unknown, what: string) {
  const text = `${what}: ${errorText(e)}`;
  addLog("error", text);
  showToast(text);
}

/** A save that failed: the Log line as before, and the banner with the reason and Save As…. */
function reportSaveFailure(e: unknown, m: { id: number; name: string }) {
  const reason = errorText(e);
  addLog("error", `Can't save: ${reason}`);
  saveFailure.value = { id: m.id, name: m.name, reason };
}

// ---- actions ------------------------------------------------------------------------------

export async function init() {
  appInfo.value = await ipc.appInfo();
  // Without an answer (the mock engine in a browser) no gated entry shows.
  buildFeatures.value = await ipc.buildFeatures().catch(() => []);
  settings.value = await ipc.settingsGet();
  await loadCustomThemes();
  window.matchMedia?.("(prefers-color-scheme: dark)").addEventListener?.("change", refreshTheme);
  engine.value = await ipc.engineStatus();
  on("engine", (s) => { engine.value = s; addLog(s.state === "failed" ? "error" : "info", `Engine: ${s.state}${s.error ? ` (${s.error})` : ""}`); });
  on("model-user-request", (e) => { void answerUser(e); });
  on("model-output", (e) => {
    if (e.model !== model.value?.id) return;
    if (e.outputArea) output.value = (output.value + e.text).slice(-200_000);
    else { addCc({ kind: "output", text: e.text }); revealBottom("command"); }
  });
  on("model-monitors", (e) => {
    if (e.model !== model.value?.id) return;
    const next: Record<number, { text: string; error: boolean }> = {};
    for (const v of e.values) next[v.index] = { text: v.text, error: v.error };
    monitors.value = next;
    noteTicks(e.ticks);
    ticks.value = e.ticks;
  });
  // A command or the model's code set a variable a widget shows: the widget follows, as in NetLogo.
  // A slider being dragged keeps the position under the pointer until it is let go (its own state).
  on("model-widget-values", (e) => {
    const m = model.value;
    if (!m || e.model !== m.id) return;
    const widgets = withWidgetValues(m.widgets, e.values);
    if (widgets !== m.widgets) model.value = { ...m, widgets };
  });
  on("model-plots", (e) => {
    if (e.model !== model.value?.id) return;
    plotData.value = applyPlots(plotData.value, e.full, e.plots);
  });
  on("model-ticks", (e) => { if (e.model === model.value?.id) { noteTicks(e.ticks); ticks.value = e.ticks; } });
  on("model-run", (e) => {
    if (e.model !== model.value?.id) return;
    running.value = e.running ? { button: e.button ?? null } : null;
    runEnd.value = e.running ? null : { reason: e.reason ?? null, ticks: e.ticks ?? null };
    // A run of an experiment run again stops at its own stop condition, not at "Pause when".
    if (!e.running && e.reason === "condition" && !replaying.value) {
      const text = `Paused: "${pauseWhen.value.trim()}" became true`;
      pauseNote.value = text;
      addLog("info", text);
      showToast(text);
    }
    if (!e.running) {
      if (e.error) {
        const text = `Runtime error: ${e.error.message}${e.error.detail ? ` (${e.error.detail})` : ""}`;
        problems.value = [...problems.value, { text, source: "run" }];
        revealBottom("problems");
        addLog("error", text);
        showToast(text);
      }
    }
  });
  on("model-speed", (e) => {
    if (model.value?.id === e.model) speed.value = e.speed;
  });
  on("model-widgets", async (e) => {
    const m = model.value;
    if (!m || e.model !== m.id) return;
    const widgets = await ipc.widgets(m.id);
    model.value = { ...m, widgets };
    dirty.value = true;
    addActivity("Rename changed widgets or experiments");
    void refreshUnbound();
  });
  on("model-error", (e) => { if (e.model === model.value?.id) report(e.error, "Command"); });
  // Closing the window saves what is still waiting (answers typed a moment ago) first.
  void listen("app-closing", () => {
    void flushSaves().catch(() => 0).finally(() => { void invoke("app_close").catch(() => {}); });
  }).catch(() => {});
  const first = await ipc.startupModel();
  startupFile.value = first ?? null;
  if (first) {
    const tryOpen = () => {
      // A double-clicked Logos submission (*.lgs): checking one needs the assignment's model open,
      // so say what to do instead of failing to open it as a model.
      if (/\.lgs$/i.test(first)) {
        showToast(`${fileStem(first)}.lgs is a Logos submission. Open the assignment's model (File > Open model), then File > Check a Logos submission and choose it.`);
        return true;
      }
      if (engine.value.state === "ready") { void openModel(first); return true; }
      return engine.value.state === "failed" || engine.value.state === "notFound";
    };
    if (!tryOpen()) {
      const timer = setInterval(() => { if (tryOpen()) clearInterval(timer); }, 300);
    }
  }
}

/** The file Logos was started with, if any (a double-clicked .lga, say). */
export const startupFile = signal<string | null>(null);

// ---- saving a student's work as they type ----------------------------------------------

/** Saves waiting to be made, by field: an answer typed a moment ago is saved after a short pause,
 * on leaving its field, on Ctrl+S, and before the window closes. */
const waitingSaves = new Map<string, () => Promise<void>>();
/** When the student's work was last saved, and whether a save is waiting. */
export const workSaved = signal<{ at: number | null; waiting: boolean; failed: boolean }>({ at: null, waiting: false, failed: false });

/** Puts the save of field `key` in the queue (`save`), or takes it out (`null`). */
export function waitSave(key: string, save: (() => Promise<void>) | null) {
  if (save) waitingSaves.set(key, save);
  else waitingSaves.delete(key);
  workSaved.value = { ...workSaved.value, waiting: waitingSaves.size > 0 };
}

/** Notes that a save of the student's work finished, or failed. */
export function noteSaved(ok = true) {
  workSaved.value = { at: ok ? Date.now() : workSaved.value.at, waiting: waitingSaves.size > 0, failed: !ok };
}

/** Makes every waiting save now; the number made. */
export async function flushSaves(): Promise<number> {
  const all = [...waitingSaves.values()];
  waitingSaves.clear();
  for (const save of all) {
    try { await save(); } catch { noteSaved(false); }
  }
  workSaved.value = { ...workSaved.value, waiting: waitingSaves.size > 0 };
  return all.length;
}

export async function openModelDialog(defaultPath?: string) {
  const path = await openDialog({
    multiple: false, directory: false, defaultPath,
    filters: [
      { name: "NetLogo models and Logos assignments (*.nlogox, *.nlogo, *.lga)", extensions: ["nlogox", "nlogo", "lga"] },
      { name: "NetLogo models (*.nlogox, *.nlogo)", extensions: ["nlogox", "nlogo"] },
      { name: "Logos assignment (*.lga)", extensions: ["lga"] },
    ],
  });
  if (typeof path === "string") await openModel(path);
}

/** The model being opened, and since when: the window says so, and the open buttons wait
 * (a large model takes 20 to 35 s on NetLogo). */
export const opening = signal<{ name: string; since: number } | null>(null);

/** A model's name from its path: the file name without its extension. */
export const fileStem = (path: string) => (path.split(/[\\/]/).pop() ?? path).replace(/\.[^.]+$/, "");

export async function openModel(path: string) {
  if (opening.value) {
    showToast(`Still opening ${opening.value.name}…`);
    return;
  }
  if (model.value) {
    // A refused open always says why: never a dialog that closes and nothing after it.
    let closed = false;
    try { closed = await closeModel(fileStem(path)); } catch (e) { closeRefusal = errorText(e); }
    if (!closed) {
      showToast(openRefusedMessage(fileStem(path), closeRefusal));
      return;
    }
  }
  opening.value = { name: fileStem(path), since: Date.now() };
  try {
    await openModelNow(path);
  } finally {
    opening.value = null;
  }
}

/** True while a new model is being put in place of the open one (its question about unsaved changes may be up). */
let replacing = false;

/** Makes a model with `make`, a host command this build may not have yet, and puts it in place of the open one.
 *  The open model is closed only after the new one exists: a host without the command, a failure, or a close the
 *  user refuses leaves it as it was (and a refused close closes the new one again). `name` names the new model
 *  for the question about unsaved changes, `command` and `what` say what is missing if the host lacks it, and
 *  `fail` starts the words for any other failure. The new model's view, or null when nothing changed. */
/** Why the last `replaceModelWith` made no model, in the host's words; the New place page shows it on the failed row. */
export const makeFailure = signal<string | null>(null);

async function replaceModelWith(o: {
  name: string; command: string; what: string; fail: string; refused: (reason: string) => string;
  make: () => Promise<ModelView>;
}): Promise<ModelView | null> {
  makeFailure.value = null;
  if (opening.value || replacing) {
    makeFailure.value = `Logos is still opening ${opening.value?.name ?? o.name}. Wait a moment and press Build again.`;
    showToast(`Still opening ${opening.value?.name ?? o.name}…`);
    return null;
  }
  if (hostLacks(o.command)) {
    makeFailure.value = notInThisBuild(o.what);
    showToast(notInThisBuild(o.what));
    return null;
  }
  replacing = true;
  try {
    let view: ModelView;
    opening.value = { name: o.name, since: Date.now() };
    try {
      view = await o.make();
    } catch (e) {
      if (noteMissing(e)) {
        addLog("error", `${o.fail}: the host has no ${o.command} command`);
        makeFailure.value = notInThisBuild(o.what);
        showToast(notInThisBuild(o.what));
      } else { makeFailure.value = errorText(e); report(e, o.fail); }
      return null;
    } finally {
      opening.value = null;
    }
    if (model.value) {
      let closed = false;
      try { closed = await closeModel(o.name); } catch (e) { closeRefusal = errorText(e); }
      if (!closed) {
        if (view.id !== model.value?.id) await ipc.close(view.id).catch(() => {});
        makeFailure.value = o.refused(closeRefusal);
        showToast(o.refused(closeRefusal));
        return null;
      }
    }
    loadView(view);
    observePart.value = null;
    observeRun.value = null;
    studentModel.value = false;
    return view;
  } finally {
    replacing = false;
  }
}

/** File > New model: a blank model, unsaved until Save As. The host makes it (`model_new`). */
export async function newModel(): Promise<void> {
  const view = await replaceModelWith({
    name: "Untitled", command: "model_new", what: "File › New model", fail: "Can't start a new model",
    refused: (reason) => `Didn't start a new model: ${reason}`,
    make: () => ipc.newModel(),
  });
  if (view) addActivity("Started a new model");
}

/** Whether the place picker (File > New model from a place…) is open. */
export const placePickerOpen = signal(false);

/** The tip on New model from a place while it is off. */
export const PLACE_COMING = "Coming soon";

/** Whether File > New model from a place… can be used: the host says it has `model_new_from_place` (the build
 *  feature `model-new-from-place`) and hasn't been found without it. */
export const placeAvailable = (): boolean => featureOn("model-new-from-place") && !hostLacks("model_new_from_place");

/** File > New model from a place…: the host writes a model for the box at `path` (`model_new_from_place`), and it opens on
 *  the Landscape tab, where the Map shows the place. Like New model, it replaces the open model only once it exists. True when it was made. */
export async function newModelFromPlace(path: string, area: import("./newplace/placelogic").PlaceArea, patchSizeM: number): Promise<boolean> {
  const view = await replaceModelWith({
    name: fileStem(path), command: "model_new_from_place", what: "File › New model from a place", fail: "Can't make a model from this place",
    refused: (reason) => `Made ${path}, but didn't open it: ${reason}`,
    make: () => ipc.newFromPlace(path, area, patchSizeM),
  });
  if (!view) return false;
  modelTab.value = "landscape";
  settings.value = await ipc.settingsGet().catch(() => settings.value);
  addActivity(`Started ${view.name} from a place`);
  return true;
}

async function openModelNow(path: string) {
  // A Logos assignment unpacks beside itself into a project folder; its model opens from there,
  // on the Experiments panel with the assignment's card in front.
  const lga = /\.lga$/i.test(path);
  if (lga) {
    try {
      const a = await invoke<{ model: string; title: string; reopened: boolean; folder: string }>("assignment_open", { path });
      addActivity(a.reopened ? `Opened the assignment ${a.title} again, in ${a.folder}` : `Unpacked the assignment ${a.title} into ${a.folder}`);
      path = a.model;
    } catch (e) {
      showToast(`Can't open the assignment: ${typeof e === "object" && e && "message" in e ? (e as { message: string }).message : String(e)}`);
      return;
    }
  }
  try {
    const view = await ipc.open(path);
    loadView(view);
    // A new model has no part open yet; setting it refreshes the locks.
    observePart.value = null;
    observeRun.value = null;
    if (openPart.value === null) void refreshAssignmentLocks();
    else openPart.value = null;
    const assignment = lga || await isAssignment(view.id);
    studentModel.value = assignment && !instructorMode.value;
    if (assignment) {
      activityView.value = "experiments";
      // The Command Center and the logs are a modeller's; a student starts without them.
      if (lga) bottomOpen.value = false;
      // The part open when it was last closed opens again.
      const last = (settings.value.assignmentOpen as Record<string, OpenWork> | undefined)?.[view.path];
      if (last) reopenWork.value = last;
    }
    void checkRecovery(view.id, view.name);
    // Loaded when needed: the export's module imports this one.
    void import("./export/exportmodel").then((x) => x.offerRestore(view.id));
    settings.value = await ipc.settingsGet();
    addActivity(`Opened ${view.name}`);
  } catch (e) {
    const err = e as { message?: string; detail?: string };
    if (err?.message === "legacy" && err.detail) {
      opening.value = null;
      const ok = await ask(
        `${path} is a model saved before NetLogo 7. Logos converts a copy to the .nlogox format through NetLogo and leaves the original unchanged.\n\nThe converted copy will be saved as:\n${err.detail}`,
        { title: "Convert this model?", kind: "info", okLabel: "Convert", cancelLabel: "Cancel" },
      );
      if (!ok) return;
      try {
        const r = await ipc.convert(path, err.detail);
        problems.value = r.warnings.map((w) => ({ text: `Conversion: ${w}`, source: "convert" }));
        addActivity(`Converted ${path} (${r.sourceVersion}) to ${r.outputPath}`);
        opening.value = { name: fileStem(r.outputPath), since: Date.now() };
        await openModelNow(r.outputPath);
        if (r.warnings.length) bottomTab.value = "problems";
      } catch (ce) {
        report(ce, "Conversion failed");
      }
      return;
    }
    report(e, "Can't open the model");
  }
}

/** What was open in an assignment: a part's page or its experiment. */
export interface OpenWork { kind: "part" | "experiment"; name: string }
/** The work to open again once the assignment's experiments are read. */
export const reopenWork = signal<OpenWork | null>(null);

async function isAssignment(id: number): Promise<boolean> {
  try { return (await invoke<unknown>("assignment_view", { id })) !== null; } catch { return false; }
}

/** Remembers which part (or its experiment) is open in the assignment at `path`, to open it again. */
export function rememberOpenWork(path: string, work: OpenWork) {
  const all = { ...((settings.value.assignmentOpen as Record<string, OpenWork> | undefined) ?? {}) };
  if (all[path]?.kind === work.kind && all[path]?.name === work.name) return;
  delete all[path];
  // The last few assignments only.
  const kept = Object.entries(all).slice(-19);
  void saveSettings({ assignmentOpen: Object.fromEntries([...kept, [path, work]]) }).catch(() => {});
}

function loadView(view: ModelView) {
  // The host sends the plots when the view attaches; a reload of the same model keeps them.
  if (model.value?.id !== view.id) {
    void import("./datastep/connectelev").then((m) => m.connectElevationIfPending(view.id));
    clearPlots();
    // A model opened while the slider is somewhere else runs at the speed the slider shows.
    if (speed.value !== 50) void ipc.speed(view.id, speed.value).catch(() => {});
  }
  infoOrigins.opened(view.id, view.path, view.info);
  model.value = view;
  dirty.value = view.dirty;
  notApplied.value = false;
  running.value = null;
  monitors.value = {};
  output.value = "";
  ccLines.value = [];
  ticks.value = null;
  setupMark.value = null;
  runEnd.value = null;
  runSeed.value = null;
  seedField.value = "";
  problems.value = view.errors.map((e) => ({ text: withLocation(e.message, model.value?.code ?? "", e.detail ? undefined : e.span), source: e.detail || "code", span: e.detail ? undefined : e.span }));
  if (!view.compiled) {
    modelTab.value = "code";
    bottomTab.value = "problems";
  }
  refreshOutline();
  docs.value = [{ id: "model", kind: "model" }];
  activeDoc.value = "model";
  refreshProject();
  document.title = `${view.name} - Logos`;
}

export async function refreshOutline() {
  const m = model.value;
  if (!m) return;
  try { outline.value = await ipc.outline(m.id); } catch { outline.value = []; }
  await refreshUnbound();
}

export async function refreshUnbound() {
  const m = model.value;
  if (!m) {
    unboundReport.value = { parameters: [], commands: [], reporters: [], chart: [] };
    return;
  }
  try {
    unboundReport.value = await ipc.inferUnbound(m.id);
  } catch {
    unboundReport.value = { parameters: [], commands: [], reporters: [], chart: [] };
  }
}

/** Checks before a model closes, by its path; one that returns false keeps the model open
 * (a sweep still running asks first). */
export const closeGuards: ((path: string) => Promise<boolean>)[] = [];

/** Why the last `closeModel` kept the model open, for the toast of the open it stopped. */
let closeRefusal = "";

/** Closes the open model; false keeps it open (`closeRefusal` says why). `next` names the model
 *  about to open, for the question about unsaved changes. */
export async function closeModel(next?: string): Promise<boolean> {
  const m = model.value;
  if (!m) return true;
  closeRefusal = `${m.name} stays open.`;
  for (const guard of closeGuards) if (!(await guard(m.path))) {
    closeRefusal = `${m.name} is still busy (a run or a sweep that was asked about); it stays open.`;
    return false;
  }
  // Proposed chart edits are kept only while the model is open, on any of its charts.
  const charts = await invoke<{ name: string }[]>("flow_charts", { id: m.id }).catch(() => []);
  let n = 0;
  for (const c of charts ?? []) {
    const waiting = await invoke<{ items: unknown[] } | null>("flow_proposals", { id: m.id, chart: c.name }).catch(() => null);
    n += waiting?.items.length ?? 0;
  }
  if (n > 0) {
    const close = await ask(`${n === 1 ? "1 chart edit the assistant proposed waits" : `${n} chart edits the assistant proposed wait`} on the Flowchart. Closing the model drops ${n === 1 ? "it" : "them"}; the chat notes what was dropped.`, {
      title: "Proposed chart edits", kind: "warning", okLabel: "Close", cancelLabel: "Keep open",
    });
    if (!close) { closeRefusal = `you chose to keep ${m.name} open.`; return false; }
  }
  if (dirty.value) {
    // Save / Don't save / Cancel, drawn by Logos so the keys work (Enter saves, Escape cancels).
    const r = await confirmDialog({
      title: "Save changes first?", message: unsavedOpenMessage(m.name, next),
      okLabel: "Save", altLabel: "Don't save", cancelLabel: "Cancel",
    });
    if (!r.ok && !r.alt) { closeRefusal = `you chose to keep ${m.name} open, with its changes.`; return false; }
    const failedBefore = saveFailure.value;
    if (r.ok && !(await saveModel())) {
      // A new model's Save is a Save As, whose dialog can be cancelled: then nothing above says why.
      closeRefusal = saveFailure.value && saveFailure.value !== failedBefore
        ? `${m.name} could not be saved, so it stays open with its changes (the message above says why).`
        : `${m.name} wasn't saved, so it stays open with its changes.`;
      return false;
    }
  }
  // Saving a new model is a Save As, which reopens it as another id (and the host closes the old one):
  // the model to close is the one open now.
  const cur = model.value ?? m;
  try { await ipc.close(cur.id); } catch { /* the engine may be gone */ }
  for (const id of new Set([m.id, cur.id])) {
    infoOrigins.closed(id);
    behaviorDrafts.forget(id);
  }
  // A failed save's banner belongs to this model; its Save As… would save the next one.
  saveFailure.value = null;
  model.value = null;
  clearPlots();
  running.value = null;
  docs.value = [];
  project.value = null; projectError.value = null;
  document.title = "Logos";
  return true;
}

/** Saves the model; `also` names what else was saved with it ("your answers and "). */
/** Saves the open model; true when it was saved. */
export async function saveModel(also = ""): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  // A new model has no file yet.
  if (!m.path) return saveModelAs();
  try {
    await ipc.save(m.id);
    dirty.value = false;
    // The file is ours again: a change on disk not yet answered is replaced.
    if (diskChange.value?.id === m.id) diskChange.value = null;
    saveFailure.value = null;
    addActivity(`Saved ${also}${m.name}`);
    showToast(`Saved ${also}${m.name}`);
    return true;
  } catch (e) {
    reportSaveFailure(e, m);
    return false;
  }
}

/** Models saved as a copy, by the copy's path: what each was copied from. */
export const copies = new CopyRegistry();

/** Save As: the open model, unsaved edits and all, goes to a new .nlogox file, which becomes
 *  the open model; the old file is left as it was. `defaultPath` is where the dialog starts
 *  (the model's own path unless given). True when it was saved. */
export async function saveModelAs(defaultPath?: string): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  let path = await saveDialog({ defaultPath: defaultPath ?? (m.path || `${m.name}.nlogox`), filters: [{ name: "NetLogo models", extensions: ["nlogox"] }] });
  if (!path) return false;
  if (!/\.[^\\/.]+$/.test(path)) path += ".nlogox";
  try {
    const view = await ipc.saveAs(m.id, path);
    if (view.id === m.id) dirty.value = false;
    else {
      copies.record(view.path, m.path);
      infoOrigins.moved(m.id, view.id, view.path);
      // The tool tabs and what was typed in them go with the model.
      const keep = afterSaveAs(docs.value, activeDoc.value, sideDoc.value, m.path, view.path);
      behaviorDrafts.rekey(m.id, view.id);
      loadView(view);
      docs.value = keep.docs;
      activeDoc.value = keep.active;
      sideDoc.value = keep.side;
      settings.value = await ipc.settingsGet();
    }
    saveFailure.value = null;
    addActivity(`Saved ${m.name} as ${view.path}`);
    showToast(`Saved as ${view.name}`);
    return true;
  } catch (e) {
    reportSaveFailure(e, m);
    return false;
  }
}

/** Before work that saves the model or writes beside it (`what`: "run this experiment", say):
 *  a model that can't be saved where it is, such as one from NetLogo's Models Library, gets
 *  the offer of a copy in a folder of the user's, which opens in its place. True when the open
 *  model, the copy if one was made, can be written now. */
export async function ensureWritable(what: string): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  if (!m.readOnly) return true;
  const r = await confirmDialog({
    title: "This model is read-only",
    message: readOnlyMessage(m.name, what),
    okLabel: "Save a copy…",
    cancelLabel: "Not now",
  });
  if (!r.ok) return false;
  const dir = await documentDir().catch(() => null);
  if (!(await saveModelAs(copyPath(m.path, dir)))) return false;
  return !!model.value && !model.value.readOnly;
}

/** A write that failed because the model is in a read-only place (`isWriteDenied`): Save As to
 *  a copy in the user's documents folder, then `retry` there. The copy replaces the open model,
 *  with its changes, and closes the tool tabs, so `reopen` names the tab to bring back. True
 *  when the copy was made. */
export async function saveCopyThenRetry(retry: () => Promise<void>, reopen?: Doc): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  const dir = await documentDir().catch(() => null);
  if (!(await saveModelAs(copyPath(m.path, dir)))) return false;
  try { await retry(); } catch (e) { report(e, "Saved the copy, but it still failed"); }
  if (reopen) openDoc(reopen);
  return true;
}

/** Reopens the open model on NetLogo, through the bridge, after a run on the native engine
 *  stopped where NetLogo would not. The world starts afresh from the file; unsaved
 *  edits are kept, and edited code runs once applied. True when it reopened. */
export async function reopenOnNetLogo(): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  try {
    const view = await ipc.reopenNetlogo(m.id);
    if (view.id !== m.id) {
      infoOrigins.moved(m.id, view.id, view.path);
      loadView(view);
      if (view.dirty) notApplied.value = (await ipc.setCode(view.id, view.code)).notApplied;
    }
    addActivity(`Reopened ${m.name} on NetLogo`);
    showToast(`${m.name} now runs on NetLogo. Press setup to start.`);
    return true;
  } catch (e) {
    report(e, "Can't reopen on NetLogo");
    return false;
  }
}

// ---- observation parts ---------------------------------------------------------------

/** The observation part open, by name: the Interface tab's Snapshot button takes its snapshots. */
export const observePart = signal<string | null>(null);
/** Bumped when a snapshot is taken, so the part's page reads it. */
export const observationVersion = signal(0);
/** The run since the model was last set up while an observation part was open: the seed Logos
 * fixed, the settings at setup, the setup and go code, and what changed since, for re-running. */
export const observeRun = signal<{ seed: number; settings: { name: string; value: string }[]; setup: string; go: string; log: LogEvent[] } | null>(null);

/** Puts each of `values` (NetLogo literals) on the Interface tab, as an observation part holds
 * them, without asking: the part sets them, as an experiment sets its own. */
export async function holdValues(values: { name: string; value: string }[]) {
  for (const v of values) {
    const m = model.value;
    if (!m) return;
    const index = m.widgets.findIndex((w) => "variable" in w.data && w.data.variable.toLowerCase() === v.name.toLowerCase());
    if (index < 0) continue;
    const d = m.widgets[index].data;
    const literal = v.value.trim();
    let value: WidgetValue | null = null;
    if (d.kind === "slider" && Number(literal) !== d.value && Number.isFinite(Number(literal))) value = { kind: "number", value: Number(literal) };
    if (d.kind === "switch" && (literal === "true") !== d.on) value = { kind: "bool", value: literal === "true" };
    if (d.kind === "chooser") {
      const i = d.choices.findIndex((c) => c.code.trim() === literal);
      if (i >= 0 && i !== d.current) value = { kind: "choice", value: i };
    }
    if (d.kind === "input") {
      const text = d.inputType === "number" || d.inputType === "color" ? literal : literal.replace(/^"|"$/g, "");
      if (text !== d.value) value = { kind: "text", value: text };
    }
    if (!value) continue;
    try {
      await ipc.setValue(m.id, index, value);
      const widgets = m.widgets.slice();
      const w = widgets[index].data;
      if (w.kind === "slider" && value.kind === "number") widgets[index] = { ...widgets[index], data: { ...w, value: value.value } };
      if (w.kind === "switch" && value.kind === "bool") widgets[index] = { ...widgets[index], data: { ...w, on: value.value } };
      if (w.kind === "chooser" && value.kind === "choice") widgets[index] = { ...widgets[index], data: { ...w, current: value.value } };
      if (w.kind === "input" && value.kind === "text") widgets[index] = { ...widgets[index], data: { ...w, value: value.value } };
      model.value = { ...m, widgets };
      dirty.value = true;
    } catch (e) { report(e, "Can't set the value"); }
  }
}

const firstWord = (src: string) => src.trim().split(/\s+/)[0]?.toLowerCase() ?? "";
const logEvent = (e: LogEvent) => { if (observeRun.value) observeRun.value = { ...observeRun.value, log: [...observeRun.value.log, e] }; };

export async function pressButton(index: number) {
  const m = model.value;
  if (!m) return;
  const w = m.widgets[index];
  try {
    // Logos fixes the seed at every setup (any tab), so a run can be made again exactly: a snapshot, or Keep this run in the 3D tab.
    // A seed drawn here is as random as NetLogo's own; a model whose setup sets its own seed still does, after this one.
    let seed: number | null = null;
    if (w?.data.kind === "button" && firstWord(w.data.source) === "setup") {
      // The run strip's seed field, when it holds one, replaces the drawn seed; the command sent is the same.
      const typed = parseSeed(seedField.value);
      if (typed.kind === "invalid") { showToast(`${$t("seed.label")}: ${$t(typed.problem)}`); return; }
      // The run's journal starts here, so Replay can make it again with its clicks and buttons (native engine).
      await ipc.journalStart(m.id).catch(() => {});
      seed = typed.kind === "seed" ? typed.seed : drawSeed();
      await ipc.command(m.id, `random-seed ${seed}`, "observer");
      runSeed.value = seed;
      setupMark.value = { model: m.id, done: false };
      runEnd.value = null;
    }
    if (observePart.value && w?.data.kind === "button") {
      const src = w.data.source.trim();
      if (firstWord(src) === "setup" && seed !== null) {
        const go = m.widgets.find((x) => x.data.kind === "button" && firstWord(x.data.source) === "go");
        observeRun.value = {
          seed, setup: src, go: go && go.data.kind === "button" ? go.data.source.trim() : "go",
          settings: shownGlobals(m.widgets).map((g) => ({ name: g.name, value: g.value })), log: [],
        };
      } else if (firstWord(src) !== "go") {
        logEvent({ tick: ticks.value ?? 0, kind: "press", name: w.display || src.split("\n")[0], value: w.data.agentKind === "Observer" ? src : "" });
      }
    }
    await ipc.press(m.id, index);
    if (seed !== null) setupMark.value = { model: m.id, done: true };
    if (w?.data.kind === "button") addActivity(`Pressed ${w.display || w.data.source.trim().split("\n")[0]}`);
  } catch (e) {
    report(e, "Button");
  }
}

/** A run of an experiment being run again on the Interface tab: watched, or for the
 * pictures its part asks for. The Interface tab says which, with its setting and seed. */
export const replaying = signal<{ experiment: string; run: number; about: string; why: "watch" | "pictures"; alongside?: boolean } | null>(null);

/** For a model opened from a Logos assignment: the settings its parts lock, and those
 * unlocked on the Interface tab ("Enable anyway"). */
export const assignmentLocks = signal<{ locked: { name: string; value: string; preset: string }[]; unlocked: { name: string; at: string }[] }>({ locked: [], unlocked: [] });

/** The experiment of the assignment's part last opened: the Interface tab greys what that part
 * locks, as the student's choice makes it, not every part's locks together. */
export const openPart = signal<string | null>(null);

export async function refreshAssignmentLocks() {
  const m = model.value;
  if (!m) { assignmentLocks.value = { locked: [], unlocked: [] }; return; }
  try { assignmentLocks.value = await invoke("assignment_locks", { id: m.id, experiment: openPart.value }); } catch { assignmentLocks.value = { locked: [], unlocked: [] }; }
  await holdInWorld();
}

/** The values the world holds for the open part, by variable, in the model they were set in. */
let heldInWorld: { id: number; values: Map<string, string> } = { id: -1, values: new Map() };

/** Sets the world's globals to what the open part holds them at, so a student who presses
 * setup and go on the Interface tab runs the part's model, as its experiment does. Only the world
 * changes: the model file keeps its own values, so the assignment's model is unchanged. Settings
 * no longer held go back to the model's values. */
async function holdInWorld() {
  const m = model.value;
  if (!m) return;
  if (heldInWorld.id !== m.id) heldInWorld = { id: m.id, values: new Map() };
  const want = new Map<string, string>();
  for (const l of assignmentLocks.value.locked) {
    if (!assignmentLocks.value.unlocked.some((u) => u.name.toLowerCase() === l.name.toLowerCase())) want.set(l.name.toLowerCase(), l.value);
  }
  const own = new Map(globalsOf(m.widgets).map((g) => [g.name.toLowerCase(), g.value]));
  const commands: string[] = [];
  for (const [name, value] of want) {
    if (heldInWorld.values.get(name) !== value && own.has(name)) commands.push(`set ${name} ${value}`);
  }
  for (const name of heldInWorld.values.keys()) {
    if (!want.has(name) && own.has(name)) commands.push(`set ${name} ${own.get(name)}`);
  }
  heldInWorld = { id: m.id, values: new Map([...want].filter(([n]) => own.has(n))) };
  if (commands.length) {
    try { await ipc.command(m.id, commands.join(" "), "observer"); } catch (e) { addLog("warning", `Holding the part's values: ${errorText(e)}`); }
  }
}

/** The interface's globals as the world has them: the model's values, with those the open part
 * holds (what a snapshot or an observation's setup records). */
export function shownGlobals(widgets: ModelView["widgets"]): { name: string; kind: string; value: string }[] {
  return globalsOf(widgets).map((g) => {
    const l = interfaceLock(g.name);
    return l ? { ...g, value: l.value } : g;
  });
}
openPart.subscribe(() => { void refreshAssignmentLocks(); });

/** The lock on `variable` on the Interface tab, unless it was unlocked there. */
export function interfaceLock(variable: string): { name: string; value: string; preset: string } | null {
  const v = variable.toLowerCase();
  const { locked, unlocked } = assignmentLocks.value;
  if (unlocked.some((u) => u.name.toLowerCase() === v)) return null;
  return locked.find((l) => l.name.toLowerCase() === v) ?? null;
}

export async function setWidgetValue(index: number, value: WidgetValue) {
  const m = model.value;
  if (!m) return;
  // A setting the assignment locks asks first, and the unlock is recorded.
  const target = m.widgets[index];
  const lock = target && "variable" in target.data ? interfaceLock(target.data.variable) : null;
  if (lock) {
    const ok = await ask(
      `${lock.name} is locked at ${lock.value} by the assignment (preset ${lock.preset}). Changing it deviates from the assignment. ` +
        "If you enable it, the change is recorded, and every report, notebook and submission made afterwards lists it.",
      { title: "Locked by the assignment", kind: "warning", okLabel: "Enable anyway", cancelLabel: "Cancel" },
    );
    if (!ok) { model.value = { ...m }; return; }
    try {
      await invoke("assignment_unlock_interface", { id: m.id, variable: lock.name });
      addActivity(`Unlocked ${lock.name} on the Interface tab, deviating from the assignment`);
      await refreshAssignmentLocks();
    } catch (e) { showToast(String((e as { message?: string })?.message ?? e)); return; }
  }
  try {
    await ipc.setValue(m.id, index, value);
    dirty.value = true;
    const w = m.widgets[index];
    if (w && "variable" in w.data) {
      const shown = value.kind === "choice" && w.data.kind === "chooser" ? w.data.choices[value.value]?.label : value.value;
      addActivity(`Set ${w.data.variable} to ${shown}`);
    }
    // Keep the widget model in step, so redraws show the new value.
    const widgets = withWidgetValues(m.widgets, [{ index, value }]);
    const d = m.widgets[index].data;
    model.value = { ...m, widgets };
    if (observeRun.value && "variable" in d) {
      const g = globalsOf(widgets).find((x) => x.name === d.variable);
      if (g) logEvent({ tick: ticks.value ?? 0, kind: "set", name: g.name, value: g.value });
    }
  } catch (e) {
    report(e, "Can't set the value");
  }
}

export async function runCommand(source: string, agents: string) {
  const m = model.value;
  if (!m || !source.trim()) return;
  addCc({ kind: "input", text: source, agents });
  logEvent({ tick: ticks.value ?? 0, kind: "command", name: source, value: source });
  try {
    await ipc.command(m.id, source, agents);
    if (clearsWorld(source)) setupMark.value = null;
    addActivity(`Ran ${agents === "observer" ? "" : agents + " "}command: ${source}`);
  } catch (e) {
    const t = errorText(e);
    addCc({ kind: "error", text: t });
    addLog("error", t);
  }
}

export async function stepModel() {
  const m = model.value;
  if (!m) return;
  try { await ipc.step(m.id); } catch (e) { report(e, "Step"); }
}

export async function stopModel() {
  const m = model.value;
  if (!m) return;
  try { await ipc.stop(m.id); } catch (e) { report(e, "Stop"); }
}

export async function setSpeed(v: number) {
  speed.value = v;
  const m = model.value;
  if (m) await ipc.speed(m.id, v).catch((e) => report(e, "Speed"));
}

/** The Code tab's typing on its way to the host (editor/codesync.ts); Apply sends it first. */
export const codeSync = createCodeSync((text) => setCode(text));

export async function setCode(code: string) {
  const m = model.value;
  if (!m) return;
  model.value = { ...m, code };
  const r = await ipc.setCode(m.id, code);
  dirty.value = r.dirty;
  notApplied.value = r.notApplied;
  history.value = { canUndo: r.canUndo, canRedo: r.canRedo };
  // A `; @widget-label` or `; @widget-color` line typed in the Code tab is no change to Apply, so the
  // widgets that show the label or color are read again here.
  if (labelsOf(m.code).join("\n") !== labelsOf(code).join("\n") || colorsOf(m.code).join("\n") !== colorsOf(code).join("\n")) {
    void ipc.widgets(m.id).then((widgets) => {
      const now = model.value;
      if (now && now.id === m.id) model.value = { ...now, widgets };
    }).catch(() => {});
  }
  void refreshUnbound();
}

/** The user's edit of the Info text, typed or pasted in the Info editor (only it calls this). */
export async function setInfo(info: string) {
  const m = model.value;
  if (!m) return;
  infoOrigins.typed(m.id, m.info, info);
  model.value = { ...m, info };
  const r = await ipc.setInfo(m.id, info);
  dirty.value = r.dirty;
  history.value = { canUndo: r.canUndo, canRedo: r.canRedo };
}

/** A sentence for each thing applying would remove from the world. */
export function describeLosses(losses: Loss[]): string[] {
  const lower = (n: string) => n.toLowerCase();
  return losses.map((l) => {
    switch (l.kind) {
      case "breed": return `The breed ${lower(l.name)} is gone: its ${l.agents ?? 0} turtles die.`;
      case "linkBreed": return `The link breed ${lower(l.name)} is gone: its ${l.agents ?? 0} links die.`;
      case "global": return `The global ${lower(l.name)} is gone, with its value.`;
      case "breedVariable": return `${lower(l.breed ?? "")} lose the variable ${lower(l.name)}.`;
      case "turtleVariable": return `Turtles lose the variable ${lower(l.name)}.`;
      case "patchVariable": return `Patches lose the variable ${lower(l.name)}.`;
      case "linkVariable": return `Links lose the variable ${lower(l.name)}.`;
      default: return `${l.kind} ${lower(l.name)} is removed.`;
    }
  });
}

/** Apply: installs the edited code in NetLogo the way its Check button does. The
 * world is kept; when the new code removes breeds or variables, Logos says what is lost and
 * asks first. A running model is stopped, as NetLogo does. */
export async function applyCode(opts: { quiet?: boolean } = {}) {
  const m = model.value;
  if (!m) return;
  try {
    // What was typed just before Apply is the code applied, and no send of it can come after
    // Apply to mark the code not applied again.
    await codeSync.flush();
    let check;
    try {
      check = await ipc.applyCheck(m.id);
    } catch (e) {
      // A compile error: shown in Problems, nothing applied.
      const err = e as AppError;
      problems.value = [{ text: withLocation(err.message ?? String(e), model.value?.code ?? "", err.span), source: "code", span: err.span }];
      bottomTab.value = "problems";
      showToast($t("state.the_code_has_errors_see_problems"));
      return;
    }
    if (check.losses.length > 0 && settings.value.confirmApply !== false) {
      const r = await confirmDialog({
        title: "Apply code changes",
        message: `Applying keeps the world, but the new code removes some of it:\n\n${describeLosses(check.losses).join("\n")}`,
        okLabel: "Apply", dontAsk: true,
      });
      if (!r.ok) return;
      if (r.dontAsk) await saveSettings({ confirmApply: false });
    }
    const view = await ipc.apply(m.id);
    model.value = { ...model.value!, widgets: view.widgets };
    notApplied.value = !view.compiled;
    problems.value = view.errors.map((e) => ({ text: withLocation(e.message, model.value?.code ?? "", e.detail ? undefined : e.span), source: e.detail || "code", span: e.detail ? undefined : e.span }));
    addActivity("Applied code changes");
    if (!opts.quiet || !view.compiled) showToast(applyToastText(view.compiled, view.errors, "Code applied", $t("state.the_code_has_errors_see_problems"), (x) => withLocation(x.message, model.value?.code ?? "", x.span)));
    if (!view.compiled) bottomTab.value = "problems";
    else appliedStamp.value += 1;
    refreshOutline();
  } catch (e) {
    report(e, "Apply failed");
  }
}

export async function chooseNetLogoFolder() {
  const path = await openDialog({ directory: true, multiple: false, title: "Choose the NetLogo 7.0.4 folder" });
  if (typeof path !== "string") return;
  try { engine.value = await ipc.engineSetHome(path); } catch (e) { await message(errorText(e), { kind: "error" }); }
}

export async function exportThemeFile(json: string, name: string) {
  return saveDialog({ defaultPath: `${name}.logos-theme.json`, filters: [{ name: "Logos theme", extensions: ["json"] }] })
    .then((p) => ({ path: p, json }));
}

