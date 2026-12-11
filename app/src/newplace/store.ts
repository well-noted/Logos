// The New place page's state, kept outside the component: it survives switching tabs, and Build goes on while the model
// it made replaces the open one (state.ts loadView closes every document tab; Build opens the page again).

import { batch, signal } from "@preact/signals";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { documentDir, homeDir } from "@tauri-apps/api/path";
import { invoke } from "@tauri-apps/api/core";
import { activeDoc, addLog, applyCode, closeDoc, docs, makeFailure, modelTab, openDoc, showToast } from "../state";
import { errorText } from "../ipc";
import { defaultModelName, patchFromSlider, sliderFromPatch, type EdgeText, type PlaceArea, type PlaceSummary } from "./placelogic";
import type { BuildPlan } from "../datastep/logic";
import type { DataSelection } from "../datastep/types";
import {
  applyProgress, buildRows, cancelRows, carryFile, dropFile, fileStem, filesForPlan, finishGets, folderPart, modelsBase, phaseOf, savePathIn, retryable, setRow, skipOpen, summaryOf, wantFor,
  withExtension, type BuildRow, type CarriedFile, type PendingAddFile, type StepId,
} from "./logic";
import { addFile, cancelGets, createModel, hostWords, startGets } from "./host";
import { newPlaceBuild, newPlaceStandalone } from "./hooks";
import { handOffBuild } from "../datastep/landstate";
import { newRun, type GetRun } from "../datastep/landlogic";
import { $t } from "../i18n";

const EMPTY: EdgeText = { west: "", south: "", east: "", north: "" };

export const step = signal<StepId>("where");
export const edges = signal<EdgeText>(EMPTY);
export const sliderPos = signal(sliderFromPatch(100));
export const summary = signal<(PlaceSummary & { key: string }) | null>(null);
/** Step 3's choices; null until the Data panel is first shown (then `defaultSelection` for the view in use). */
export const selection = signal<DataSelection | null>(null);
/** "Add my own file" entries carried until Build. */
export const carried = signal<CarriedFile[]>([]);
export const patchSizeM = () => patchFromSlider(sliderPos.value);
/** True while the Save window that Build opens is waiting for the user (it can sit behind this window). */
export const waitingForSave = signal(false);

export interface BuildState {
  plan: BuildPlan;
  rows: BuildRow[];
  path: string;
  modelName: string;
  modelId: number | null;
  /** The running download job. */
  job: number | null;
  /** A host call is in flight (create, a file, the Gets). */
  busy: boolean;
  area: PlaceArea;
  patchSizeM: number;
  placeLine: string;
  /** Pending files for the plan's copy rows. */
  files: PendingAddFile[];
}
export const build = signal<BuildState | null>(null);
export const buildPhase = () => (build.value ? phaseOf(build.value.rows, build.value.busy) : "ready");

const patch = (p: Partial<BuildState>) => { if (build.value) build.value = { ...build.value, ...p }; };
const rows = (f: (r: BuildRow[]) => BuildRow[]) => { if (build.value) build.value = { ...build.value, rows: f(build.value.rows) }; };

/** Starts over: a fresh page (after a hand-off, or Close). */
export function resetPage(): void {
  batch(() => {
    step.value = "where"; edges.value = EMPTY; sliderPos.value = sliderFromPatch(100); summary.value = null;
    selection.value = null; carried.value = []; build.value = null;
  });
}

export function carryEntry(entry: PendingAddFile, key: string): string | null {
  const r = carryFile(carried.value, entry, key);
  if (!r.ok) return r.message;
  carried.value = r.list;
  return null;
}
export const dropEntry = (name: string) => { carried.value = dropFile(carried.value, name); };

const SAVE_FOLDER_KEY = "logos.newplace.saveFolder";
/** The folder the user last chose in this page's Save window, if any. */
function lastSaveFolder(): string | null {
  try { return localStorage.getItem(SAVE_FOLDER_KEY); } catch { return null; }
}
function rememberSaveFolder(folder: string | null): void {
  try { if (folder) localStorage.setItem(SAVE_FOLDER_KEY, folder); } catch { /* storage unavailable: the next window starts in Documents */ }
}

/** The folder the Save window opens in when the user has not chosen one: "Logos models" inside Documents (made if needed). */
export const defaultFolder = signal<string | null>(null);
/** Words for the folder the Save window opens in, for the page. */
export const shownFolder = (): string => lastSaveFolder() ?? defaultFolder.value ?? "your Documents folder";
/** Finds (and makes) the default folder ahead of Build, so the page can name it. */
export const prepareFolder = (): void => { void startFolder(); };
async function startFolder(): Promise<string | null> {
  const last = lastSaveFolder();
  if (last) return last;
  const docsDir = modelsBase(await documentDir().catch(() => null), await homeDir().catch(() => null));
  if (!docsDir) return null;
  const made = await invoke<string>("models_folder", { base: docsDir }).catch(() => docsDir);
  defaultFolder.value = made;
  return made;
}

/** The folder part of a path, for telling the user where the model went. */
export const folderOf = (path: string): string => path.replace(/[\/][^\/]*$/, "") || path;

/** Keeps the page in front while Build goes on: loadView put the new model alone in the tabs. */
function showPage(): void {
  newPlaceStandalone.value = false;
  if (!docs.value.some((d) => d.id === "newplace")) openDoc({ id: "newplace", kind: "newplace" });
  else activeDoc.value = "newplace";
}

// ---- Build ------------------------------------------------------------------------------------------------------------------

/**
 * The one press. Asks where to save, then (a) makes the model (`model_new_from_place`), (b) copies the pending files
 * (`data_add_file`) and runs the chosen Gets, and (c) hands off to the Landscape tab when everything arrived. A
 * failure or a cancel stops on the page with Try again and Build without it.
 */
export async function startBuild(o: { plan: BuildPlan; area: PlaceArea; patchSizeM: number; placeLine: string; files: PendingAddFile[] }): Promise<void> {
  if (build.value?.busy) return;
  let picked: string | null;
  waitingForSave.value = true;
  try {
    const folder = await startFolder();
    picked = await saveDialog({ defaultPath: savePathIn(folder, defaultModelName(o.area)), filters: [{ name: "NetLogo models", extensions: ["nlogox"] }] });
  } catch (e) { waitingForSave.value = false; showToast(`Can't choose where to save: ${errorText(e)}`); return; }
  waitingForSave.value = false;
  if (!picked) { showToast($t("newplace.store.no_model_was_made_the_save")); return; }
  const path = withExtension(picked);
  rememberSaveFolder(folderPart(path));
  const modelName = fileStem(path);
  build.value = {
    plan: o.plan, rows: setRow(buildRows(o.plan, modelName), "create", { state: "running" }), path, modelName, modelId: null, job: null, busy: true,
    area: o.area, patchSizeM: o.patchSizeM, placeLine: o.placeLine, files: o.files,
  };
  step.value = "build";
  const id = await createModel(path, o.area, o.patchSizeM);
  if (id === null) {
    rows((r) => setRow(r, "create", { state: "failed", card: { title: "The model was not made.", text: `${makeFailure.value ?? "The host gave no reason."} The model was to be saved in ${folderOf(path)}. Your choices are kept: press Build to try again.` } }));
    patch({ busy: false });
    showPage();
    return;
  }
  build.value = { ...build.value!, modelId: id, rows: setRow(build.value!.rows, "create", { state: "done", progress: `${modelName}, saved in ${folderOf(path)}` }) };
  showPage();
  addLog("info", "datastep build state=model-created");
  await runParts(build.value.rows.filter((r) => r.kind !== "create").map((r) => r.id));
}

/** Copies the named files and runs the named Gets, then hands off when nothing is left open. */
async function runParts(ids: string[]): Promise<void> {
  const b = build.value;
  if (!b || b.modelId === null) return;
  patch({ busy: true });
  for (const f of b.files) {
    const id = `file:${f.summary.name}`;
    if (!ids.includes(id)) continue;
    rows((r) => setRow(r, id, { state: "running", card: null }));
    try {
      await addFile(b.modelId, f.path, f.layer);
      rows((r) => setRow(r, id, { state: "done", fraction: 1 }));
    } catch (e) {
      rows((r) => setRow(r, id, { state: "failed", card: { title: "Your file was not added.", text: hostWords(e, "add your own files") } }));
    }
  }
  const gets = b.plan.request.fetch.map((f) => f.id).filter((x) => ids.includes(x));
  if (gets.length) {
    rows((r) => r.map((x) => (gets.includes(x.id) ? { ...x, state: "waiting", card: null, fraction: null, progress: null } : x)));
    try {
      const run = await startGets(b.modelId, wantFor(b.plan, gets), (e) => rows((r) => applyProgress(r, e)));
      patch({ job: run.job });
      const done = await run.finished;
      rows((r) => finishGets(r, { cancelled: done.cancelled, failed: done.failed, written: done.written }));
    } catch (e) {
      const words = hostWords(e, "download land data");
      rows((r) => r.map((x) => (gets.includes(x.id) && x.state !== "done" ? { ...x, state: "failed", card: { title: `${x.title.replace(/^Get /, "")} could not be downloaded.`, text: words } } : x)));
    }
  }
  patch({ busy: false, job: null });
  if (buildPhase() === "done") handOff();
}

/** Cancel during the Gets: the host stops after what it is writing; nothing half-finished is kept. */
export async function cancelBuild(): Promise<void> {
  const b = build.value;
  if (!b || b.job === null) return;
  rows(cancelRows);
  addLog("info", "datastep fetch state=cancelled");
  await cancelGets(b.job);
}

/** Try again / Get again: the failed and cancelled rows (or one). A failed create starts Build again. */
export async function retry(id?: string): Promise<void> {
  const b = build.value;
  if (!b || b.busy) return;
  if (b.modelId === null) {
    await startBuild({ plan: b.plan, area: b.area, patchSizeM: b.patchSizeM, placeLine: b.placeLine, files: b.files });
    return;
  }
  await runParts(id ? [id] : retryable(b.rows).map((r) => r.id));
}

/** Build without it: the world is made with what arrived; the missing parts are named on the World card. */
export function buildWithout(): void {
  rows(skipOpen);
  handOff();
}

/** (c) The model is ready: the Landscape tab, with what was made for its World card (it reads `newPlaceBuild`). */
export function handOff(): void {
  const b = build.value;
  if (!b || b.modelId === null) return;
  const s = summaryOf(b.rows, b.modelName);
  newPlaceBuild.value = {
    ...s, modelName: b.modelName, modelPath: b.path, modelId: b.modelId, rows: b.rows, era: b.plan.request.era, placeLine: b.placeLine, at: Date.now(),
  };
  // The Landscape tab's Build and World cards read the hand-off from landstate: the plan, and what the page's Gets did, so
  // nothing already got is got again.
  const getItems = b.plan.items.filter((i) => i.kind === "get");
  let run: GetRun | undefined;
  if (getItems.length) {
    const r = newRun(getItems);
    run = {
      ...r, finished: true,
      // Rows left out ("Build without it") are not part of the run: the World card names what is missing.
      rows: r.rows.filter((x) => b.rows.find((y) => y.id === x.id)?.state !== "skipped").map((x) => {
        const st = b.rows.find((y) => y.id === x.id)?.state;
        return { ...x, phase: st === "done" ? "done" as const : st === "cancelled" ? "cancelled" as const : "failed" as const };
      }),
    };
    if (run.rows.length === 0) run = undefined;
  }
  batch(() => {
    closeDoc("newplace");
    handOffBuild({ modelId: b.modelId!, name: b.modelName, request: b.plan.request, plan: b.plan, run });
    activeDoc.value = "model";
    modelTab.value = "landscape";
  });
  resetPage();
  showToast(s.toast);
  // The land code was written into the new model: compile it now, so the model opens ready (no red "Nothing named
  // ELEVATION" banner, no "Changes not applied"). A failure still shows in Problems.
  void applyCode({ quiet: true });
  addLog("info", `datastep build state=done flat=${s.flat} missing=${s.missing.length}`);
}

export { filesForPlan };
