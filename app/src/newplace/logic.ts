// The New place page, pure parts: the four steps and when each can be entered, the patch gauge on BandBar, what
// getting data can do in this build, step 3's choices carried into step 4 (with the pending "Add my own file" entries), the
// Build list and how the host's progress moves it, and the words for its failures. No host calls, no DOM: tested in
// tests/newplace.test.ts. Pending files are copied at Build.

import {
  RUNS_WELL_MAX, SLOW_MAX, areaFromText, areaProblem, estimateGrid, formatCount, formatLength, sizeClassOf,
  type EdgeText, type PlaceArea, type SizeClass,
} from "./placelogic";
import { FLAT_LABEL, LATER, isReady, sizeText, type BuildPlan, type PressItem } from "../datastep/logic";
import type { DataOffer, DataSelection, DownloadMode, PendingFile } from "../datastep/types";
import { NOT_FETCHED } from "../datastep/landlogic";

// ---- the steps ------------------------------------------------------------------------------------------------------------

export type StepId = "where" | "detail" | "data" | "build";
export const STEPS: { id: StepId; name: string }[] = [
  { id: "where", name: "Where" }, { id: "detail", name: "Detail" }, { id: "data", name: "Data" }, { id: "build", name: "Build" },
];
export const stepIndex = (s: StepId) => STEPS.findIndex((x) => x.id === s);

/** What the steps need to know to say whether they are done. */
export interface StepFacts {
  edges: EdgeText;
  patchSizeM: number;
  /** The host's exact patch count when it has answered for this area and size, else null (the estimate is used). */
  exactPatches?: number | null;
  /** Whether the host can make a model from a place (`model_new_from_place`, the build feature `model-new-from-place`). */
  canCreate: boolean;
  /** A Build is running or has made the model: the steps before it are locked. */
  building: boolean;
}

/** Why a step's work is not done yet, in the words its Next button shows as a tip; null when it is done. */
export function stepProblem(step: StepId, f: StepFacts): string | null {
  const area = areaFromText(f.edges);
  switch (step) {
    case "where":
      if (!area) return "Draw a box on the map, or type its four edges.";
      return areaProblem(area);
    case "detail": {
      if (!area || areaProblem(area)) return "Choose the area first.";
      const patches = f.exactPatches ?? estimateGrid(area, f.patchSizeM).patches;
      return patches > SLOW_MAX ? "Use bigger patches or a smaller area: a world this large can't be created." : null;
    }
    case "data": return null; // Nothing ticked is fine: Build then makes a flat world.
    case "build": return f.canCreate ? null : "This build of Logos can't make a model from a place yet.";
  }
}

/** Whether a step can be shown: every step before it is done, and no Build has started (then only Build shows). */
export function canEnter(step: StepId, f: StepFacts): boolean {
  if (f.building) return step === "build";
  const i = stepIndex(step);
  for (let k = 0; k < i; k++) if (stepProblem(STEPS[k]!.id, f) !== null) return false;
  return true;
}

/** The furthest step that can be shown. */
export function furthestStep(f: StepFacts): StepId {
  let last: StepId = "where";
  for (const s of STEPS) if (canEnter(s.id, f)) last = s.id;
  return last;
}

/** Next and Back: the neighbor, or null at the ends or when it can't be entered. */
export function nextStep(step: StepId, f: StepFacts): StepId | null {
  const n = STEPS[stepIndex(step) + 1];
  return n && canEnter(n.id, f) && stepProblem(step, f) === null ? n.id : null;
}
export function prevStep(step: StepId, f: StepFacts): StepId | null {
  if (f.building) return null;
  return STEPS[stepIndex(step) - 1]?.id ?? null;
}

/** How each step shows on the rail: done (a check), on (the current one), open (can be entered), locked. */
export type RailState = "done" | "on" | "open" | "locked";
export function railStates(step: StepId, f: StepFacts): RailState[] {
  const at = stepIndex(step);
  return STEPS.map((s, i) => {
    if (i === at) return "on";
    if (!canEnter(s.id, f)) return "locked";
    if (i < at && stepProblem(s.id, f) === null) return "done";
    return "open";
  });
}

/** Keys on the step rail (focus moves; Enter or Space opens): arrows to the neighbor, Home and End to the ends. */
export function railKey(key: string, focused: number): number | null {
  const n = STEPS.length;
  if (key === "ArrowRight" || key === "ArrowDown") return (focused + 1) % n;
  if (key === "ArrowLeft" || key === "ArrowUp") return (focused - 1 + n) % n;
  if (key === "Home") return 0;
  if (key === "End") return n - 1;
  return null;
}

// ---- the patch gauge (BandBar, good end on the left, log scale) ------------------------------------------------------------

export const GAUGE_MIN = 1_000;
export const GAUGE_MAX = 4_000_000;
export const PATCH_BANDS = [
  { from: GAUGE_MIN, to: RUNS_WELL_MAX, label: "Runs well in NetLogo", tone: "high" as const },
  { from: RUNS_WELL_MAX, to: SLOW_MAX, label: "Slow in NetLogo", tone: "mid" as const },
  { from: SLOW_MAX, to: GAUGE_MAX, label: "Too many patches", tone: "low" as const },
];
/** Patch counts on a log scale between 1,000 and 4,000,000 (a world below 1,000 sits at the left end). */
export const gaugeScale = (v: number) => Math.log(Math.max(GAUGE_MIN, Math.min(GAUGE_MAX, v)) / GAUGE_MIN) / Math.log(GAUGE_MAX / GAUGE_MIN);
export const gaugeText = (patches: number, c: SizeClass) => `${formatCount(patches)} patches, ${c === "runs well" ? "runs well in NetLogo" : c === "slow" ? "slow in NetLogo" : "too many patches"}`;
export { sizeClassOf };

/** "36 × 27 km · 75 m patches · 480 × 360 = 172,800 patches": the line under the Data and Build headings. */
export function placeLineFor(area: PlaceArea, patchSizeM: number, grid: { columns: number; rows: number; patches: number }): string {
  return `${formatLength(grid.columns * patchSizeM)} × ${formatLength(grid.rows * patchSizeM)} · ${formatLength(patchSizeM)} patches · ${formatCount(grid.columns)} × ${formatCount(grid.rows)} = ${formatCount(grid.patches)} patches`;
}

// ---- what getting data can do in this build ---------------------------------------------------------------------------------

/**
 * The data panel's mode. Offline wins. Without downloads (the build feature `real-places-fetch` and the host command
 * `real_places_import`) every Get is grayed and Build makes a flat world ("cut3"); with downloads but without rain
 * (`real-places-rain`), the rain row is grayed ("cut2").
 */
export function downloadModeFor(o: { online: boolean; fetch: boolean; rain: boolean }): DownloadMode {
  if (!o.fetch) return "cut3";
  if (!o.online) return "offline";
  return o.rain ? "live" : "cut2";
}

/** Nothing Logos can get covers the area (every row grayed or outside): the Data panel says so above the view. */
export function nothingForArea(offers: DataOffer[]): boolean {
  return !offers.some(isReady);
}
export const NOTHING_HERE = {
  title: "Nothing to get for this area.",
  text: "None of the sources Logos can get covers this area. Build makes a flat world, labeled “Flat: no land data yet”. You can add your own files.",
};

// ---- step 3 into step 4: pending "Add my own file" entries ------------------------------------------------------------------

/**
 * A file the user chose on the page, checked against the area (`data_check_file`) and kept until Build, which calls
 * `data_add_file` with `path` and `layer`. The shape is `PendingAddFile` from datastep/addfilelogic.ts, read
 * structurally so this page does not import that module.
 */
export interface PendingAddFile {
  path: string;
  fileName: string;
  /** Exactly the second argument of `data_add_file` (the datastep's NewLayer). `attested` must be true. */
  layer: { name: string; attested: boolean } & Record<string, unknown>;
  /** The same file as the data panel's choices hold it (`DataSelection.added`). */
  summary: PendingFile;
  check?: unknown;
}

/** A pending entry and the area it was checked against ("west,south,east,north@patch"). */
export interface CarriedFile { entry: PendingAddFile; checkedFor: string }

export const areaKey = (a: PlaceArea | null, patchSizeM: number) => (a ? `${a.west},${a.south},${a.east},${a.north}@${patchSizeM}` : "");

/** Adds or replaces (by layer name) a pending file; refused without the attestation. */
export function carryFile(list: CarriedFile[], entry: PendingAddFile, key: string): { ok: true; list: CarriedFile[] } | { ok: false; message: string } {
  if (!entry.layer.attested || !entry.summary.attested) return { ok: false, message: "Confirm you have the right to use this file." };
  return { ok: true, list: [...list.filter((c) => c.entry.layer.name !== entry.layer.name), { entry, checkedFor: key }] };
}
export const dropFile = (list: CarriedFile[], name: string) => list.filter((c) => c.entry.layer.name !== name);

/** Files checked against another area or patch size: their check no longer holds, so they wait for a new check. */
export const staleFiles = (list: CarriedFile[], key: string) => list.filter((c) => c.checkedFor !== key);

/** The selection with the carried files as its `added` list (the views draw them; buildPlanFor copies them at Build). */
export function withCarried(sel: DataSelection, list: CarriedFile[], key: string): DataSelection {
  const fresh = list.filter((c) => c.checkedFor === key).map((c) => c.entry.summary);
  const same = sel.added.length === fresh.length && sel.added.every((f, i) => f === fresh[i]);
  return same ? sel : { ...sel, added: fresh };
}

/** The pending entries Build will add, in the order of the plan's copy rows. */
export function filesForPlan(plan: BuildPlan, list: CarriedFile[]): PendingAddFile[] {
  const names = new Set(plan.request.files.map((f) => f.name));
  return list.map((c) => c.entry).filter((e) => names.has(e.summary.name));
}

// ---- the Build list ----------------------------------------------------------------------------------------------------------

export type RowState = "waiting" | "running" | "throttled" | "done" | "failed" | "cancelled" | "skipped";
export interface BuildRow {
  /** "create", an offer id ("glo30", "chirps3"), or "file:<layer name>". */
  id: string;
  kind: "create" | "get" | "copy";
  title: string;
  detail: string;
  /** Size words before Build starts ("32.7 MB", "~15–20 MB (estimate)"). */
  size: string;
  state: RowState;
  /** 0..1 while running. */
  fraction: number | null;
  /** "20.3 of 32.7 MB", "12 of 45 years". */
  progress: string | null;
  /** The card for a failed, cancelled or throttled row. */
  card: { title: string; text: string } | null;
}

/** The rows step 4 lists and Build moves: create the model, each Get, each file of yours. */
export function buildRows(plan: BuildPlan, modelName: string): BuildRow[] {
  const rows: BuildRow[] = [{
    id: "create", kind: "create", title: "Create the model", detail: `${modelName}, laid on the box you drew`, size: "on this computer",
    state: "waiting", fraction: null, progress: null, card: null,
  }];
  for (const i of plan.items) rows.push(rowFor(i));
  return rows;
}
function rowFor(i: PressItem): BuildRow {
  return i.kind === "get"
    ? { id: i.id, kind: "get", title: `Get ${i.what}`, detail: `${i.title} · ${i.license}`, size: sizeText(i.size), state: "waiting", fraction: null, progress: null, card: null }
    : { id: `file:${i.title}`, kind: "copy", title: `Add your file ${i.title}`, detail: `${i.what} · ${i.credit} · ${i.license || "License not recorded"}`, size: "copied from your computer", state: "waiting", fraction: null, progress: null, card: null };
}

/** The host's progress event for one Get (`real-places-progress`). */
export interface ProgressEvent {
  job: number;
  /** The source id: the catalog's offer id ("glo30", "chirps3", "chirps2"). */
  item: string;
  done: number;
  total: number;
  /** "bytes" (default), "years" or "months". */
  unit?: "bytes" | "years" | "months";
  state?: "running" | "waiting" | "done" | "failed" | "cancelled";
  /** Failed: the reason in the host's words, which the failure card puts in its sentence. */
  reason?: string;
  http?: number;
  /** Throttled (HTTP 429): seconds to wait, and which try this is (of 3). */
  waitS?: number;
  tryN?: number;
}

const mb = (b: number) => (b / 1_048_576).toFixed(1);
function progressWords(e: ProgressEvent): string | null {
  if (!e.total) return null;
  const unit = e.unit ?? "bytes";
  return unit === "bytes" ? `${mb(e.done)} of ${mb(e.total)} MB` : `${formatCount(e.done)} of ${formatCount(e.total)} ${unit}`;
}

const isRain = (id: string) => /^(chirps|gpcc)/.test(id);
const rainName = (id: string) => (id === "gpcc" ? "GPCC" : id === "chirps2" ? "CHIRPS v2" : "CHIRPS v3");
const layerWord = (r: BuildRow) => (r.id === "glo30" ? "Elevation" : isRain(r.id) ? "Rain" : r.id === "osm-roads" ? "Roads" : r.id === "osm-lakes" ? "Lakes" : r.title.replace(/^Get /, ""));

/** Words for a failed Get (elevation, rain, roads or lakes). */
export function failureCard(row: Pick<BuildRow, "id" | "title">, e: Partial<Pick<ProgressEvent, "reason" | "http" | "done" | "total" | "unit">>): { title: string; text: string } {
  const reason = e.reason ?? (e.http ? `the server sent an error (code ${e.http})` : "the server did not answer");
  if (row.id === "glo30") return { title: "Elevation could not be downloaded.", text: `Copernicus 30 m elevation: ${reason}. Your other choices are fine.` };
  if (isRain(row.id)) {
    const saved = e.unit === "months" && e.total ? ` ${e.done} of ${e.total} months were saved before it stopped.` : "";
    return { title: "Rain could not be downloaded.", text: `${rainName(row.id)} rain: ${reason}. The land is fine.${saved}` };
  }
  if (row.id === "osm-roads" || row.id === "osm-lakes") {
    const what = row.id === "osm-roads" ? "Roads" : "Lakes";
    return { title: `${what} could not be downloaded.`, text: `OpenStreetMap's public map server: ${reason}. It is sometimes busy; try again in a few minutes. Your other choices are fine.` };
  }
  return { title: `${row.title.replace(/^Get /, "")} could not be downloaded.`, text: `${reason}. Your other choices are fine.` };
}
/** The card for a cancelled Get. */
export function cancelCard(row: BuildRow): { title: string; text: string } {
  return { title: "Download stopped.", text: `${layerWord(row)} was not added to your model. Nothing half-finished was saved. Parts already downloaded are kept on this computer.` };
}
/** The card shown while a throttled Get waits to try again. */
export function throttleCard(e: Pick<ProgressEvent, "waitS" | "tryN">): { title: string; text: string } {
  return { title: "The rain server is busy.", text: `Waiting ${e.waitS ?? 10} seconds, then trying again (try ${e.tryN ?? 1} of 3). The rain server only lets Logos ask a few times a minute, so rain takes a while.` };
}

/** One progress event applied to the rows (unknown items are ignored). */
export function applyProgress(rows: BuildRow[], e: ProgressEvent): BuildRow[] {
  return rows.map((r) => {
    if (r.id !== e.item || r.kind !== "get") return r;
    const fraction = e.total ? Math.max(0, Math.min(1, e.done / e.total)) : r.fraction;
    switch (e.state ?? "running") {
      case "done": return { ...r, state: "done", fraction: 1, progress: progressWords(e) ?? r.progress, card: null };
      case "failed": return { ...r, state: "failed", fraction, progress: progressWords(e), card: failureCard(r, e) };
      case "cancelled": return { ...r, state: "cancelled", fraction, progress: progressWords(e), card: cancelCard(r) };
      case "waiting": return { ...r, state: "throttled", fraction, progress: progressWords(e), card: throttleCard(e) };
      default: return { ...r, state: "running", fraction, progress: progressWords(e), card: null };
    }
  });
}

/** Cancel pressed: the running Get stops; Gets that had not started are cancelled too. Done rows stay done. */
export function cancelRows(rows: BuildRow[]): BuildRow[] {
  return rows.map((r) => (r.kind === "get" && (r.state === "running" || r.state === "throttled" || r.state === "waiting") ? { ...r, state: "cancelled", card: cancelCard(r) } : r));
}

/** The job ended (`real-places-done`): Gets still open become failed (no answer) or cancelled. */
export function finishGets(rows: BuildRow[], o: { cancelled: boolean; failed?: string[]; written?: string[] }): BuildRow[] {
  return rows.map((r) => {
    if (r.kind !== "get") return r;
    if (o.failed?.includes(r.id) && r.state !== "failed") return { ...r, state: "failed", card: failureCard(r, {}) };
    if (r.state === "running" || r.state === "throttled" || r.state === "waiting") {
      if (o.cancelled) return { ...r, state: "cancelled", card: cancelCard(r) };
      // Done only if the host says it wrote the source (an older host does not say: then an ok job counts every row).
      if (o.written && !o.written.includes(r.id)) return { ...r, state: "failed", card: failureCard(r, { reason: NOT_FETCHED }) };
      return { ...r, state: "done", fraction: 1, card: null };
    }
    return r;
  });
}

export const setRow = (rows: BuildRow[], id: string, patch: Partial<BuildRow>) => rows.map((r) => (r.id === id ? { ...r, ...patch } : r));

/** Rows to try again (Retry, Get again). */
export const retryable = (rows: BuildRow[]) => rows.filter((r) => r.state === "failed" || r.state === "cancelled");

/** Where a Build stands. */
export type BuildPhase = "ready" | "creating" | "working" | "stopped" | "done";
export function phaseOf(rows: BuildRow[], busy: boolean): BuildPhase {
  const create = rows.find((r) => r.id === "create");
  if (!create || create.state === "waiting") return busy ? "creating" : "ready";
  if (create.state === "running") return "creating";
  if (create.state === "failed") return "ready";
  if (busy || rows.some((r) => r.state === "running" || r.state === "throttled")) return "working";
  if (rows.some((r) => r.state === "failed" || r.state === "cancelled")) return "stopped";
  return rows.some((r) => r.state === "waiting") ? "working" : "done";
}

/** "Build without it": the failed and cancelled rows are skipped, so the world is made with what arrived. */
export const skipOpen = (rows: BuildRow[]) => rows.map((r) => (r.state === "failed" || r.state === "cancelled" ? { ...r, state: "skipped" as const } : r));

/** What was made, for the hand-off to the Landscape tab (its World card is drawn from this). */
export interface BuildSummary {
  made: { title: string; ok: boolean }[];
  flat: boolean;
  flatLabel: string | null;
  missing: string[];
  toast: string;
}
export function summaryOf(rows: BuildRow[], modelName: string): BuildSummary {
  const parts = rows.filter((r) => r.kind !== "create");
  const got = parts.filter((r) => r.state === "done");
  const missing = parts.filter((r) => r.state !== "done").map((r) => layerWord(r));
  const flat = !got.some((r) => r.kind === "get");
  const what = got.map((r) => (r.kind === "get" ? layerWord(r).toLowerCase() : r.title.replace(/^Add your file /, "your file ")));
  const toast = `${modelName} is ready${what.length ? `: ${what.join(", ")}` : ""}.${flat ? ` ${FLAT_LABEL}.` : " Credits are in ATTRIBUTION.md."}${missing.length ? ` Not added: ${missing.join(", ")}.` : ""}`;
  return { made: parts.map((r) => ({ title: r.title, ok: r.state === "done" })), flat, flatLabel: flat ? FLAT_LABEL : null, missing, toast };
}

// ---- the request to the host ------------------------------------------------------------------------------------------------

/** The `Want` for the Gets the plan carries: elevation, and rain with its source and years. */
export interface Want {
  elevation: boolean;
  landCover: boolean;
  waterways: boolean;
  /** OpenStreetMap roads and lakes. */
  roads: boolean;
  lakes: boolean;
  rain: { source: string; from: number; to: number } | null;
}
export function wantFor(plan: BuildPlan, only?: string[]): Want {
  const ids = plan.request.fetch.filter((f) => !only || only.includes(f.id));
  const rain = ids.find((f) => isRain(f.id));
  return {
    elevation: ids.some((f) => f.id === "glo30"), landCover: false, waterways: false,
    roads: ids.some((f) => f.id === "osm-roads"), lakes: ids.some((f) => f.id === "osm-lakes"),
    rain: rain && rain.years ? { source: rain.id, from: rain.years.from, to: rain.years.to } : null,
  };
}

/** The model's file: the name typed in the Save dialog, with .nlogox added when left off. A dot inside the name (place-48.85N-2.35E, paris v1.2) is not an extension. */
export const withExtension = (picked: string) => (/\.nlogox$/i.test(picked) ? picked : `${picked}.nlogox`);
/**
 * Where the Save window starts: the folder the user chose last time, else their Documents folder, never whatever folder the
 * system remembers from another program. The folder is joined to the name with the folder's own separator.
 */
export function savePathIn(folder: string | null | undefined, name: string): string {
  if (!folder) return name;
  const sep = folder.includes("\\") && !folder.includes("/") ? "\\" : "/";
  return `${folder.replace(/[\/]+$/, "")}${sep}${name}`;
}
/** The folder part of a path (`C:\a\b.nlogox` gives `C:\a`), or null when it has none. */
export function folderPart(path: string): string | null {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i > 0 ? path.slice(0, i) : null;
}
export const fileStem = (p: string) => (p.split(/[\\/]/).pop() ?? p).replace(/\.[^.]+$/, "");

export { LATER };

/** The world a model's view takes to fit a place of `width` by `height` patches: the corner at 0, 0, one patch size that fits about 600 pixels. Sent as ONE interface edit (`op: "world"`), so one Undo takes it back. */
export function fitWorld(width: number, height: number): { minPxcor: number; maxPxcor: number; minPycor: number; maxPycor: number; patchSize: number } {
  const patchSize = Math.round(Math.min(13, 600 / Math.max(width, height, 1)) * 1000) / 1000;
  return { minPxcor: 0, maxPxcor: width - 1, minPycor: 0, maxPycor: height - 1, patchSize };
}

/** What Add a place does about Apply once the world is resized: other unsaved edits, so leave Apply to the user; a running model, so pause it first (and say so); else apply. */
export function applyAfterPlace(o: { hadEdits: boolean; running: boolean }): "leave" | "pause-and-apply" | "apply" {
  if (o.hadEdits) return "leave";
  return o.running ? "pause-and-apply" : "apply";
}

/** The rectangle in degrees that the host's grid covers (its four corners, `[lon, lat]`): the area the data download is sized for, as the host sizes it (the grid, not the box typed). */
export function bboxOfCorners(c: [number, number][]): { west: number; south: number; east: number; north: number } {
  const lons = c.map((p) => p[0]), lats = c.map((p) => p[1]);
  return { west: Math.min(...lons), south: Math.min(...lats), east: Math.max(...lons), north: Math.max(...lats) };
}

/**
 * Where "Logos models" goes: inside Documents, unless Documents lives in OneDrive (a synced folder that uploads every model
 * and its data, and may keep the files online only), when it goes in the user's home folder.
 */
export function modelsBase(documents: string | null, home: string | null): string | null {
  if (documents && /onedrive/i.test(documents) && home) return home;
  return documents ?? home;
}
