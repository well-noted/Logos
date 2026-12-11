// The shared model of the data panel: By era and By source are two screens on this one module.
// Everything here is pure: no host calls, no DOM, no clock (pass `today`). The views, the picker page and the
// Landscape tab host call these and draw what they return.
//
// Honesty rules kept in this file: a score is only ever a confidence recorded in logos.toml; a
// catalog or newly fetched layer shows "No score recorded"; sizes are marked as estimates where they are.

import catalogJson from "./catalog.json";
import type {
  Axis, BarView, Band, BasisId, CatalogSnapshot, CatalogSource, DataHost, DataOffer, DataSelection, DataView, DownloadMode,
  EraWindow, LayerCardData, LayerInfoWide, PendingFile, Stop, StopKind, VariantInfo, WorldInfoWide,
} from "./types";

export type { DataView, DataHost, DownloadMode } from "./types";

export interface Area { west: number; south: number; east: number; north: number }

// ---- words kept in one place ----------------------------------------------------------------------------------------

export const LATER = "Coming soon";
export const NOT_CHECKED = "Not checked by the Logos project";
export const NO_SCORE = "No score recorded";
export const FLAT_LABEL = "Flat: no land data yet";
export const OFFLINE_LINE = "You're offline. Getting data works when you're back online.";

/** The two names of the views, as the user sees them. */
export const VIEW_NAMES: Record<DataView, string> = { eras: "By era", sources: "By source" };
export const DEFAULT_VIEW: DataView = "eras";

/** The setting `placeDataView` holds "eras" or "sources"; anything else (unset, a typo) means the default. */
export function viewFromSetting(v: unknown): DataView { return v === "sources" ? "sources" : "eras"; }

export function thisYear(): number { return new Date().getFullYear(); }

// ---- years: formatting, typing -------------------------------------------------------------------------------------

export function formatYear(y: number, today = thisYear()): string {
  if (y >= today) return "Today";
  if (y <= 0) return `${1 - y} BC`;
  if (y < 1000) return `AD ${y}`;
  return String(y);
}

/** "1981–2025", or "1935" when the two are the same. */
export function yearRange(a: number, b: number): string { return a === b ? String(a) : `${a}–${b}`; }

export type YearResult = { ok: true; year: number } | { ok: false; message: string };

/**
 * Reads a typed year: "1935", "AD 1100", "1100 CE", "500 BC", "850 BP" (BP counts back from 1950), "today". A year later
 * than today is Today. Anything else is refused with the words the toast shows.
 */
export function readYear(text: string, today = thisYear()): YearResult {
  const fail = (): YearResult => ({ ok: false, message: `“${text.trim()}” isn't a year Logos can read. Try “AD 1100”, “1935” or “850 BP”.` });
  const s = text.trim().toUpperCase().replace(/,/g, "");
  if (!s) return fail();
  let m: RegExpMatchArray | null;
  if (s === "TODAY") return { ok: true, year: today };
  if ((m = s.match(/^(\d+)\s*BP$/))) return { ok: true, year: Math.min(today, 1950 - Number(m[1])) };
  if ((m = s.match(/^(\d+)\s*(?:BC|BCE)$/))) return { ok: true, year: 1 - Number(m[1]) };
  if ((m = s.match(/^(?:AD\s*)?(\d+)(?:\s*(?:AD|CE))?$/))) return { ok: true, year: Math.min(today, Number(m[1])) };
  return fail();
}

// ---- the catalog snapshot and what it offers for an area ------------------------------------------------------------

export const CATALOG: CatalogSnapshot = catalogJson as unknown as CatalogSnapshot;
export const DEFAULT_RAIN_SOURCE = "chirps3";

/** The rain a modern model with no era gets by default (the last five years of CHIRPS, 2016 to 2020: a 30-year default needs 84 minutes of download); the full range stays selectable. */
export const MODERN_SPAN: [number, number] = [2016, 2020];
/** The default rain span: the model's era (or the span of its era set), else 2016 to 2020. The host's `default_span` is the same rule. */
export function defaultRainSpan(eras: [number, number][] | undefined | null): [number, number] {
  if (!eras || !eras.length) return MODERN_SPAN;
  return [Math.min(...eras.map((e) => Math.min(e[0], e[1]))), Math.max(...eras.map((e) => Math.max(e[0], e[1])))];
}

type Box = [south: number, north: number, west: number, east: number];
// Rough boxes around the United States, Alaska's mainland and Hawaii. A coarse test for "United States only" sources
// (they are all grayed); not a border.
const US_BOXES: Box[] = [[24.4, 49.6, -125.0, -66.9], [51.2, 71.6, -170.0, -129.0], [18.8, 22.4, -160.4, -154.7]];
const inUs = (lat: number, lon: number) => US_BOXES.some(([s, n, w, e]) => lat >= s && lat <= n && lon >= w && lon <= e);

export type Coverage = "covers" | "partial" | "outside";

export function coverageOf(src: Pick<CatalogSource, "coverage">, area: Area | null): Coverage {
  if (!area) return "covers";
  const c = src.coverage;
  if (c.kind === "global") return "covers";
  if (c.kind === "lat") {
    if (area.south >= c.south && area.north <= c.north) return "covers";
    if (area.south >= c.north || area.north <= c.south) return "outside";
    return "partial";
  }
  const pts = [[area.south, area.west], [area.south, area.east], [area.north, area.west], [area.north, area.east], [(area.south + area.north) / 2, (area.west + area.east) / 2]];
  const n = pts.filter(([la, lo]) => inUs(la, lo)).length;
  return n === pts.length ? "covers" : n === 0 ? "outside" : "partial";
}

/** How many 1-degree tiles a box touches (a tiled source, GLO-30, is fetched a tile at a time). */
export function tilesFor(area: Area | null): number {
  if (!area) return 1;
  const cols = Math.max(1, Math.ceil(area.east) - Math.floor(area.west));
  const rows = Math.max(1, Math.ceil(area.north) - Math.floor(area.south));
  return cols * rows;
}

const degWords = (lat: number) => `${Math.abs(lat)}°${lat >= 0 ? "N" : "S"}`;

/**
 * The catalog made into rows for one area, in this build. `mode` grays what this build cannot get (cut2: rain; cut3:
 * every Get). A source outside the area's latitude band is unavailable, with the words for it, and says which sibling
 * covers it ("Outside v2's coverage (50°N to 50°S); use v3").
 */
export function offersFor(area: Area | null, mode: DownloadMode = "live", catalog: CatalogSnapshot = CATALOG): DataOffer[] {
  const base = catalog.sources.map((s): DataOffer => {
    const cov = coverageOf(s, area);
    let status = s.status, reason = s.reason ?? null, note: string | null = null;
    if (cov !== "covers") {
      if (s.coverage.kind === "us") {
        if (cov === "outside") { status = "unavailable"; reason = "United States only"; }
        else note = "Part of this area lies outside the United States.";
      } else if (s.coverage.kind === "lat") {
        const band = `${degWords(s.coverage.north)} to ${degWords(s.coverage.south)}`;
        const name = s.shortTitle ?? s.title;
        note = cov === "outside" ? `Outside ${name}'s coverage (${band})` : `Part of this area is outside ${name}'s coverage (${band})`;
        if (s.status === "ready") { status = "unavailable"; reason = note; }
      }
    }
    if (status === "ready") {
      const rain = s.exclusiveGroup === "rain";
      if (mode === "cut3" || (mode === "cut2" && rain)) { status = "later"; reason = LATER; }
    }
    return { ...s, status, reason, coverageNote: note, partial: cov === "partial" };
  });
  // Name the sibling that does cover the area.
  for (const o of base) {
    if (o.status === "unavailable" && o.exclusiveGroup && o.coverageNote && !/use v/.test(o.coverageNote)) {
      const sib = base.find((x) => x.id !== o.id && x.exclusiveGroup === o.exclusiveGroup && x.status === "ready");
      if (sib) { o.coverageNote += `; use ${sib.shortTitle ?? sib.title}`; o.reason = o.coverageNote; }
    }
  }
  return base;
}

export const isReady = (o: DataOffer) => o.status === "ready";
/** Grayed with a label: visible, reduced contrast, `aria-disabled`, never a button. */
export const isGrayed = (o: Pick<DataOffer, "status">) => o.status === "later" || o.status === "not-checked";
/** The words on a grayed row: "Coming soon" or "Not checked by the Logos project". */
export function grayedWords(o: Pick<DataOffer, "status" | "reason">): string | null {
  if (o.status === "later") return LATER;
  if (o.status === "not-checked") return NOT_CHECKED;
  return null;
}

/** The rain choice: the sources that exclude each other (CHIRPS v3, v2), preselected one first. */
export function rainChoices(offers: DataOffer[]): DataOffer[] {
  return offers.filter((o) => o.exclusiveGroup === "rain" && o.cadence === "yearly").sort((a, b) => Number(!!b.preselected) - Number(!!a.preselected));
}

/** One folder layer is the fetched copy of this offer when it carries its variable's name and says so (source or path). */
export function inFolder(offer: DataOffer, state: WorldInfoWide | null): boolean {
  if (!state || !offer.variable) return false;
  const plain = (s: string) => s.toLowerCase().replace(/\.0(?![0-9])/g, "");
  return state.layers.some((l) => {
    if (l.name !== offer.variable) return false;
    // When the layer says where it came from, that must be this source (v3 in the folder is not v2); otherwise its path will do.
    return l.source ? plain(l.source).includes(plain(offer.title)) : (l.file ?? "").startsWith(`data/${offer.variable}`);
  });
}

// ---- the host's world info, tolerant of the thin shape --------------------------------------------------------

const str = (v: unknown): string | null => (typeof v === "string" ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** Only a score recorded in logos.toml: a finite number from 0 to 1. Never worked out here. */
export function recordedScore(v: unknown): number | null {
  const n = num(v);
  return n !== null && n >= 0 && n <= 1 ? n : null;
}

/** Reads `landscape_world_info`'s answer, the thin shape or the widened one, into the widened shape. */
export function widenWorldInfo(raw: unknown): WorldInfoWide | null {
  if (!raw || typeof raw !== "object") return null;
  const r = raw as Record<string, any>;
  const uses: string[] = Array.isArray(r.uses) ? r.uses.filter((x: unknown) => typeof x === "string") : [];
  const layers: LayerInfoWide[] = (Array.isArray(r.layers) ? r.layers : []).map((l: any): LayerInfoWide => {
    const variants: VariantInfo[] = (Array.isArray(l?.variants) ? l.variants : []).map((v: any) => ({
      eraTag: str(v?.eraTag) ?? "", era: num(v?.era), file: str(v?.file), basis: str(v?.basis), confidence: recordedScore(v?.confidence), present: v?.present !== false,
    }));
    const name = str(l?.name) ?? "";
    const span = Array.isArray(l?.span) && l.span.length === 2 && num(l.span[0]) !== null && num(l.span[1]) !== null ? ([l.span[0], l.span[1]] as [number, number]) : null;
    return {
      name, kind: str(l?.kind) ?? "", group: str(l?.group), era: num(l?.era), file: str(l?.file), basis: str(l?.basis), confidence: recordedScore(l?.confidence),
      description: str(l?.description), usedByModel: typeof l?.usedByModel === "boolean" ? l.usedByModel : uses.length ? uses.includes(name) || uses.includes(str(l?.kind) ?? "\0") : true,
      variants, source: str(l?.source), license: str(l?.license), span,
    };
  });
  const eraSets: Record<string, Record<string, number | null>> = {};
  if (r.eraSets && typeof r.eraSets === "object") for (const [k, v] of Object.entries(r.eraSets)) {
    eraSets[k] = {};
    if (v && typeof v === "object") for (const [g, y] of Object.entries(v as object)) eraSets[k][g] = num(y);
  }
  const groups: Record<string, string[]> = {};
  if (r.groups && typeof r.groups === "object") for (const [g, v] of Object.entries(r.groups)) groups[g] = Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  return {
    name: str(r.name), era: num(r.era), eraLabel: str(r.eraLabel), eraSet: str(r.eraSet), eraSets, groups, uses, erasMixed: r.erasMixed === true,
    place: r.place && typeof r.place === "object" ? (r.place as WorldInfoWide["place"]) : null, layers,
  };
}

/** True when the folder holds any data layer (a new place has none until it is built). */
export const hasFolderData = (s: WorldInfoWide | null) => !!s && s.layers.length > 0;

// ---- era groups and sets --------------------------------------------------------------------------------------------

const GROUP_LABELS: Record<string, string> = {
  land: "Land", water: "Water", cover: "Cover and use", built: "Built", weather: "Weather", soils: "Soils", records: "Records",
};
export function groupLabel(g: string): string {
  return GROUP_LABELS[g] ?? (g ? g.charAt(0).toUpperCase() + g.slice(1).replace(/[-_]/g, " ") : "Other");
}

/** "weather 2017": what an era set changes. */
export function eraSetGloss(set: Record<string, number | null>, today = thisYear()): string {
  const parts = Object.entries(set).filter(([, y]) => y !== null).map(([g, y]) => `${g.toLowerCase().replace(/[-_]/g, " ")} ${formatYear(y as number, today)}`);
  return parts.join(", ") || "no changes";
}

export interface EraSetChoice { name: string; gloss: string; current: boolean }
export function eraSetChoices(state: WorldInfoWide | null, today = thisYear()): EraSetChoice[] {
  if (!state) return [];
  return Object.entries(state.eraSets).map(([name, set]) => ({ name, gloss: eraSetGloss(set, today), current: name === state.eraSet }));
}

/** Per-group lines for groups whose era under the current era set differs from the model's era. */
export interface GroupEraLine { group: string; label: string; era: number; setName: string; text: string }
export function groupEraLines(state: WorldInfoWide | null, today = thisYear()): GroupEraLine[] {
  if (!state || state.era === null || !state.eraSet) return [];
  const set = state.eraSets[state.eraSet];
  if (!set) return [];
  const out: GroupEraLine[] = [];
  for (const [g, y] of Object.entries(set)) {
    if (y === null || y === state.era) continue;
    out.push({ group: g, label: groupLabel(g), era: y, setName: state.eraSet, text: `${groupLabel(g)}: ${formatYear(y, today)}, from the era set ${state.eraSet}` });
  }
  return out;
}

/** "Previewing 2017. The model still runs its era set as-it-was (1935). To run another era, pick one in My eras." */
export function previewLine(state: WorldInfoWide | null, thumbEra: number, today = thisYear()): string | null {
  if (!state || state.era === null || !state.eraSet || thumbEra === state.era) return null;
  return `Previewing ${formatYear(thumbEra, today)}. The model still runs its era set ${state.eraSet} (${formatYear(state.era, today)}). To run another era, pick one in My eras.`;
}

export interface MixedEras { mixed: boolean; parts: string[]; sentence: string | null }
/**
 * The mixed-eras flag, worked out from the era set (not the stored `mixed_eras` field): the groups whose era
 * differs from the base era, and series whose years do not include it. "This model combines eras: land 1935, weather 2017."
 */
export function mixedEras(o: { baseEra: number | null; groupEras?: Record<string, number | null>; series?: { label: string; from: number; to: number }[]; today?: number }): MixedEras {
  const today = o.today ?? thisYear();
  const base = o.baseEra;
  if (base === null) return { mixed: false, parts: [], sentence: null };
  const parts: string[] = [];
  for (const [g, y] of Object.entries(o.groupEras ?? {})) if (y !== null && y !== base) parts.push(`${g.toLowerCase().replace(/[-_]/g, " ")} ${formatYear(y, today)}`);
  for (const s of o.series ?? []) if (base < s.from || (base > s.to && base < today)) parts.push(`${s.label} ${yearRange(s.from, s.to)}`);
  if (!parts.length) return { mixed: false, parts, sentence: null };
  return { mixed: true, parts, sentence: `This model combines eras: land ${formatYear(base, today)}, ${parts.join(", ")}.` };
}

/** The mixed flag for a folder, from its current era set. */
export function mixedFromState(state: WorldInfoWide | null, today = thisYear()): MixedEras {
  if (!state) return { mixed: false, parts: [], sentence: null };
  const set = state.eraSet ? state.eraSets[state.eraSet] ?? {} : {};
  return mixedEras({ baseEra: state.era, groupEras: set, today });
}

// ---- basis chips ------------------------------------------------------------------------------------------------------

export const BASIS: Record<BasisId, { glyph: string; word: string; tip: string }> = {
  observed: { glyph: "●", word: "Observed", tip: "From a source made close to this era" },
  reconstructed: { glyph: "◐", word: "Reconstructed", tip: "Worked out from evidence (pollen, tree rings, a model)" },
  corrected: { glyph: "◑", word: "Corrected", tip: "Today's data, changed by steps you can read" },
  analog: { glyph: "◒", word: "Analog", tip: "Borrowed from a similar place that wasn't built over" },
  standin: { glyph: "○", word: "Stand-in", tip: "Today's data, shown as it is. A placeholder" },
  assumed: { glyph: "◌", word: "Assumed", tip: "A default or a guess" },
  none: { glyph: "✕", word: "None", tip: "Nothing here. The model runs without it, or can't" },
};

/** A recorded basis ("stand-in", "Observed") as a chip id, or null when it is not one Logos knows. */
export function normalizeBasis(s: string | null | undefined): BasisId | null {
  if (!s) return null;
  const k = s.toLowerCase().replace(/[^a-z]/g, "");
  if (k === "analogue") return "analog";
  return k in BASIS ? (k as BasisId) : null;
}

/**
 * The basis a catalog source would have at an era: inside its span Observed; a snapshot or static source outside
 * it a Stand-in ("today's data, shown as it is"); a series outside its years None.
 */
export function basisAt(o: Pick<CatalogSource, "shape" | "from" | "to">, era: number, today = thisYear()): { basis: BasisId; words: string } {
  if (o.shape === "series" && o.from !== null && o.to !== null) {
    return era >= o.from && era <= o.to ? { basis: "observed", words: `measured ${yearRange(o.from, o.to)}` } : { basis: "none", words: `nothing for ${formatYear(era, today)}` };
  }
  if (o.from !== null && o.to !== null) {
    return era >= o.from ? { basis: "observed", words: `measured ${yearRange(o.from, o.to)}` } : { basis: "standin", words: `today's data, shown as it is (measured ${yearRange(o.from, o.to)})` };
  }
  return era >= today ? { basis: "observed", words: "as it is now" } : { basis: "standin", words: "today's data, shown as it is" };
}

/** A series row's chip: its own years, whatever the slider says. */
export function seriesBasis(years: EraWindow): { basis: BasisId; words: string } {
  return { basis: "observed", words: `each year its own record, ${yearRange(years.from, years.to)}` };
}

export interface LayerAtEra { era: number | null; basis: BasisId | null; confidence: number | null; file: string | null; exact: boolean; variantTag: string | null }
/**
 * What a folder layer holds nearest an era: the layer itself (at its own era, or the world's) or one of its present
 * variants, whichever is closest. The ribbon of an existing world is steps between these recorded variants.
 */
export function layerAtEra(layer: LayerInfoWide, era: number | null, baseEra: number | null): LayerAtEra {
  const own: LayerAtEra = { era: layer.era ?? baseEra, basis: normalizeBasis(layer.basis), confidence: recordedScore(layer.confidence), file: layer.file, exact: false, variantTag: null };
  let best = own;
  if (era !== null) {
    let bd = own.era === null ? Infinity : Math.abs(own.era - era);
    for (const v of layer.variants) {
      if (!v.present || v.era === null) continue;
      const d = Math.abs(v.era - era);
      if (d < bd) { bd = d; best = { era: v.era, basis: normalizeBasis(v.basis), confidence: recordedScore(v.confidence), file: v.file, exact: false, variantTag: v.eraTag }; }
    }
    best = { ...best, exact: best.era === era };
  }
  return best;
}

/** The eras a layer is held for: its own, and each present variant's. */
export function heldEras(layer: LayerInfoWide, baseEra: number | null): number[] {
  const out = new Set<number>();
  const own = layer.era ?? baseEra;
  if (own !== null) out.add(own);
  for (const v of layer.variants) if (v.present && v.era !== null) out.add(v.era);
  return [...out].sort((a, b) => a - b);
}

// ---- the bar: recorded scores only --------------------------------------------------------------------------------------

export interface BarBand { from: number; to: number; label: string; tone: "low" | "mid" | "high" }
/** The confidence bar's bands, good end on the right. */
export const CONFIDENCE_BANDS: BarBand[] = [
  { from: 0, to: 0.4, label: "Mostly a stand-in", tone: "low" },
  { from: 0.4, to: 0.7, label: "Partly supported", tone: "mid" },
  { from: 0.7, to: 1, label: "Well supported", tone: "high" },
];

export function bandOf(v: number | null): BarBand | null {
  if (v === null) return null;
  return CONFIDENCE_BANDS.find((b) => v < b.to) ?? CONFIDENCE_BANDS[CONFIDENCE_BANDS.length - 1];
}
export const bandWords = (v: number | null) => bandOf(v)?.label ?? "Not available";
export const score2 = (v: number | null) => (v === null ? "–" : v.toFixed(2));

/** Where a missing score comes from, for the words under the empty bar. */
export type NoScoreCase = "folder" | "catalog" | "fetched";
export function noScoreCaption(c: NoScoreCase): string {
  return c === "catalog" ? `${NO_SCORE}: a score once the data are in` : c === "fetched" ? "Scores for new data: Coming soon" : NO_SCORE;
}

/** The bar for a value. A null value is the hatched, empty bar, never a made-up number. */
export function barFor(v: number | null, opts: { missing?: NoScoreCase; recordedFor?: number | null; weak?: string; today?: number } = {}): BarView {
  const s = recordedScore(v);
  const b = bandOf(s);
  if (s === null || !b) {
    const caption = noScoreCaption(opts.missing ?? "folder");
    return { value: null, band: null, words: "Not available", valueText: "not available", caption };
  }
  const rec = opts.recordedFor != null ? `, recorded for ${formatYear(opts.recordedFor, opts.today)}` : "";
  return {
    value: s, band: b.tone, words: b.label,
    valueText: `${score2(s)}, ${b.label.toLowerCase()}${opts.weak ? `, the weakest part is ${opts.weak}` : ""}`,
    caption: `${score2(s)} ${b.label}${rec}`,
  };
}

// ---- the axis, the stops and the thumb ------------------------------------------------------------------------------

/** A piecewise-linear axis through [year, fraction] knots. */
export function makeAxis(knots: [number, number][]): Axis {
  const ks = knots.slice().sort((a, b) => a[0] - b[0]);
  const toF = (y: number) => {
    if (y <= ks[0][0]) return ks[0][1];
    for (let i = 1; i < ks.length; i++) { const [y0, f0] = ks[i - 1], [y1, f1] = ks[i]; if (y <= y1) return y1 === y0 ? f1 : f0 + ((f1 - f0) * (y - y0)) / (y1 - y0); }
    return ks[ks.length - 1][1];
  };
  const toY = (f: number) => {
    if (f <= ks[0][1]) return ks[0][0];
    for (let i = 1; i < ks.length; i++) { const [y0, f0] = ks[i - 1], [y1, f1] = ks[i]; if (f <= f1) return f1 === f0 ? y1 : y0 + ((y1 - y0) * (f - f0)) / (f1 - f0); }
    return ks[ks.length - 1][0];
  };
  return { start: ks[0][0], end: ks[ks.length - 1][0], toF, toY };
}

/**
 * An axis from `start` to today, stretched where stops crowd: a year takes more room the nearer it is to today
 * (weights 1 before 1500, 4 to 1900, 16 to 1950, 24 after), so the last 200 years take about as much room as the 2,000
 * before them.
 */
export function defaultAxis(start: number, today = thisYear()): Axis {
  const cuts = [1500, 1900, 1950].filter((c) => c > start && c < today);
  const edges = [start, ...cuts, today];
  // The weight of a segment depends on where it sits, not on how many segments there are.
  const weightOf = (a: number) => (a < 1500 ? 1 : a < 1900 ? 4 : a < 1950 ? 16 : 24);
  const total = edges.slice(1).reduce((t, e, i) => t + (e - edges[i]) * weightOf(edges[i]), 0);
  const knots: [number, number][] = [[start, 0]];
  let acc = 0;
  for (let i = 1; i < edges.length; i++) { acc += ((edges[i] - edges[i - 1]) * weightOf(edges[i - 1])) / total; knots.push([edges[i], i === edges.length - 1 ? 1 : acc]); }
  return makeAxis(knots);
}

const floorTo = (y: number, step: number) => Math.floor(y / step) * step;

/**
 * The axis for a set of stops and bands: from the earliest stop or band start rounded down to a decade, never later
 * than 1900; Deep time starts at 1000 BC or earlier. A typed year before the start widens it to Deep time.
 */
export function axisFor(o: { stops: Stop[]; bands?: Band[]; deep?: boolean; typed?: number | null; today?: number }): { axis: Axis; deep: boolean } {
  const today = o.today ?? thisYear();
  const years = [...o.stops.filter((s) => s.kind !== "today").map((s) => s.year), ...(o.bands ?? []).map((b) => b.from)];
  const earliest = years.length ? Math.min(...years) : today;
  let start = Math.min(1900, floorTo(earliest, 10));
  let deep = !!o.deep;
  if (o.typed != null && o.typed < start) deep = true;
  if (deep) start = Math.min(-1000, floorTo(Math.min(earliest, o.typed ?? earliest), 100));
  return { axis: defaultAxis(start, today), deep };
}

export interface StopInput {
  state: WorldInfoWide | null;
  offers: DataOffer[];
  added?: PendingFile[];
  today?: number;
}

interface Candidate { year: number; kind: StopKind; label: string | null; keep: boolean; user: boolean; note: string; source: string }

/**
 * Where data are, on the slider: every variant era in the folder and each layer's own era, each era
 * set's group eras, the model's base era, the user's files, the editions of sources this build can fetch (a grayed
 * source's editions are not stops), and Today. Stops from different sources within two years merge into one whose
 * tooltip lists both; two editions of one source never merge.
 */
export function stopsFor(input: StopInput): Stop[] {
  const today = input.today ?? thisYear();
  const c: Candidate[] = [];
  const st = input.state;
  if (st) {
    if (st.era !== null) c.push({ year: st.era, kind: "base", label: formatYear(st.era, today), keep: true, user: false, note: "the model's era", source: "base" });
    for (const l of st.layers) {
      if (l.era !== null) c.push({ year: l.era, kind: "folder", label: null, keep: false, user: false, note: l.name, source: `layer:${l.name}` });
      for (const v of l.variants) if (v.present && v.era !== null) c.push({ year: v.era, kind: "folder", label: `${v.era} ${l.name}`, keep: true, user: false, note: `${l.name}, variant ${v.eraTag}`, source: `layer:${l.name}` });
    }
    for (const [name, set] of Object.entries(st.eraSets)) for (const [g, y] of Object.entries(set)) {
      if (y === null) continue;
      c.push({ year: y, kind: "set", label: `${y} ${g.toLowerCase().replace(/[-_]/g, " ")}`, keep: true, user: false, note: `era set ${name}: ${g} ${y}`, source: `set:${name}:${g}` });
    }
  }
  for (const f of input.added ?? []) c.push({ year: f.era, kind: "user", label: f.short, keep: true, user: true, note: `your file: ${f.name}`, source: `file:${f.name}` });
  for (const o of input.offers) {
    if (o.status !== "ready" || o.shape !== "edition" || o.stopYear == null || o.from === null || o.to === null) continue;
    c.push({ year: o.stopYear, kind: "catalog", label: o.stopLabel ?? null, keep: true, user: false, note: `${o.title}, acquired ${yearRange(o.from, o.to)}`, source: `offer:${o.id}` });
  }
  c.push({ year: today, kind: "today", label: null, keep: false, user: false, note: "today", source: "today" });
  c.sort((a, b) => a.year - b.year || (a.kind === "today" ? 1 : 0) - (b.kind === "today" ? 1 : 0) || (a.user ? 1 : 0) - (b.user ? 1 : 0));
  // Drop an exact repeat (the same source at the same year).
  const seen = new Set<string>();
  const uniq = c.filter((x) => { const k = `${x.year}|${x.source}`; if (seen.has(k)) return false; seen.add(k); return true; });
  const out: Stop[] = [];
  for (const x of uniq) {
    const prev = out[out.length - 1];
    if (prev && canMerge(prev, x)) {
      prev.notes.push(x.note); prev.sources.push(x.source);
      prev.label = prev.label ?? x.label; prev.keep = prev.keep || x.keep;
      if (KIND_RANK[x.kind] > KIND_RANK[prev.kind]) prev.kind = x.kind;
    } else out.push({ year: x.year, label: x.label, keep: x.keep, user: x.user, notes: [x.note], kind: x.kind, sources: [x.source] });
  }
  return out.map((s) => ({ ...s, notes: tidyNotes(s.notes) }));
}

const KIND_RANK: Record<StopKind, number> = { user: 0, catalog: 1, folder: 2, set: 3, base: 4, today: 5 };

/** A stop takes another from a different source within two years (Today only the very same year), never a second edition of one it has. */
function canMerge(prev: Stop, x: Candidate): boolean {
  if (prev.user || x.user) return false;
  if (x.kind === "today") return x.year === prev.year;
  if (prev.kind === "today") return false;
  if (x.year - prev.year > 2) return false;
  return !prev.sources.includes(x.source);
}

function tidyNotes(notes: string[]): string[] {
  const u = [...new Set(notes)];
  return u.length > 4 ? [...u.slice(0, 3), `and ${u.length - 3} more`] : u;
}

/** Continuous series as shaded spans: ticked or held series offers over the years the model runs through. */
export function bandsFor(o: { state: WorldInfoWide | null; offers: DataOffer[]; selection: DataSelection | null; today?: number }): Band[] {
  const out: Band[] = [];
  let row = 0;
  for (const of of o.offers) {
    if (of.status !== "ready" || of.shape !== "series" || of.from === null || of.to === null) continue;
    const on = !!o.selection?.ticked[of.id] || inFolder(of, o.state);
    if (!on) continue;
    const w = o.selection?.years;
    const a = w ? Math.max(of.from, w.from) : of.from, b = w ? Math.min(of.to, w.to) : of.to;
    if (a <= b) out.push({ from: a, to: b, row: row++, label: `${of.makes} (${of.title}), ${yearRange(a, b)}` });
  }
  for (const l of o.state?.layers ?? []) {
    if (l.span) out.push({ from: l.span[0], to: l.span[1], row: row++, label: `${l.name}, ${yearRange(l.span[0], l.span[1])}` });
  }
  return out;
}

/** Series layers in the folder that carry no span, so no band can be drawn for them. */
export function seriesWithoutSpan(state: WorldInfoWide | null): string[] {
  return (state?.layers ?? []).filter((l) => l.kind === "series" && !l.span).map((l) => l.name);
}

export const stopAt = (stops: Stop[], year: number) => stops.find((s) => s.year === year) ?? null;
export const nextStop = (stops: Stop[], year: number): number | null => stops.find((s) => s.year > year)?.year ?? null;
export const prevStop = (stops: Stop[], year: number): number | null => [...stops].reverse().find((s) => s.year < year)?.year ?? null;

/** Free placement rounds to 10 years before 1500, 5 before 1900 and 1 after. */
export function freeYear(raw: number): number {
  const step = raw < 1500 ? 10 : raw < 1900 ? 5 : 1;
  return Math.round(raw / step) * step;
}

/**
 * The year for a pointer at `fraction` (0 to 1) of a track `widthPx` wide: a stop within `snapPx` (8 by default),
 * unless `free` (Alt, or a long press on a phone), which places freely.
 */
export function yearAtPointer(fraction: number, widthPx: number, axis: Axis, stops: Stop[], free: boolean, snapPx = 8): number {
  const f = Math.max(0, Math.min(1, fraction));
  if (!free) {
    let best: Stop | null = null, bd = Infinity;
    for (const s of stops) { const d = Math.abs(axis.toF(s.year) - f) * widthPx; if (d <= snapPx && d < bd) { best = s; bd = d; } }
    if (best) return best.year;
  }
  return clampYear(freeYear(axis.toY(f)), axis);
}

export const clampYear = (y: number, axis: Axis) => Math.max(axis.start, Math.min(axis.end, Math.round(y)));

export interface KeyInput { key: string; shift?: boolean; ctrl?: boolean }
/**
 * What an arrow key does to the thumb: next or previous stop; Shift: 10 years; Ctrl: 1 year; Home: the axis start;
 * End: Today. Null when the key is not one of these.
 */
export function yearAfterKey(year: number, k: KeyInput, stops: Stop[], axis: Axis): number | null {
  const fwd = k.key === "ArrowRight" || k.key === "ArrowUp", back = k.key === "ArrowLeft" || k.key === "ArrowDown";
  if (k.key === "Home") return axis.start;
  if (k.key === "End") return axis.end;
  if (fwd) return clampYear(k.shift ? year + 10 : k.ctrl ? year + 1 : nextStop(stops, year) ?? axis.end, axis);
  if (back) return clampYear(k.shift ? year - 10 : k.ctrl ? year - 1 : prevStop(stops, year) ?? axis.start, axis);
  return null;
}

/** "1935: wind, census, the model's era": the slider's spoken value. */
export function eraValueText(stops: Stop[], year: number, today = thisYear()): string {
  const s = stopAt(stops, year);
  return s ? `${formatYear(year, today)}: ${s.notes.join(", ")}` : formatYear(year, today);
}

// ---- chips under the slider ------------------------------------------------------------------------------------------

export interface EraChip { id: "today" | "earliest"; label: string; year: number | null; enabled: boolean; reason: string | null }
export interface GrayedFeature { id: string; label: string; what: string }

/** Everything drawn grayed, by id, with what each will do. */
export const GRAYED: GrayedFeature[] = [
  { id: "before-dam", label: "Before the dam", what: "a chip from the region's records: the year of a dam" },
  { id: "before-city", label: "Before the city", what: "a chip from the region's records: the city's growth" },
  { id: "save-combination", label: "Save this combination as…", what: "naming the current eras as a new era set" },
  { id: "compare-eras", label: "Compare eras…", what: "a card that writes a sweep over era sets" },
  { id: "per-group", label: "Different eras for some layers", what: "a slider per group (Land, Water, Cover and use, Weather), each with Same as the world" },
  { id: "make-model-era", label: "Make this the model's era", what: "writing the model's base era" },
  { id: "era-pack", label: "Get the whole slider", what: "an era pack that keeps sliding live offline" },
  { id: "check-newer", label: "Check for newer data", what: "a live check of the catalog" },
  { id: "monthly-rain", label: "By month or by day", what: "rain by month or day" },
  { id: "search-articles", label: "Search articles", what: "the Papers panel: articles about this place" },
  { id: "find-data", label: "Find me data on this", what: "the research assistant" },
  { id: "borrow", label: "Borrow this layer from another era", what: "using another era's copy of this layer" },
  { id: "show-on-map", label: "Show on the map", what: "the confidence eye: the layer's score on every patch" },
  { id: "precision-scores", label: "Where, when and what it means", what: "the precision scores, pieces and corrections" },
  { id: "new-data-scores", label: "Scores for new data", what: "the confidence formula for any data" },
  { id: "add-other-formats", label: "Other file formats, georeferencing, sensitive-data checks", what: "more formats, georeferencing a scanned map, and the checks" },
];
export const grayedFeature = (id: string) => GRAYED.find((g) => g.id === id) ?? null;

/**
 * The quick-pick chips: Today (always), Earliest map (only when data older than the modern ones exist: the model's era, a
 * variant or an era set's group era; otherwise disabled with its reason). My eras are the era sets; Before the dam and
 * Before the city are grayed.
 */
export function eraChips(stops: Stop[], state: WorldInfoWide | null, today = thisYear()): { quick: EraChip[]; myEras: EraSetChoice[]; myErasEmpty: string | null; grayed: GrayedFeature[] } {
  const old = stops.filter((s) => s.kind === "base" || s.kind === "folder" || s.kind === "set");
  const earliest = old.length ? Math.min(...old.map((s) => s.year)) : null;
  return {
    quick: [
      { id: "today", label: "Today", year: today, enabled: true, reason: null },
      { id: "earliest", label: "Earliest map", year: earliest, enabled: earliest !== null && earliest < today, reason: earliest === null ? "No older maps for this area" : null },
    ],
    myEras: eraSetChoices(state, today),
    myErasEmpty: Object.keys(state?.eraSets ?? {}).length ? null : "No era sets yet. A new model runs one era.",
    grayed: [grayedFeature("before-dam")!, grayedFeature("before-city")!],
  };
}

// ---- sizes and totals -------------------------------------------------------------------------------------------------

export interface SizeEstimate { lo: number; hi: number; /** True where it is a calculation, not a measurement. */ estimate: boolean; /** False: nobody knows until the server answers. */ known: boolean; note: string | null }

/** The years of a series that fall inside the window the model runs through (all of them when there is no window). */
export function seriesYears(o: Pick<CatalogSource, "from" | "to">, w: EraWindow | null): EraWindow | null {
  if (o.from === null || o.to === null) return null;
  const from = w ? Math.max(o.from, w.from) : o.from, to = w ? Math.min(o.to, w.to) : o.to;
  return from <= to ? { from, to } : null;
}

/** The measured tiles ran from 32.7 to 41.3 MB: the top of a tile's range over its smallest measured size. */
const TILE_SPREAD = 1.35;

/** Seconds the rain server lets Logos spend per month of rain: a 10 s pause before each file and 2 s between its requests, about 14 s measured (2020-11-25). */
export const RAIN_SECONDS_PER_MONTH = 14;

/** A rain download estimated over this many minutes gets a warning beside its time. */
export const RAIN_LONG_MINUTES = 45;

/** "about 1 h 24 min to download; it can take twice that or more when the rain server is busy": the time is the pauses the server asks for, not the size. */
export function rainTimeWords(months: number): string {
  const mins = Math.max(1, Math.round((months * RAIN_SECONDS_PER_MONTH) / 60));
  const words = (m: number) => (m >= 90 ? `${Math.floor(m / 60)} h ${m % 60 ? `${m % 60} min` : ""}`.trim() : `${m} min`);
  const long = mins > RAIN_LONG_MINUTES ? `. That is a long wait: pick fewer years to finish in minutes` : "";
  return `about ${words(mins)} to download; it can take twice that or more when the rain server is busy and asks Logos to wait${long}`;
}

/** Square kilometers of a box in degrees, widened by `bufferDeg` on every side (a box is close enough to the area for an estimate of a download). */
export function areaKm2(area: Area, bufferDeg = 0): number {
  const w = Math.max(0, area.east - area.west + 2 * bufferDeg), h = Math.max(0, area.north - area.south + 2 * bufferDeg);
  const mid = (area.north + area.south) / 2;
  return w * 111.32 * Math.cos((mid * Math.PI) / 180) * (h * 110.57);
}

/** "usually 5 seconds to 1½ minutes": the time an Overpass answer takes when the public server is not busy, and what happens when it is. */
export function overpassTimeWords(seconds: [number, number]): string {
  const t = (s: number) => (s < 90 ? `${Math.round(s)} seconds` : `${Math.round(s / 30) / 2} minutes`.replace(".5", "½"));
  return `usually ${t(seconds[0])} to ${t(seconds[1])}; the public map server is sometimes busy, so it can take a few minutes, and Logos asks again up to 3 times before it gives up`;
}

export function sizeOf(o: CatalogSource, ctx: { area?: Area | null; years?: EraWindow | null } = {}): SizeEstimate {
  const z = o.size;
  if (z.mbPerTile != null) {
    const area = ctx.area ?? null;
    const tiles = tilesFor(area);
    // Logos asks the server only for the part of each tile that lies inside the area, so what comes down is the share of a tile the
    // area covers (tiles differ in size, so a range), never the whole of every tile it touches.
    const share = area ? Math.min(tiles, Math.max(0, (area.east - area.west) * (area.north - area.south))) : 1;
    const lo = Math.max(0.1, z.mbPerTile * share), hi = Math.max(0.2, z.mbPerTile * TILE_SPREAD * share);
    return { lo, hi, estimate: true, known: true, note: !area || share >= 0.95 * tiles && tiles === 1
      ? `${tiles === 1 ? "1 tile" : `${tiles} tiles`} of 1 degree; a whole tile is about ${Math.round(z.mbPerTile)} to ${Math.round(z.mbPerTile * TILE_SPREAD)} MB`
      : `This area touches ${tiles === 1 ? "1 tile" : `${tiles} tiles`} of 1 degree (a whole tile is about ${Math.round(z.mbPerTile)} to ${Math.round(z.mbPerTile * TILE_SPREAD)} MB), but Logos downloads only the part inside your area, so it is ${mbText(lo, hi)}. The land kept in the model is smaller still. Nothing downloads before you press Build` };
  }
  if (z.mbPerYear) {
    const y = seriesYears(o, ctx.years ?? null);
    const n = y ? y.to - y.from + 1 : 0;
    return { lo: z.mbPerYear[0] * n, hi: z.mbPerYear[1] * n, estimate: true, known: true, note: [z.note ?? "estimate", n > 0 ? rainTimeWords(n * 12) : null].filter(Boolean).join("; ") };
  }
  if (z.mbPerKm2) {
    const area = ctx.area ?? null;
    const floor = z.minMb ?? 0.05;
    const km2 = area ? areaKm2(area, z.bufferDeg ?? 0) : null;
    const lo = Math.max(floor, (km2 ?? 0) * z.mbPerKm2[0]), hi = Math.max(lo * 2, (km2 ?? 0) * z.mbPerKm2[1]);
    return { lo, hi, estimate: true, known: area !== null, note: [z.note ?? "estimate", km2 !== null ? `about ${Math.round(km2).toLocaleString("en-US")} square km asked for` : null, z.seconds ? overpassTimeWords(z.seconds) : null].filter(Boolean).join("; ") };
  }
  if (z.mb) return { lo: z.mb[0], hi: z.mb[1], estimate: z.estimate, known: true, note: z.note ?? null };
  return { lo: 0, hi: 0, estimate: true, known: false, note: z.note ?? "size unknown until the server answers" };
}

/** "32.7 MB", or "~48–53 MB" for a range. */
export function mbText(lo: number, hi: number): string {
  if (Math.abs(hi - lo) < 0.05) return `${lo.toFixed(1)} MB`;
  return `~${Math.round(lo)}–${Math.round(hi)} MB`;
}
export function sizeText(s: SizeEstimate): string { return s.known ? mbText(s.lo, s.hi) : "size unknown until the server answers"; }

export interface SizeSum { knownMB: number; estLo: number; estHi: number; unknown: number; totalLo: number; totalHi: number; text: string }
/** One total over many: measured sizes added exactly, estimates as a range, unknown ones counted and named. */
export function sumSizes(list: SizeEstimate[]): SizeSum {
  let known = 0, el = 0, eh = 0, unk = 0;
  for (const s of list) { if (!s.known) unk++; else if (s.estimate) { el += s.lo; eh += s.hi; } else known += s.lo; }
  const lo = known + el, hi = known + eh;
  const t = lo || hi ? mbText(lo, hi) : "";
  return { knownMB: known, estLo: el, estHi: eh, unknown: unk, totalLo: lo, totalHi: hi, text: [t, unk ? `${unk} size unknown` : ""].filter(Boolean).join(" + ") };
}

export interface SourceTotals { count: number; licenses: number; text: string }
/** The Source view's totals line: "2 sources · 32.7 MB known · ~15–20 MB estimated · 2 licenses". */
export function sourceTotals(items: PressItem[]): SourceTotals {
  const sum = sumSizes(items.map((i) => i.size));
  const lic = new Set(items.map((i) => i.license)).size;
  const parts = [`${items.length} source${items.length === 1 ? "" : "s"}`];
  if (sum.knownMB) parts.push(`${sum.knownMB.toFixed(1)} MB known`);
  if (sum.estHi) parts.push(`${mbText(sum.estLo, sum.estHi)} estimated`);
  if (sum.unknown) parts.push(`${sum.unknown} size unknown`);
  if (!sum.knownMB && !sum.estHi && !sum.unknown) parts.push("0 MB");
  parts.push(`${lic} license${lic === 1 ? "" : "s"}`);
  return { count: items.length, licenses: lic, text: parts.join(" · ") };
}

// ---- rain: the source choice (CHIRPS v3 preselected, v2 selectable) ---------------------------------------------------

export interface RainView { id: string; title: string; shortTitle: string; preselected: boolean; available: boolean; reason: string | null; license: string; credit: string; endNote: string | null; years: EraWindow }
/** v3 and v2 as the choice control shows them: each with its credit line, v2's end note and the coverage rule. */
export function rainViews(offers: DataOffer[]): RainView[] {
  return rainChoices(offers).map((o) => ({
    id: o.id, title: o.title, shortTitle: o.shortTitle ?? o.title, preselected: !!o.preselected, available: o.status === "ready",
    reason: o.status === "ready" ? null : o.reason ?? o.coverageNote, license: o.license, credit: o.credit, endNote: o.endNote ?? null,
    years: { from: o.from ?? 0, to: o.to ?? 0 },
  }));
}

/** Years typed for a series, held to the source's own span. `message` says what changed ("CHIRPS v3 has 1981 to 2025."). */
export function clampYears(o: Pick<CatalogSource, "title" | "from" | "to">, w: EraWindow): { years: EraWindow; changed: boolean; message: string | null } {
  if (o.from === null || o.to === null) return { years: w, changed: false, message: null };
  let a = Math.round(Math.max(o.from, Math.min(w.from, o.to))), b = Math.round(Math.min(o.to, Math.max(w.to, o.from)));
  if (a > b) [a, b] = [b, a];
  const changed = a !== w.from || b !== w.to;
  return { years: { from: a, to: b }, changed, message: changed ? `${o.title} has ${o.from} to ${o.to}.` : null };
}

// ---- the user's choices ------------------------------------------------------------------------------------------------

/** What the thumb is at, ticks, the rain source, years, added files. Switching views keeps it. */
export function emptySelection(today = thisYear()): DataSelection {
  return { era: today, ticked: {}, rainSource: DEFAULT_RAIN_SOURCE, years: null, windows: {}, added: [], always: false };
}

/** A row of the Era view: one layer slot, with the sources that could fill it (rain has two). */
export interface LayerSlot { key: string; title: string; variable: string | null; offers: DataOffer[]; chosen: DataOffer }
export function layerSlots(offers: DataOffer[], sel: DataSelection): LayerSlot[] {
  const slots: LayerSlot[] = [];
  for (const o of offers) {
    if (o.status !== "ready") continue;
    const key = o.exclusiveGroup ?? o.id;
    let slot = slots.find((s) => s.key === key);
    if (!slot) { slot = { key, title: o.makes, variable: o.variable, offers: [], chosen: o }; slots.push(slot); }
    slot.offers.push(o);
  }
  for (const s of slots) s.chosen = s.offers.find((o) => o.id === sel.rainSource) ?? s.offers.find((o) => o.preselected) ?? s.offers[0];
  return slots;
}

/**
 * The first selection for a view. The Era view ticks the layers the world would use when the area is new (still nothing
 * is fetched until the press); an existing folder, and the Source view, start with nothing ticked.
 */
export function defaultSelection(view: DataView, ctx: { state: WorldInfoWide | null; offers: DataOffer[]; today?: number; eras?: [number, number][] }): DataSelection {
  const today = ctx.today ?? thisYear();
  const sel = emptySelection(today);
  sel.era = ctx.state && ctx.state.era !== null ? ctx.state.era : today;
  // The years follow the model's era; a modern model gets 1991 to 2020. The source is the first built one that has some of those
  // years (an old era picks GPCC, which starts in 1891, not CHIRPS, which starts in 1981). When none does, rain is not ticked and
  // the years stay as the era says: the rain list says in plain words that no source Logos can fetch has them.
  const span = defaultRainSpan(ctx.eras);
  const choices = rainChoices(ctx.offers).filter((o) => o.status === "ready");
  const rain = choices.find((o) => (o.from ?? -Infinity) <= span[1] && (o.to ?? Infinity) >= span[0]);
  if (rain) {
    sel.rainSource = rain.id;
    sel.years = clampYears(rain, { from: span[0], to: span[1] }).years;
  } else if (choices.length) {
    sel.years = { from: span[0], to: span[1] };
  }
  if (view === "eras" && !hasFolderData(ctx.state)) {
    for (const s of layerSlots(ctx.offers, sel)) if (!s.chosen.optional) sel.ticked[s.chosen.id] = true;
    if (!rain) for (const o of choices) sel.ticked[o.id] = false;
  }
  return sel;
}

/** Ticks a source. Rain sources exclude each other, like radio buttons: ticking one clears the other. */
export function toggleOffer(sel: DataSelection, id: string, offers: DataOffer[], on?: boolean): DataSelection {
  const o = offers.find((x) => x.id === id);
  if (!o || o.status !== "ready") return sel;
  const next = on ?? !sel.ticked[id];
  const ticked = { ...sel.ticked };
  if (o.exclusiveGroup) for (const x of offers) if (x.exclusiveGroup === o.exclusiveGroup) ticked[x.id] = false;
  ticked[id] = next;
  if (!o.exclusiveGroup) return { ...sel, ticked };
  return setRain({ ...sel, ticked }, o);
}

function setRain(sel: DataSelection, o: DataOffer): DataSelection {
  const w = sel.years ?? { from: o.from ?? 0, to: o.to ?? 0 };
  return { ...sel, rainSource: o.id, years: clampYears(o, { from: w.from, to: Math.max(w.to, o.to ?? w.to) }).years };
}

/** Chooses CHIRPS v3 or v2. A tick moves with the choice; the years are held to the source's span. */
export function setRainSource(sel: DataSelection, id: string, offers: DataOffer[]): DataSelection {
  const o = offers.find((x) => x.id === id && x.exclusiveGroup === "rain");
  if (!o || o.status !== "ready") return sel;
  const was = Object.entries(sel.ticked).some(([k, v]) => v && offers.find((x) => x.id === k)?.exclusiveGroup === "rain");
  const ticked = { ...sel.ticked };
  for (const x of offers) if (x.exclusiveGroup === "rain") ticked[x.id] = false;
  if (was) ticked[id] = true;
  return setRain({ ...sel, ticked }, o);
}

export function setYears(sel: DataSelection, offers: DataOffer[], w: EraWindow): { sel: DataSelection; message: string | null } {
  const o = offers.find((x) => x.id === sel.rainSource);
  if (!o) return { sel: { ...sel, years: w }, message: null };
  const r = clampYears(o, w);
  return { sel: { ...sel, years: r.years }, message: r.message };
}

/** A file to add is refused without the attestation: "I have the right to use this file". */
export function attestationProblem(f: Pick<PendingFile, "attested">): string | null {
  return f.attested ? null : "Confirm you have the right to use this file.";
}
export function addFile(sel: DataSelection, f: PendingFile): { ok: true; sel: DataSelection } | { ok: false; message: string } {
  const p = attestationProblem(f);
  if (p) return { ok: false, message: p };
  return { ok: true, sel: { ...sel, added: [...sel.added.filter((x) => x.name !== f.name), f] } };
}

// ---- the press: all its wordings ---------------------------------------------------------------------------------------

export interface PressItem { id: string; title: string; short: string; what: string; size: SizeEstimate; license: string; credit: string; endNote: string | null; years: EraWindow | null; kind: "get" | "copy" }

/** What would be fetched (and, in the picker, copied) now: ticked ready sources not already in the folder. */
export function pressItems(sel: DataSelection, offers: DataOffer[], ctx: { state: WorldInfoWide | null; area?: Area | null; host: DataHost }): PressItem[] {
  const items: PressItem[] = [];
  for (const o of offers) {
    if (o.status !== "ready" || !sel.ticked[o.id] || inFolder(o, ctx.state)) continue;
    const series = o.shape === "series";
    const years = series ? seriesYears(o, sel.years) : null;
    if (series && !years) continue;
    const short = series ? `${o.variable ?? o.makes.toLowerCase()} ${yearRange(years!.from, years!.to)}` : o.stopLabel ? o.stopLabel.replace(/ \d{4}.*$/, "") : o.variable ?? o.makes.toLowerCase();
    items.push({
      id: o.id, title: o.title, short, what: series ? `${o.makes.toLowerCase()}, ${yearRange(years!.from, years!.to)}` : o.makes.toLowerCase(),
      size: sizeOf(o, { area: ctx.area, years: sel.years }), license: o.license, credit: o.credit, endNote: o.endNote ?? null, years, kind: "get",
    });
  }
  if (ctx.host === "picker") {
    for (const f of sel.added) items.push({ id: `file:${f.name}`, title: f.name, short: f.short, what: f.kind, size: { lo: 0, hi: 0, estimate: false, known: true, note: "copied from your computer" }, license: f.license, credit: f.source, endNote: null, years: null, kind: "copy" });
  }
  return items;
}

/**
 * Nothing Logos can get has any node for this area: then the Era view's Get is disabled and says
 * so. An era with no node of its own is not "nothing": the nearest node is used (`nearestNode`).
 * The `era` parameter is unused.
 */
export function nothingCovers(offers: DataOffer[], _era?: number, today = thisYear()): boolean {
  return !offers.some((o) => o.status === "ready" && sourceNodes(o, null, today).length > 0);
}

/** Every layer slot this build can fill is already in the folder. */
export function allInFolder(offers: DataOffer[], state: WorldInfoWide | null): boolean {
  const ready = offers.filter((o) => o.status === "ready" && !o.optional);
  if (!ready.length) return false;
  const groups = new Map<string, DataOffer[]>();
  for (const o of ready) groups.set(o.exclusiveGroup ?? o.id, [...(groups.get(o.exclusiveGroup ?? o.id) ?? []), o]);
  return [...groups.values()].every((g) => g.some((o) => inFolder(o, state)));
}

export type PressKind = "get" | "in-folder" | "nothing-ticked" | "nothing-covers" | "later" | "offline";
export interface PressView {
  kind: PressKind;
  /** The Get button's words; null when there is no button. */
  label: string | null;
  /** A real, live button. False for a disabled or grayed one. */
  enabled: boolean;
  /** Grayed with the later-release label, never a button. */
  grayed: boolean;
  /** Short words beside it: "Tick a layer to get it", "Coming soon". */
  note: string | null;
  /** The line over it. */
  line: string | null;
  /** The picker's step 3 has "Next: Build" instead of a Get button (nothing is fetched before Build). */
  next: string | null;
  items: PressItem[];
  totals: SourceTotals;
  sum: SizeSum;
}

const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
const listAnd = (xs: string[]) => (xs.length <= 1 ? xs.join("") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`);

/**
 * What the Get press says in each state. Era view: "Get this era (~48–53 MB: elevation, rain 1981–2025)";
 * Source view: "Get 2 sources (~48–53 MB)". Picker: "Next: Build" and what Build will get.
 */
export function pressFor(o: {
  view: DataView; host: DataHost; selection: DataSelection; offers: DataOffer[]; state: WorldInfoWide | null;
  mode?: DownloadMode; area?: Area | null; today?: number;
}): PressView {
  const mode = o.mode ?? "live";
  const today = o.today ?? thisYear();
  const items = pressItems(o.selection, o.offers, { state: o.state, area: o.area, host: o.host });
  const gets = items.filter((i) => i.kind === "get");
  const sum = sumSizes(gets.map((i) => i.size));
  const totals = sourceTotals(gets);
  const word = o.view === "eras" ? "Get this era" : "Get sources";
  const flat = `Build makes a flat world, labeled “${FLAT_LABEL}”.`;
  const next = o.host === "picker" ? "Next: Build" : null;
  const base = { items, totals, sum, next };
  if (mode === "cut3") {
    return { ...base, kind: "later", label: word, enabled: false, grayed: true, note: LATER,
      line: `Getting data: Coming soon. ${o.host === "picker" ? flat : "The model keeps what its folder holds."} The rows stay so you can see what will come.` };
  }
  if (mode === "offline") {
    return { ...base, kind: "offline", label: word, enabled: false, grayed: false, note: null,
      line: `${OFFLINE_LINE}${o.host === "picker" ? " You can still build a flat world now and add data later from the Landscape tab." : ""}` };
  }
  if (o.host === "picker") {
    const copies = items.filter((i) => i.kind === "copy");
    if (!gets.length && !copies.length) return { ...base, kind: "nothing-ticked", label: null, enabled: false, grayed: false, note: o.view === "eras" ? "Tick a layer to get it" : "Tick a source to get it", line: `Nothing ticked: ${flat.replace("Build makes", "Build will make")}` };
    const what = gets.map((i) => `${i.what} (${i.title}, ${sizeText(i.size)})`);
    const cp = copies.length ? `copy ${plural(copies.length, "file")} of yours` : "";
    const line = gets.length
      ? `At Build, Logos will get: ${listAnd(what)}${cp ? `, and ${cp}` : ""}. Nothing is downloaded before you press Build in the next step.`
      : `At Build, Logos will ${cp}.`;
    return { ...base, kind: "get", label: null, enabled: false, grayed: false, note: null, line };
  }
  if (gets.length) {
    const label = o.view === "eras" ? `Get this era (${sum.text}: ${gets.map((i) => i.short).join(", ")})` : `Get ${plural(gets.length, "source")}${sum.text ? ` (${sum.text})` : ""}`;
    return { ...base, kind: "get", label, enabled: true, grayed: false, note: null,
      line: `One press is your OK to download from ${listAnd(gets.map((i) => i.title))}. It adds ${plural(gets.length, "layer")} to this model as one change you can undo.` };
  }
  if (o.view === "eras" && nothingCovers(o.offers, o.selection.era, today)) {
    return { ...base, kind: "nothing-covers", label: word, enabled: false, grayed: false, note: NODE_WORDS.pressNone, line: null };
  }
  if (allInFolder(o.offers, o.state)) {
    return { ...base, kind: "in-folder", label: null, enabled: false, grayed: false, note: null, line: o.view === "eras" ? "This era's data are in the folder." : "Nothing new ticked." };
  }
  return { ...base, kind: "nothing-ticked", label: o.view === "eras" ? word : "Get 0 sources", enabled: false, grayed: false, note: o.view === "eras" ? "Tick a layer to get it" : "Tick a source to get it", line: null };
}

// ---- carrying step 3 into Build ---------------------------------------------------------------------------------

export interface BuildRequest {
  era: number;
  /** The sources to fetch at Build, by offer id, with the years for a series. */
  fetch: { id: string; years: EraWindow | null }[];
  rainSource: string | null;
  files: PendingFile[];
  windows: Record<string, EraWindow>;
  always: boolean;
  view: DataView;
  /** Stand-in choices carried to Build; absent when none were made. */
  standIns?: Record<string, string>;
}
export interface BuildPlan {
  items: PressItem[];
  flat: boolean;
  flatLabel: string | null;
  /** The one authorizing press at step 4. */
  button: string;
  line: string;
  /** For the terms sheet. */
  terms: { id: string; title: string; license: string; credit: string; endNote: string | null }[];
  /** Credit lines for ATTRIBUTION.md. */
  attribution: string[];
  request: BuildRequest;
}

/**
 * Step 4's plan from step 3's choices: what Build creates, gets and copies, in words and as the request the host takes.
 * In the picker the model does not exist yet; nothing is written or fetched before this press.
 */
export function buildPlanFor(o: { view: DataView; selection: DataSelection; offers: DataOffer[]; mode?: DownloadMode; area?: Area | null }): BuildPlan {
  const mode = o.mode ?? "live";
  const all = pressItems(o.selection, o.offers, { state: null, area: o.area, host: "picker" });
  const gets = mode === "cut3" || mode === "offline" ? [] : all.filter((i) => i.kind === "get");
  const copies = all.filter((i) => i.kind === "copy");
  const items = [...gets, ...copies];
  const sum = sumSizes(gets.map((i) => i.size));
  const flat = gets.length === 0;
  let button: string, line: string;
  if (gets.length) {
    button = `Build and get ${plural(gets.length, "source")}${sum.text ? ` (${sum.text})` : ""}`;
    line = `Pressing Build is your OK to download these ${gets.length} source${gets.length === 1 ? "" : "s"}. One record per source goes into the model's folder.`;
  } else if (copies.length) {
    button = `Build and add ${plural(copies.length, "file")}`;
    line = `Pressing Build makes the model and copies ${copies.length === 1 ? "your file" : "your files"} into its folder.`;
  } else {
    button = "Build a flat world";
    line = "Pressing Build makes the model now.";
  }
  return {
    items, flat, flatLabel: flat ? FLAT_LABEL : null, button, line,
    terms: items.map((i) => ({ id: i.id, title: i.title, license: i.license, credit: i.credit, endNote: i.endNote })),
    attribution: gets.map((i) => i.credit),
    request: {
      era: o.selection.era, fetch: gets.map((i) => ({ id: i.id, years: i.years })), rainSource: gets.some((i) => i.id === o.selection.rainSource) ? o.selection.rainSource : null,
      files: copies.length ? o.selection.added : [], windows: o.selection.windows, always: o.selection.always, view: o.view,
      ...(o.selection.standIns && Object.keys(o.selection.standIns).length ? { standIns: { ...o.selection.standIns } } : {}),
    },
  };
}

// ---- headline, rows, layer card ------------------------------------------------------------------------------------------

export interface Headline { text: string; detail: string; bar: BarView; lowest: { name: string; value: number } | null; standIns: number; total: number; noScoreUsed: number }

/**
 * The headline: with recorded scores, "1935 · Well supported · limited by wind (0.69) · 0 of 22 layers are stand-ins" (the
 * lowest recorded score of the layers the model uses); on a new place, what the world would hold and "No scores recorded yet".
 */
export function headlineFor(o: { state: WorldInfoWide | null; era: number; offers?: DataOffer[]; selection?: DataSelection | null; today?: number }): Headline {
  const today = o.today ?? thisYear();
  const st = o.state;
  if (hasFolderData(st)) {
    const used = st!.layers.filter((l) => l.usedByModel);
    let lowest: { name: string; value: number } | null = null;
    let noScore = 0;
    for (const l of used) {
      const v = layerAtEra(l, st!.era, st!.era).confidence;
      if (v === null) noScore++;
      else if (!lowest || v < lowest.value) lowest = { name: l.name, value: v };
    }
    const standIns = st!.layers.filter((l) => layerAtEra(l, st!.era, st!.era).basis === "standin").length;
    const total = st!.layers.length;
    if (lowest) {
      const words = bandWords(lowest.value);
      return {
        text: `${formatYear(o.era, today)} · ${words} · limited by ${lowest.name} (${score2(lowest.value)}) · ${standIns} of ${total} layers are stand-ins`,
        detail: `${noScore} used layer${noScore === 1 ? " has" : "s have"} no score recorded. Scores as recorded in logos.toml${st!.era !== null && o.era !== st!.era ? `, for ${formatYear(st!.era, today)}; previewing ${formatYear(o.era, today)}` : ""}.`,
        bar: barFor(lowest.value), lowest, standIns, total, noScoreUsed: noScore,
      };
    }
    return { text: `${formatYear(o.era, today)} · No scores recorded yet`, detail: `${standIns} of ${total} layers are stand-ins.`, bar: barFor(null), lowest: null, standIns, total, noScoreUsed: noScore };
  }
  // A new place: what would be in the world, and no scores.
  const parts: string[] = [];
  for (const of of o.offers ?? []) {
    if (of.status !== "ready") continue;
    const on = !!o.selection?.ticked[of.id] || inFolder(of, st);
    if (!on || of.from === null || of.to === null) continue;
    if (of.shape === "series") { const y = seriesYears(of, o.selection?.years ?? null); if (y) parts.push(`${of.variable ?? of.makes.toLowerCase()} ${yearRange(y.from, y.to)}`); }
    else parts.push(basisAt(of, o.era, today).basis === "observed" ? of.stopLabel ?? `${of.makes.toLowerCase()} ${yearRange(of.from, of.to)}` : `${of.variable ?? of.makes.toLowerCase()} ${nodeYearText(of.from, of.to)} (nearest available)`);
  }
  return {
    text: `${formatYear(o.era, today)}${parts.length ? `: ${parts.join(", ")}` : ": nothing chosen yet"}`,
    detail: "No scores recorded yet. A score comes once the data are in and Logos can work it out later; until then the chips say where each layer comes from.",
    bar: barFor(null, { missing: "catalog" }), lowest: null, standIns: 0, total: 0, noScoreUsed: 0,
  };
}

/** The Source view's "In this model's folder" rows: one per data file, with how many layers it holds. */
export interface FolderFile { file: string; layers: string[]; source: string | null; license: string | null; eras: number[] }
export function folderFiles(state: WorldInfoWide | null): FolderFile[] {
  const m = new Map<string, FolderFile>();
  const put = (file: string | null, layer: LayerInfoWide, era: number | null) => {
    const k = file ?? "(no file)";
    const f = m.get(k) ?? { file: k, layers: [], source: layer.source ?? null, license: layer.license ?? null, eras: [] };
    if (!f.layers.includes(layer.name)) f.layers.push(layer.name);
    if (era !== null && !f.eras.includes(era)) f.eras.push(era);
    f.source = f.source ?? layer.source ?? null; f.license = f.license ?? layer.license ?? null;
    m.set(k, f);
  };
  for (const l of state?.layers ?? []) {
    put(l.file, l, l.era ?? state?.era ?? null);
    for (const v of l.variants) if (v.present) put(v.file, l, v.era);
  }
  return [...m.values()].map((f) => ({ ...f, eras: f.eras.sort((a, b) => a - b) }));
}

/** The Source view's groups, in order: available, not yet checked, coming later, not available here; excluded are in the catalog. */
export interface SourceSections { available: DataOffer[]; unchecked: DataOffer[]; later: DataOffer[]; unavailable: DataOffer[] }
export function sourceSections(offers: DataOffer[]): SourceSections {
  return {
    available: offers.filter((o) => o.status === "ready" || o.status === "in-folder"),
    unchecked: offers.filter((o) => o.status === "not-checked"),
    later: offers.filter((o) => o.status === "later"),
    unavailable: offers.filter((o) => o.status === "unavailable"),
  };
}

/** The layer card's content for a folder layer, from what is recorded. */
export function layerCardForLayer(layer: LayerInfoWide, state: WorldInfoWide, era: number | null, today = thisYear()): LayerCardData {
  const at = layerAtEra(layer, era ?? state.era, state.era);
  const set = state.eraSet ? state.eraSets[state.eraSet] ?? {} : {};
  const ge = layer.group ? set[layer.group] ?? null : null;
  return {
    title: layer.name, basis: at.basis, basisExtra: at.era !== null && at.era !== state.era ? `as recorded for ${formatYear(at.era, today)}` : "as recorded",
    tags: [layer.group ? `group: ${layer.group}` : "", layer.usedByModel ? "" : "not used by this model"].filter(Boolean),
    bar: at.confidence === null ? barFor(null, { missing: "folder" }) : barFor(at.confidence, { recordedFor: at.era, today }),
    source: layer.source ?? null, license: layer.license ?? null, credit: null, endNote: null, file: at.file ?? layer.file,
    inModel: null,
    variants: [{ era: formatYear(layer.era ?? state.era ?? today, today), basis: normalizeBasis(layer.basis), score: score2(recordedScore(layer.confidence)), present: true },
      ...layer.variants.map((v) => ({ era: v.era !== null ? formatYear(v.era, today) : v.eraTag, basis: normalizeBasis(v.basis), score: score2(recordedScore(v.confidence)), present: v.present }))],
    eraLine: ge !== null ? `Its group (${layer.group}) runs ${formatYear(ge, today)} in the era set ${state.eraSet}.` : state.era !== null ? `Same as the world: ${formatYear(state.era, today)}.` : null,
    usedByModel: layer.usedByModel,
  };
}

/** The layer card's content for a catalog source. No score, and it says so. */
export function layerCardForOffer(o: DataOffer, ctx: { era: number; held: boolean; years?: EraWindow | null; today?: number }): LayerCardData {
  const today = ctx.today ?? thisYear();
  const series = o.shape === "series";
  const b = series ? seriesBasis(seriesYears(o, ctx.years ?? null) ?? { from: o.from ?? 0, to: o.to ?? 0 }) : basisAt(o, ctx.era, today);
  return {
    title: o.makes, basis: b.basis, basisExtra: b.words,
    tags: [ctx.held ? "in the folder" : "from the catalog"],
    bar: barFor(null, { missing: ctx.held ? "fetched" : "catalog" }),
    source: `${o.title}, ${o.by} · ${o.resolution}${o.from !== null && o.to !== null ? ` · ${yearRange(o.from, o.to)}` : ""}${series ? ` · ${o.cadence ?? ""}` : ""}`.replace(/ · $/, ""),
    license: o.licenseFull, credit: o.credit, endNote: o.endNote ?? null, file: null,
    inModel: o.variable ? `Patch variable ${o.variable}${o.variableProposed ? " (name proposed)" : ""}.` : null,
    variants: [], eraLine: null, usedByModel: null,
  };
}

// ---- nodes and the nearest-node rule ------------------------------------------------------------
//
// The places where data can be had are NODES on the era axis: one per era, edition or variant that is already in the
// folder or that Logos can get in this build. A layer read at an era with no node uses the NEAREST node, and says so
// ("Using the data for 1935 (nearest available)"); the user may pick any other node of that layer instead (a stand-in
// choice, stored in `selection.standIns`). Nothing to get means no node at all. Words: NODE_WORDS below, the only copy.
// Per layer (the Era view's rows): `nodesForLayer`. Per source (the Source view's rows): `sourceNodes`.

/** in the folder (a layer's own era) · a variant in the folder · a catalog edition or series Logos can get · a file of yours. */
export type NodeKind = "folder" | "variant" | "catalog" | "user";

export interface DataNode {
  /** Unique within its layer or source: "layer:wind@2017", "offer:glo30", "file:canals.asc". */
  id: string;
  /** The layer (Era view: a layer or patch variable name) or the source (Source view: an offer id) it belongs to. */
  key: string;
  kind: NodeKind;
  /** The years its data are for: a point (from = to), an edition's acquisition years, or a series' years. */
  from: number;
  to: number;
  /** Where it is drawn on the slider (an edition's midpoint stop; a point's year). */
  year: number;
  /** "2017", "2011–15", "1981–2025". */
  yearText: string;
  /** "wind, variant 2017", "Copernicus DEM GLO-30", "canals.asc (yours)". */
  label: string;
  /** Already in the model's folder (or a file of yours); false: it would be fetched. */
  held: boolean;
  /** The offer it would be fetched from (catalog and fetched nodes). */
  offerId: string | null;
}

export const NODE_WORDS = {
  nearest: (yearText: string) => `Using the data for ${yearText} (nearest available)`,
  picked: (yearText: string) => `Using the data for ${yearText} (your choice)`,
  /** "3 years from 1935", "1 year from 1935". */
  distance: (years: number, era: string) => `${years} year${years === 1 ? "" : "s"} ${era === "Today" ? "before today" : `from ${era}`}`,
  /** The stand-in chooser: its button, its menu's title, and the item that goes back to the rule. */
  chooser: "Use other data…",
  chooserTitle: "Use the data for",
  automatic: "The nearest (chosen for you)",
  /** Beside a node in the chooser, and in the slider's key. */
  canGet: "Logos can get it",
  inFolder: "in the folder",
  yours: "your file",
  /** A layer or source with no node at all. */
  none: "Nothing in the folder and nothing Logos can get for this.",
  /** The Era view's press when no ready source has any node. */
  pressNone: "Nothing Logos can get covers this area.",
  /** Toast after a stand-in choice (with Undo). */
  chose: (label: string, yearText: string) => `${label}: now using the data for ${yearText}.`,
  cleared: (label: string) => `${label}: back to the nearest data.`,
} as const;

/** "2017", "2011–15" (same century: the last two digits), "1981–2025". */
export function nodeYearText(from: number, to: number): string {
  if (from === to) return String(from);
  if (from >= 1000 && Math.floor(from / 100) === Math.floor(to / 100)) return `${from}–${String(to).slice(-2)}`;
  return `${from}–${to}`;
}

const mkNode = (n: Omit<DataNode, "yearText">): DataNode => ({ ...n, yearText: nodeYearText(n.from, n.to) });

/** A folder layer's nodes: its own era (or the world's; a series' span) and each present variant. */
export function layerNodes(layer: LayerInfoWide, state: WorldInfoWide | null): DataNode[] {
  const out: DataNode[] = [];
  const own = layer.era ?? state?.era ?? null;
  if (layer.span) out.push(mkNode({ id: `layer:${layer.name}`, key: layer.name, kind: "folder", from: layer.span[0], to: layer.span[1], year: layer.span[0], label: layer.name, held: true, offerId: null }));
  else if (own !== null) out.push(mkNode({ id: `layer:${layer.name}@${own}`, key: layer.name, kind: "folder", from: own, to: own, year: own, label: layer.name, held: true, offerId: null }));
  for (const v of layer.variants) {
    if (!v.present || v.era === null) continue;
    out.push(mkNode({ id: `layer:${layer.name}@${v.eraTag || v.era}`, key: layer.name, kind: "variant", from: v.era, to: v.era, year: v.era, label: `${layer.name}, variant ${v.eraTag || v.era}`, held: true, offerId: null }));
  }
  return sortNodes(out);
}

/**
 * A source's nodes (per source): one for an edition (its acquisition years, drawn at its stop) or a series (its years).
 * Held when the folder has it. A source this build cannot get, and the folder lacks, has none. No years (static): today.
 */
export function sourceNodes(offer: DataOffer, state: WorldInfoWide | null, today = thisYear()): DataNode[] {
  const held = inFolder(offer, state);
  if (!held && offer.status !== "ready") return [];
  const from = offer.from ?? today, to = offer.to ?? today;
  const year = offer.shape === "edition" && offer.stopYear != null ? offer.stopYear : from;
  return [mkNode({ id: `offer:${offer.id}`, key: offer.id, kind: held ? "folder" : "catalog", from, to, year, label: offer.title, held, offerId: offer.id })];
}

/**
 * Every node of one layer of the Era view (per layer): the folder layer of that name with its variants, each non-series
 * source that would fill that patch variable (not counted twice when it is the folder layer), and the user's files for it.
 */
export function nodesForLayer(name: string, ctx: { state: WorldInfoWide | null; offers: DataOffer[]; added?: PendingFile[]; today?: number }): DataNode[] {
  const today = ctx.today ?? thisYear();
  const out: DataNode[] = [];
  const layer = ctx.state?.layers.find((l) => l.name === name);
  if (layer) out.push(...layerNodes(layer, ctx.state).map((n) => {
    const src = ctx.offers.find((o) => o.variable === name && inFolder(o, ctx.state));
    return src ? { ...n, label: src.title, offerId: src.id } : n;
  }));
  for (const o of ctx.offers) {
    if (o.variable !== name || o.shape === "series") continue;
    if (layer && inFolder(o, ctx.state)) continue;
    out.push(...sourceNodes(o, ctx.state, today).map((n) => ({ ...n, key: name })));
  }
  for (const f of ctx.added ?? []) {
    if (f.variable !== name) continue;
    out.push(mkNode({ id: `file:${f.name}`, key: name, kind: "user", from: f.era, to: f.era, year: f.era, label: `${f.name} (yours)`, held: true, offerId: null }));
  }
  return sortNodes(out);
}

/** Nodes for either view: a folder layer (per layer, with the catalog sources for it) or a catalog source (per source). */
export function nodesFor(x: LayerInfoWide | DataOffer, state: WorldInfoWide | null, offers: DataOffer[] = [], today = thisYear()): DataNode[] {
  return "makes" in x ? sourceNodes(x, state, today) : nodesForLayer(x.name, { state, offers, today });
}

function sortNodes(ns: DataNode[]): DataNode[] {
  return ns.sort((a, b) => a.from - b.from || a.to - b.to || Number(b.held) - Number(a.held));
}

/** Years between an era and a node: 0 inside its years. */
export function nodeDistance(year: number, n: Pick<DataNode, "from" | "to">): number {
  return year < n.from ? n.from - year : year > n.to ? year - n.to : 0;
}

export interface NodeUse {
  node: DataNode;
  /** Years from the era; 0 when the era is inside the node's years. */
  distance: number;
  exact: boolean;
  /** The user chose it (a stand-in choice), not the nearest rule. */
  picked: boolean;
}

/**
 * The nearest node to a year. Ties are broken here: at equal distance the node at or before the year wins (a
 * record of what was already there), which is also the earlier one; nodes for the same years: the one in the folder before
 * one to fetch. Before the first node the first is nearest; after the last, the last. Null when there are no nodes.
 */
export function nearestNode(year: number, nodes: DataNode[]): NodeUse | null {
  let best: DataNode | null = null, bd = Infinity;
  for (const n of nodes) {
    const d = nodeDistance(year, n);
    if (best === null || d < bd || (d === bd && betterTie(n, best, year))) { best = n; bd = d; }
  }
  return best ? { node: best, distance: bd, exact: bd === 0, picked: false } : null;
}

function betterTie(n: DataNode, cur: DataNode, year: number): boolean {
  const before = (x: DataNode) => x.from <= year;
  if (before(n) !== before(cur)) return before(n);
  if (n.from !== cur.from) return n.from < cur.from;
  return n.held && !cur.held;
}

/** The node a layer (or source) uses at a year: the user's stand-in choice while it is still one of its nodes, else the nearest. */
export function nodeInUse(key: string, year: number, nodes: DataNode[], sel: Pick<DataSelection, "standIns"> | null): NodeUse | null {
  const id = sel?.standIns?.[key];
  const pick = id ? nodes.find((n) => n.id === id) : undefined;
  if (pick) { const d = nodeDistance(year, pick); return { node: pick, distance: d, exact: d === 0, picked: true }; }
  return nearestNode(year, nodes);
}

/** Chooses a node as the stand-in for a layer or source; null clears it (back to the nearest). Only `standIns` changes. */
export function setStandIn(sel: DataSelection, key: string, nodeId: string | null): DataSelection {
  const standIns = { ...(sel.standIns ?? {}) };
  if (nodeId === null) delete standIns[key]; else standIns[key] = nodeId;
  return { ...sel, standIns };
}

/** The words for a node in use at an era: null when the era is inside it and nobody picked it; NODE_WORDS.none with no node. */
export function nodeUseWords(use: NodeUse | null, era: number, today = thisYear()): { line: string; distance: string | null } | null {
  if (!use) return { line: NODE_WORDS.none, distance: null };
  if (use.exact && !use.picked) return null;
  return {
    line: use.picked ? NODE_WORDS.picked(use.node.yearText) : NODE_WORDS.nearest(use.node.yearText),
    distance: use.distance ? NODE_WORDS.distance(use.distance, formatYear(era, today)) : null,
  };
}
