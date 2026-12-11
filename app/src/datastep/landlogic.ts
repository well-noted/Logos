// The Landscape tab's data panel host: the pure parts. What a Get press asks the real-places host for, how its progress
// is folded into rows, the words for each failure, what the Build card and the World card say, and where
// the panel's area comes from. No host calls and no components here (landhost.ts and landpanel.tsx use these).

import { FLAT_LABEL, formatYear, normalizeBasis, sumSizes, thisYear, yearRange, type Area, type PressItem } from "./logic";
import type { BasisId, DownloadMode, EraWindow, PlaceInfo, WorldInfoWide } from "./types";

/** The rain sources the host can fetch (catalog offer ids): CHIRPS v3 and v2 (1981 on), GPCC (1891 on). */
export type RainSourceId = "chirps3" | "chirps2" | "gpcc";
export const isRainId = (id: string): id is RainSourceId => id === "chirps3" || id === "chirps2" || id === "gpcc";
/** The OpenStreetMap layers the host can fetch (catalog offer ids): the distance to the nearest road, and the lakes. */
export const isOsmId = (id: string): id is "osm-roads" | "osm-lakes" => id === "osm-roads" || id === "osm-lakes";

// ---- the host's shapes ----------------------------------------------------------------------------------------------------

/** What to get: the host's `Want`, with rain riding beside it (the caller decides whether to ask for rain). */
export interface Want {
  elevation: boolean;
  landCover: boolean;
  waterways: boolean;
  /** OpenStreetMap roads (the distance to the nearest road) and lakes. */
  roads?: boolean;
  lakes?: boolean;
  /** The rain series and its source (the catalog's offer id), or null for no rain. */
  rain?: { source: RainSourceId; from: number; to: number } | null;
}

/** `real_places_plan` answer (the host's contract). */
export interface FetchPlanDto {
  presses: { source: string; title: string; license: string; bytes: number | null; estimate: boolean; credit?: string }[];
  /** The rain's presses: the host lists rain apart from `presses` (its size is an estimate, no server gives it). */
  rain?: { source: string; title?: string; bytes?: number | null; estimate?: boolean }[];
  totalBytes: number;
  unknownCount: number;
}

/** The event `real-places-progress`. `source` ids are the catalog's offer ids: glo30, chirps3, chirps2, gpcc. `reason` is the host's words. */
export interface ProgressEvent {
  job: number;
  item: string;
  done: number;
  total: number | null;
  unit?: "bytes" | "years" | "months";
  /** "waiting" is the host asking for a pause (HTTP 429): `waitS` seconds, try `tryN` of 3. */
  state?: "running" | "waiting" | "done" | "failed" | "cancelled";
  reason?: string | null;
  http?: number | null;
  waitS?: number | null;
  tryN?: number | null;
}

/** The event `real-places-done`. */
export interface DoneEvent {
  job: number;
  ok: boolean;
  cancelled: boolean;
  failed: string[];
  /** The sources the host really wrote into the folder. Absent from an older host: then an ok job counts every row as done. */
  written?: string[];
  worldInfo?: unknown;
  /** The elevation import's result, present when elevation came (absent for rain alone). */
  result?: unknown;
}

/** What a row says when the job ended without writing it and without an error of its own (the host skipped it). */
export const NOT_FETCHED = "the data host did not get it, so nothing was added to your model";

/**
 * True where the finished job brought elevation. Its `result` is the import's: rain alone has none, and an elevation that failed or was
 * cancelled has none either. It does NOT depend on the job's `ok`: the rain runs after the elevation, so a rain that was cancelled or failed ends the
 * job not-ok while the elevation is already in the folder, and the model must still read it.
 */
export const broughtElevation = (d: { ok?: boolean; cancelled?: boolean; result?: unknown }): boolean => !!d.result;

export function wantFor(items: PressItem[]): Want {
  const rain = items.find((i) => isRainId(i.id));
  return {
    elevation: items.some((i) => i.id === "glo30"),
    landCover: false,
    waterways: false,
    roads: items.some((i) => i.id === "osm-roads"),
    lakes: items.some((i) => i.id === "osm-lakes"),
    rain: rain && rain.years ? { source: rain.id as RainSourceId, from: rain.years.from, to: rain.years.to } : null,
  };
}

/** The sources the user's press approves: exactly the pressed items, never more (the press is the authorization). */
export const approvedFor = (items: PressItem[]): string[] => items.filter((i) => i.id === "glo30" || isOsmId(i.id) || isRainId(i.id)).map((i) => i.id);

/** Which of the host's presses are the ones pressed (the plan may list others). */
export function approvedFromPlan(items: PressItem[], plan: FetchPlanDto): string[] {
  const want = new Set(approvedFor(items));
  // Rain is listed under `rain`, not `presses`, so both must be included.
  return [...plan.presses, ...(plan.rain ?? [])].map((p) => p.source).filter((s) => want.has(s));
}

// ---- what this build can do ---------------------------------------------------------------------------------------------

export interface LandCaps {
  /** The build feature `real-places-fetch` is on and `real_places_import` exists. Without it every Get is grayed (a build without it makes a flat world). */
  get: boolean;
  /** The build feature `real-places-rain` is on (without it, rain is grayed). */
  rain: boolean;
}

/** The mode the views draw with. Offline wins (built but cannot run now); then a missing host (every Get grayed); then no rain (rain grayed). */
export function downloadModeFor(o: { online: boolean; caps: LandCaps | null }): DownloadMode {
  if (!o.online) return "offline";
  if (!o.caps || !o.caps.get) return "cut3";
  if (!o.caps.rain) return "cut2";
  return "live";
}

// ---- the area: a place's UTM box as degrees --------------------------------------------------------------------------------

/** WGS 84 UTM to longitude and latitude (Krueger series, good to a millimeter inside a zone). */
export function utmToLonLat(zone: number, south: boolean, easting: number, northing: number): { lon: number; lat: number } {
  const a = 6378137, f = 1 / 298.257223563, k0 = 0.9996;
  const n = f / (2 - f), n2 = n * n, n3 = n2 * n, n4 = n3 * n;
  const A = (a / (1 + n)) * (1 + n2 / 4 + n4 / 64);
  const beta = [n / 2 - (2 * n2) / 3 + (37 * n3) / 96 - n4 / 360, n2 / 48 + n3 / 15 - (437 * n4) / 1440, (17 * n3) / 480 - (37 * n4) / 840, (4397 * n4) / 161280];
  const delta = [2 * n - (2 * n2) / 3 - 2 * n3 + (116 * n4) / 45, (7 * n2) / 3 - (8 * n3) / 5 - (227 * n4) / 45, (56 * n3) / 15 - (136 * n4) / 35, (4279 * n4) / 630];
  const xi = (northing - (south ? 10000000 : 0)) / (k0 * A);
  const eta = (easting - 500000) / (k0 * A);
  let xi2 = xi, eta2 = eta;
  for (let j = 1; j <= 4; j++) {
    xi2 -= beta[j - 1]! * Math.sin(2 * j * xi) * Math.cosh(2 * j * eta);
    eta2 -= beta[j - 1]! * Math.cos(2 * j * xi) * Math.sinh(2 * j * eta);
  }
  const chi = Math.asin(Math.sin(xi2) / Math.cosh(eta2));
  let lat = chi;
  for (let j = 1; j <= 4; j++) lat += delta[j - 1]! * Math.sin(2 * j * chi);
  const lon0 = (zone - 1) * 6 - 180 + 3;
  const lon = lon0 + (Math.atan2(Math.sinh(eta2), Math.cos(xi2)) * 180) / Math.PI;
  return { lon, lat: (lat * 180) / Math.PI };
}

/** The place's box in degrees, from its UTM envelope [minX, maxX, minY, maxY]; null when the host did not give one. */
export function areaFromPlace(p: PlaceInfo | null): Area | null {
  if (!p || p.envelope.length !== 4 || p.envelope.some((v) => !Number.isFinite(v))) return null;
  const [x0, x1, y0, y1] = p.envelope;
  const pts = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(([x, y]) => utmToLonLat(p.utmZone, p.south, x!, y!));
  return {
    west: Math.min(...pts.map((q) => q.lon)), east: Math.max(...pts.map((q) => q.lon)),
    south: Math.min(...pts.map((q) => q.lat)), north: Math.max(...pts.map((q) => q.lat)),
  };
}

const kmText = (m: number) => { const k = m / 1000; return k >= 10 ? String(Math.round(k)) : String(Math.round(k * 10) / 10); };

/** "Penàguila valley · 36 × 27 km · 75 m patches" from what the host knows. Null parts are left out. */
export function placeLineFor(info: WorldInfoWide | null): string | null {
  if (!info) return null;
  const parts: string[] = [];
  if (info.name) parts.push(info.name);
  const p = info.place;
  if (p) {
    const w = p.envelope[1] - p.envelope[0], h = p.envelope[3] - p.envelope[2];
    if (w > 0 && h > 0) parts.push(`${kmText(w)} × ${kmText(h)} km`);
    if (p.patchSizeM > 0) parts.push(`${Math.round(p.patchSizeM * 10) / 10} m patches`);
  }
  return parts.length ? parts.join(" · ") : null;
}

// ---- the panel's top state --------------------------------------------------------------------------------------------------

export type PanelState =
  | { kind: "loading" }
  | { kind: "untitled"; title: string; text: string; button: string }
  | { kind: "no-place"; title: string; text: string; button: string }
  | { kind: "ready" };

/** An untitled model has no folder to keep a place in; no place yet; else the views. */
export function panelStateFor(o: { path: string; info: WorldInfoWide | null; loaded: boolean }): PanelState {
  if (!o.path) {
    return { kind: "untitled", title: "Save the model first.", text: "The place is kept in a file beside the model (logos.toml).", button: "Save As…" };
  }
  if (!o.loaded) return { kind: "loading" };
  if (!o.info || (!o.info.name && !o.info.place)) {
    return {
      kind: "no-place", title: "No place yet.",
      text: "This model does not know where in the world it is. Pick a place on a map or type its edges. The Data panel needs to know where your model is.",
      button: "Add a place…",
    };
  }
  return { kind: "ready" };
}

// ---- the Get run: progress folded into rows --------------------------------------------------------------------------------

export type RowPhase = "waiting" | "running" | "throttled" | "done" | "failed" | "cancelled";

export interface GetRow {
  id: string;
  title: string;
  /** "height of the land" or "rain, year by year, 1981–2025". */
  what: string;
  /** Which layer it makes, for the sentences below: "Elevation" or "Rain". */
  layer: "elevation" | "rain";
  phase: RowPhase;
  done: number;
  total: number | null;
  bytes: number;
  unit: "bytes" | "years" | "months";
  waitSeconds: number | null;
  tryNo: number | null;
  /** The host's words for why it failed. */
  reason: string | null;
  http: number | null;
  years: EraWindow | null;
}

export interface GetRun { job: number | null; rows: GetRow[]; cancelling: boolean; finished: boolean; error: string | null }

const layerOf = (id: string): "elevation" | "rain" => (id === "glo30" ? "elevation" : "rain");

export function newRun(items: PressItem[]): GetRun {
  return {
    job: null, cancelling: false, finished: false, error: null,
    rows: items.map((i): GetRow => ({
      id: i.id, title: i.title, what: i.what, layer: layerOf(i.id), phase: "waiting", done: 0, total: null, bytes: 0,
      unit: layerOf(i.id) === "rain" ? "years" : "bytes", waitSeconds: null, tryNo: null, reason: null, http: null, years: i.years,
    })),
  };
}

export function applyProgress(run: GetRun, ev: ProgressEvent): GetRun {
  if (run.job !== null && ev.job !== run.job) return run;
  return {
    ...run, job: run.job ?? ev.job,
    rows: run.rows.map((r) => {
      if (r.id !== ev.item) return r;
      const phase: RowPhase = ev.state === "done" ? "done" : ev.state === "failed" ? "failed" : ev.state === "cancelled" ? "cancelled" : ev.state === "waiting" ? "throttled" : "running";
      const unit = ev.unit ?? r.unit;
      return {
        ...r, phase, done: ev.done, total: ev.total, unit, bytes: unit === "bytes" ? ev.done : r.bytes,
        waitSeconds: phase === "throttled" ? ev.waitS ?? null : null, tryNo: ev.tryN ?? r.tryNo,
        reason: ev.reason ?? r.reason, http: ev.http ?? r.http,
      };
    }),
  };
}

/** The done event ends the run: rows the host names as failed fail; rows still going become done (ok), cancelled, or failed with no answer. */
export function applyResult(run: GetRun, ev: DoneEvent): GetRun {
  if (run.job !== null && ev.job !== run.job) return run;
  const rows = run.rows.map((r): GetRow => {
    if (r.phase === "done" || r.phase === "cancelled") return r;
    if (r.phase === "failed") return r;
    if (ev.failed.includes(r.id) && !ev.cancelled) return { ...r, phase: "failed", reason: r.reason };
    // A row is done only if the host says it wrote it (older hosts do not say: then an ok job counts every row).
    if (ev.ok && !ev.cancelled) return Array.isArray(ev.written) && !ev.written.includes(r.id) ? { ...r, phase: "failed", reason: NOT_FETCHED } : { ...r, phase: "done" };
    if (ev.cancelled || r.phase === "waiting") return { ...r, phase: "cancelled" };
    return { ...r, phase: "failed" };
  });
  return { ...run, rows, finished: true, cancelling: false, error: null };
}

export const failedRun = (run: GetRun, reason: string | null = null, error: string | null = null): GetRun =>
  ({ ...run, finished: true, cancelling: false, error, rows: run.rows.map((r) => (r.phase === "done" || r.phase === "cancelled" ? r : { ...r, phase: "failed", reason: r.reason ?? reason })) });

export interface RunSummary { total: number; done: number; failed: number; cancelled: number; active: boolean; allDone: boolean }
export function runSummary(run: GetRun): RunSummary {
  const n = (p: RowPhase) => run.rows.filter((r) => r.phase === p).length;
  const done = n("done"), failed = n("failed"), cancelled = n("cancelled");
  return { total: run.rows.length, done, failed, cancelled, active: !run.finished, allDone: run.rows.length > 0 && done === run.rows.length };
}

const mbOne = (bytes: number) => `${Math.round((bytes / 1e6) * 10) / 10}`;

/** "20.3 of 32.7 MB", "12 of 45 years", "waiting", "done", "failed". */
export function rowWords(r: GetRow): string {
  switch (r.phase) {
    case "waiting": return "waiting";
    case "done": return "done";
    case "failed": return "failed";
    case "cancelled": return "stopped";
    default: break;
  }
  if (r.unit === "bytes") return r.total ? `${mbOne(r.done)} of ${mbOne(r.total)} MB` : `${mbOne(r.done || r.bytes)} MB`;
  const word = r.unit;
  return r.total ? `${r.done} of ${r.total} ${word}` : `${r.done} ${word}`;
}

/** 0 to 1 for a bar; null when the total is not known yet. */
export const rowFraction = (r: GetRow): number | null => (r.phase === "done" ? 1 : r.total && r.total > 0 ? Math.max(0, Math.min(1, r.done / r.total)) : null);

// ---- failure cards, exact words ------------------------------------------------------------------------------

export interface FailureCard {
  id: "S10" | "S11" | "S12" | "S13";
  title: string;
  text: string;
  primary: string;
  /** A second button for the Build step; the Landscape panel shows only the primary. */
  secondary: string | null;
  /** True where the card is the "waiting, will try again" state: no retry button yet, Cancel instead. */
  waiting: boolean;
}

const SOURCE_WORDS: Record<string, string> = { glo30: "Copernicus 30 m elevation", chirps3: "CHIRPS v3 rain", chirps2: "CHIRPS v2 rain", gpcc: "GPCC rain" };

export function reasonWords(r: Pick<GetRow, "reason" | "http">): string {
  return r.reason ?? (r.http ? `the server sent an error (code ${r.http})` : "the server did not answer");
}

export function failureCard(r: GetRow): FailureCard | null {
  const src = SOURCE_WORDS[r.id] ?? r.title;
  if (r.phase === "throttled") {
    const k = r.tryNo ?? 1;
    return { id: "S13", title: "The rain server is busy.", waiting: true, primary: "Cancel", secondary: null,
      text: `Waiting ${r.waitSeconds ?? 0} seconds, then trying again (try ${k} of 3). The rain server only lets Logos ask a few times a minute, so rain takes a while.` };
  }
  if (r.phase === "cancelled") {
    const name = r.layer === "elevation" ? "Elevation" : "Rain";
    // GPCC is fetched in whole files and written once at the end: a stopped press keeps nothing, and says so.
    if (r.id === "gpcc") return { id: "S12", title: "Download stopped.", waiting: false, primary: "Get again", secondary: "Build without it",
      text: "Rain was not added to your model. Nothing half-finished was saved. The next press starts the GPCC rain over." };
    return { id: "S12", title: "Download stopped.", waiting: false, primary: "Get again", secondary: r.layer === "rain" ? "Build without it" : "Build without it",
      text: `${name} was not added to your model. Nothing half-finished was saved. Parts already downloaded are kept on this computer.` };
  }
  if (r.phase !== "failed") return null;
  if (r.layer === "rain" && (r.http === 429 || /busy/i.test(r.reason ?? ""))) {
    return { id: "S13", title: "The rain server is busy.", waiting: false, primary: "Try again", secondary: "Build without rain",
      text: "The rain server (CHIRPS) is busy right now. This is not a problem with your model. Try again in a few minutes." };
  }
  if (r.layer === "elevation") {
    return { id: "S10", title: "Elevation could not be downloaded.", waiting: false, primary: "Try again", secondary: "Build a flat world",
      text: `${src}: ${reasonWords(r)}. Your other choices are fine.` };
  }
  const months = r.unit === "months" && r.total ? ` ${r.done} of ${r.total} months were saved before it stopped.` : "";
  return { id: "S11", title: "Rain could not be downloaded.", waiting: false, primary: "Try again", secondary: "Build without rain",
    text: `${src}: ${reasonWords(r)}. The land is fine.${months}` };
}

/** One line for the Logos log (target datastep): never a file name, path or fine coordinate. */
export function fetchLogLine(r: GetRow): string | null {
  const src = r.id;
  if (r.phase === "failed") {
    return `datastep fetch state=failed layer=${r.layer} source=${src} reason=${r.http ? "http" : "other"}${r.http ? ` http=${r.http}` : ""} bytes_done=${r.bytes}`;
  }
  if (r.phase === "cancelled") return `datastep fetch state=cancelled layer=${r.layer} bytes_done=${r.bytes}`;
  if (r.phase === "throttled") return `datastep fetch state=throttled source=${src} http=429 wait_s=${r.waitSeconds ?? 0} try=${r.tryNo ?? 1}`;
  return null;
}

// ---- the hand-off, the Build card and the World card -------------------------------------------------------------------------

/** What the Landscape tab shows after the New place page created the model. `results` may carry rows the page already finished. */
export interface BuildCardTitle { heading: string; sub: string }

export function buildHeading(run: GetRun | null, flat: boolean, name: string): BuildCardTitle {
  if (flat) return { heading: `${name} is ready`, sub: FLAT_LABEL };
  if (!run) return { heading: "Building…", sub: "" };
  const s = runSummary(run);
  if (s.active) return { heading: "Building…", sub: "Cancel keeps what has arrived; the model opens with it, and the rows say what is missing." };
  if (s.allDone) return { heading: `${name} is ready`, sub: "" };
  return { heading: `${name} is built, with something missing`, sub: "The rows say what is missing." };
}

export interface MadeRow { label: string; variable: string | null; basis: BasisId | null; basisExtra: string | null; muted: string | null }

/** What was made, for the World card: one row per layer the folder holds, then the rows for what was asked for and not got. */
export function madeRows(info: WorldInfoWide | null, run: GetRun | null, today = thisYear()): MadeRow[] {
  const rows: MadeRow[] = [];
  const layers = info?.layers ?? [];
  for (const l of layers) {
    rows.push({ label: layerWords(l.kind, l.name), variable: l.name, basis: normalizeBasis(l.basis), basisExtra: [l.source, l.span ? yearRange(l.span[0], l.span[1]) : null].filter(Boolean).join(", ") || null, muted: null });
  }
  for (const r of run?.rows ?? []) {
    if (r.phase === "done") continue;
    const have = layers.some((l) => (r.layer === "elevation" ? /elev|relief|height/i.test(`${l.name} ${l.kind}`) : /rain|precip/i.test(`${l.name} ${l.kind}`)));
    if (have) continue;
    rows.push({ label: r.layer === "elevation" ? "Height of the land" : "Rain, year by year", variable: r.layer === "elevation" ? "elevation" : "rain", basis: null, basisExtra: null, muted: r.phase === "waiting" || r.phase === "running" ? "still getting" : r.layer === "elevation" ? "Flat: no land data yet" : "not got" });
  }
  void today;
  return rows;
}

function layerWords(kind: string, name: string): string {
  if (/relief|elev|height/i.test(kind) || /elev/i.test(name)) return "Height of the land";
  if (/rain|series/i.test(kind) && /rain/i.test(name)) return "Rain, year by year";
  return name.replace(/[-_]/g, " ").replace(/^./, (c) => c.toUpperCase());
}

export interface WorldCardModel {
  heading: string;
  flat: boolean;
  flatCaption: string | null;
  rows: MadeRow[];
  eraText: string;
  scoresText: string;
  patchesText: string | null;
  creditsLine: string | null;
  next: { addToModel: string; run: string };
}

/** The World card ("What was made"): Add to this model… (primary), Run, nothing else. */
export function worldCardFor(o: { info: WorldInfoWide | null; run: GetRun | null; name: string; today?: number }): WorldCardModel {
  const today = o.today ?? thisYear();
  const rows = madeRows(o.info, o.run, today);
  const have = (o.info?.layers.length ?? 0) > 0;
  const era = o.info?.era ?? today;
  const scores = (o.info?.layers ?? []).some((l) => l.confidence !== null);
  const p = o.info?.place;
  return {
    heading: `${o.name} is ready`,
    flat: !have,
    flatCaption: have ? null : FLAT_LABEL,
    rows,
    eraText: era >= today ? "Today" : formatYear(era, today),
    scoresText: scores ? "recorded for some layers" : "none recorded yet",
    patchesText: p ? `${p.width} × ${p.height} · ${Math.round(p.patchSizeM * 10) / 10} m` : null,
    creditsLine: have ? "Credits are in ATTRIBUTION.md." : null,
    next: { addToModel: "Add to this model…", run: "Run" },
  };
}

/** What a user needs to know about the rain a model now holds: the reporters' names, when it is set, and that it is one value for the place. */
export const RAIN_READERS = "In the model, setup now gives every patch the series' last year (`logos-set-rain`); `logos-rain-of-year 2018` reports a year's rain in mm, and `logos-set-rain 2018` sets a year. The rain is one series for the whole place, so every patch has the same value.";

/** The line under a finished Get on an existing model: what was added, no promise about what the model does with it. */
export function gotLine(items: PressItem[]): string {
  const names = items.map((i) => i.what);
  const list = names.length <= 1 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
  const size = sumSizes(items.map((i) => i.size)).text;
  const rain = items.some((i) => isRainId(i.id)) ? ` ${RAIN_READERS}` : "";
  return `Added ${list} to this model's folder${size ? ` (${size})` : ""}. One change you can undo.${rain}`;
}
