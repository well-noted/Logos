// The rain source list for a place and a period: what the host's `rain_sources_for_place` answers, and the words the data panel
// and the new-place Build show for each source. Pure parts only, plus the one host call (null when the build lacks it).
//
//   rain_sources_for_place { west, east, south, north, from?, to?, eras? }
//     -> { defaultFrom, defaultTo, from, to, defaultSource, message, sources: Assessment[] }
//   Assessment = { info, fit, accessState, accessWords, message, bytes, usableNow }
//   fit = { kind: "whole" } | { kind: "part", from, to } | { kind: "outside-place" } | { kind: "outside-era" }
//   accessState = "ready" | "needs-account" | "not-built"
// Years before the common era are negative. Nothing here claims data was fetched: a row is "Ready" only when this build
// can fetch it now, and the saved-series card (landlogic) is the only place that says a series was written.

import { invoke } from "@tauri-apps/api/core";
import { featureOn } from "../features";
import { hostLacks } from "../ipc";
import { thisYear } from "./logic";
import type { WorldInfoWide } from "./types";

export type RainFit = { kind: "whole" } | { kind: "part"; from: number; to: number } | { kind: "outside-place" } | { kind: "outside-era" };
export type RainAccess = "ready" | "needs-account" | "not-built";

export interface RainSourceInfo {
  id: string;
  name: string;
  by: string;
  kind: "gridded" | "station" | "reanalysis" | "paleo-climatology" | "climatology";
  firstYear: number;
  lastYear: number | null;
  yearsToVerify: boolean;
  step: "hourly" | "daily" | "monthly" | "annual" | "normals" | "century";
  resolution: string;
  units: string;
  license: string;
  licenseUrl: string;
  licenseToVerify: boolean;
  citation: string;
  access: "open" | "account-and-token" | "registration";
  accessNote: string;
  host: string;
  built: boolean;
  notes: string;
}

export interface RainBox { west: number; east: number; south: number; north: number }

/** What a source's grid makes of the place (the host's `GridInfo`). Nothing is interpolated: one series, the mean of the cells in the box. */
export interface RainGrid {
  cellDegrees: number;
  /** One cell's width and height in km at the place. */
  cellKm: [number, number];
  /** About how many cells (columns, rows) the box holds. */
  cells: [number, number];
  words: string;
  /** Fewer than two cells either way: a regional box would show more. */
  small: boolean;
  suggestedBox: RainBox | null;
  /** Width and height in km of a box of 3 by 2 cells here. */
  minUsefulBoxKm: [number, number];
}

export interface RainAssessment {
  info: RainSourceInfo;
  fit: RainFit;
  accessState: RainAccess;
  accessWords: string;
  message: string;
  /** The download estimate for the years it covers, [low, high] bytes; null when unknown. */
  bytes: [number, number] | null;
  usableNow: boolean;
  /** Null for a weather station, or when the place is outside the source. */
  grid: RainGrid | null;
}

export interface RainSourcesReport {
  defaultFrom: number;
  defaultTo: number;
  from: number;
  to: number;
  sources: RainAssessment[];
  /** The id to preselect, or null when no source this build can fetch covers the place and period. */
  defaultSource: string | null;
  /** Plain words when the whole period cannot be had (or none of it). */
  message: string | null;
}

export interface RainSourcesRequest {
  west: number;
  east: number;
  south: number;
  north: number;
  from?: number;
  to?: number;
  /** The model's era, or each era of its era set, as [first, last]. None for a modern model. */
  eras?: [number, number][];
}

export { MODERN_SPAN, defaultRainSpan } from "./logic";

/** A year as people read it: 1850, or 1500 BCE for -1500. */
export const rainYear = (y: number): string => (y < 0 ? `${-y} BCE` : String(y));
export const rainSpanWords = (a: number, b: number): string => (a === b ? rainYear(a) : `${rainYear(a)} to ${rainYear(b)}`);

/** What a row says about the years, in a few words. */
export function fitWords(f: RainFit, span: { from: number; to: number }): string {
  switch (f.kind) {
    case "whole": return `All of ${rainSpanWords(span.from, span.to)}`;
    case "part": return `Only ${rainSpanWords(f.from, f.to)} of the ${rainSpanWords(span.from, span.to)}`;
    case "outside-place": return "Not available for this place";
    case "outside-era": return "Has none of these years";
  }
}

export type RainTone = "ok" | "part" | "no";

export interface RainRow {
  id: string;
  title: string;
  /** "All of 1991 to 2020" / "Only 1891 to 1900 of the 1850 to 1900" / "Not available for this place" / "Has none of these years". */
  years: string;
  /** "Ready" / "Needs your account" / "Not in Logos yet". */
  access: string;
  /** The coverage message the host wrote, as is. */
  detail: string;
  /** One line: kind, resolution, step and units. */
  facts: string;
  /** The license as recorded, with "to verify" left in. */
  license: string;
  licenseUrl: string;
  citation: string;
  size: string | null;
  note: string;
  /** Can be chosen now: it covers some of the span and this build fetches it with no account. */
  selectable: boolean;
  tone: RainTone;
  /** Years to use when chosen: the span, cut to what the source covers. */
  useYears: { from: number; to: number } | null;
  toVerify: boolean;
  /** The grid in plain words ("One value for the whole place: ..."), or null. */
  gridWords: string | null;
  /** The warning for a box smaller than about two cells, with the larger box, or null. */
  gridWarning: RainGridWarning | null;
}

export interface RainGridWarning { text: string; box: RainBox | null }

/** "This source has 1.0 degree cells, about 73 by 111 km here; a box of at least 3 x 2 degrees gives about 6 cells of rain." Null when the box is big enough. */
export function gridWarningFor(name: string, g: RainGrid | null): RainGridWarning | null {
  if (!g || !g.small) return null;
  const deg = (v: number) => String(Number(v.toFixed(3)));
  const [kw, kh] = g.cellKm;
  const box = g.suggestedBox;
  const size = box ? `${deg(box.east - box.west)} x ${deg(box.north - box.south)} degrees` : `${Math.round(g.minUsefulBoxKm[0])} by ${Math.round(g.minUsefulBoxKm[1])} km`;
  return {
    text: `${name} has ${deg(g.cellDegrees)} degree cells, about ${Math.round(kw)} by ${Math.round(kh)} km here, so this box holds ${g.cells[0] * g.cells[1] === 1 ? "one cell" : `${g.cells[0]} x ${g.cells[1]} cells`} and the model gets one value of rain for the whole place. A box of at least ${size} gives about 6 cells of rain. You can keep the small box.`,
    box,
  };
}

const KIND_WORDS: Record<RainSourceInfo["kind"], string> = {
  gridded: "gridded", station: "weather station", reanalysis: "weather-model reanalysis", "paleo-climatology": "paleoclimate model", climatology: "averages only",
};
const STEP_WORDS: Record<RainSourceInfo["step"], string> = { hourly: "hourly", daily: "daily", monthly: "monthly", annual: "yearly", normals: "averages", century: "one value per century" };

function sizeWords(b: [number, number] | null): string | null {
  if (!b) return null;
  const mb = (n: number) => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.max(0.1, n / 1e6).toFixed(n >= 1e7 ? 0 : 1)} MB`);
  return b[0] === b[1] ? `about ${mb(b[1])}` : `about ${mb(b[0])} to ${mb(b[1])}`;
}

/**
 * The registry's notes for developers ("from memory", "to verify", "no citation recorded") are not for a person choosing rain.
 * Sentences that only say a fact was not checked are left out, and a bare "(to verify)" is dropped from what is left.
 */
export function plainRainText(s: string): string {
  const keep = s.split(/(?<=[.!?])\s+/).filter((x) => !/from memory|not checked|were not checked|wind registry|project's (?:notes|scope|wind)|in the code|no code yet/i.test(x));
  return keep.join(" ").replace(/\s*[(;,:]?\s*(?:and )?to verify\)?/gi, "").replace(/\s+\./g, ".").trim();
}
/** The license as a person reads it: a license nobody has read yet says so in plain words. */
export function plainLicense(s: string): string {
  return /^not read|to verify|disagree|wind registry|project's/i.test(s) ? "Not confirmed yet. Read the source's own page before you use it." : s;
}

export function rowFor(a: RainAssessment, span: { from: number; to: number }): RainRow {
  const i = a.info;
  const fits = a.fit.kind === "whole" || a.fit.kind === "part";
  const verify = i.licenseToVerify || i.yearsToVerify;
  return {
    id: i.id,
    title: i.name,
    years: fitWords(a.fit, span),
    access: a.accessState === "ready" ? "Ready" : a.accessState === "needs-account" ? "Needs your account" : "Not in Logos yet",
    detail: a.message,
    facts: plainRainText(`${KIND_WORDS[i.kind]}, ${i.resolution}, ${STEP_WORDS[i.step]}, ${i.units}`),
    license: plainLicense(i.license),
    licenseUrl: i.licenseUrl,
    citation: /no citation recorded/i.test(i.citation) ? "" : i.citation,
    size: fits ? sizeWords(a.bytes) : null,
    note: plainRainText([i.accessNote, i.notes].filter(Boolean).join(" ")),
    selectable: a.usableNow,
    tone: a.fit.kind === "whole" ? "ok" : a.fit.kind === "part" ? "part" : "no",
    useYears: a.fit.kind === "whole" ? { ...span } : a.fit.kind === "part" ? { from: a.fit.from, to: a.fit.to } : null,
    toVerify: verify,
    gridWords: a.grid ? a.grid.words : null,
    gridWarning: gridWarningFor(i.name.replace(/,? version.*$/i, ""), a.grid),
  };
}

/** The rows, in the host's order (usable ones first). */
export const rowsFor = (r: RainSourcesReport): RainRow[] => r.sources.filter((a) => a.accessState !== "not-built").map((a) => rowFor(a, { from: r.from, to: r.to }));

/**
 * The words above the list. Plain when no built source covers the period: the model gets no rain series, never an empty
 * or made-up one, and the sources that are not built yet are named in the rows.
 */
export function headlineFor(r: RainSourcesReport): { text: string; tone: RainTone } {
  const span = rainSpanWords(r.from, r.to);
  if (r.defaultSource === null) return { text: r.message ?? `No rain source Logos can fetch covers ${span} for this place.`, tone: "no" };
  const first = r.sources.find((a) => a.info.id === r.defaultSource);
  if (first && first.fit.kind === "whole") return { text: `Rain for ${span}: ${first.info.name} covers all of it.`, tone: "ok" };
  return { text: r.message ?? `Rain for ${span}: only part of it can be had.`, tone: "part" };
}

/** Calls the host. Null when this build has no such command (an older host): the page then shows its fixed catalog only. */
export async function fetchRainSources(req: RainSourcesRequest): Promise<RainSourcesReport | null> {
  if (!featureOn("rain-sources") || hostLacks("rain_sources_for_place")) return null;
  return await invoke<RainSourcesReport>("rain_sources_for_place", { request: req });
}

/**
 * The model's era (or each era of its era set) as [first, last] pairs, for the default span. A model with no era, or an era of
 * today, is modern: no pairs, and the span is 1991 to 2020. A set's eras are all its layers' eras that are years.
 */
export function erasOf(w: WorldInfoWide | null | undefined, today = thisYear()): [number, number][] | undefined {
  if (!w) return undefined;
  const set = w.eraSet ? Object.values(w.eraSets[w.eraSet] ?? {}) : [];
  const years = [...set, w.era].filter((y): y is number => typeof y === "number" && Number.isFinite(y) && y < today);
  return years.length ? years.map((y): [number, number] => [y, y]) : undefined;
}
