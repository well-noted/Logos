// The Source view's arithmetic ("By source"): rows with their spans on one shared axis, the folder's files, the groups, the
// window of years, the terms, and what the press says in each state. Pure: no DOM, no host calls, so it is tested
// (tests/sourceview.test.ts). It builds only on logic.ts (the shared model) and adds nothing to it.

import {
  CATALOG, GRAYED, LATER, NODE_WORDS, nodeInUse, nodeUseWords, sourceNodes, NOT_CHECKED, axisFor, bandsFor, buildPlanFor, coverageOf, formatYear, folderFiles, grayedWords, hasFolderData, inFolder,
  pressFor, rainChoices, seriesYears, sizeOf, sizeText, sourceSections, stopsFor, thisYear, yearRange,
} from "./logic";
import type { Area, BuildPlan, BuildRequest, DataNode, NodeKind, PressItem, PressView } from "./logic";
import type { Axis, CatalogSnapshot, DataHost, DataOffer, DataSelection, DownloadMode, EraWindow, WorldInfoWide } from "./types";

export const NO_CITATION = "No citation recorded";
export const NO_LICENSE = "License not recorded";
export const ADDED_BY_YOU = "Added by you";
/** The offline banner at the Data panel (both views, both hosts). */
export const OFFLINE_TITLE = "You're offline.";
export function offlineBanner(asOf: string): string {
  return `The list below is from the catalog as of ${asOf}, not checked live. Get is off until you're back online. Layers already in your model's folder are still available.`;
}
export const NEEDS_INTERNET = "Needs the internet";
/** The grayed line under the window when the cut line drops it. */
export const WINDOW_LATER_WHAT = "Choose the years to run through, for rain and other series.";
export const TERMS_LATER_WHAT = "Read each source's terms in one place before you get it.";

// ---- spans on the shared axis ---------------------------------------------------------------------------------------------

/** What one row draws on the axis: a filled stretch (a series), ticks (editions, held eras), and the words that say the same. */
export interface SpanSpec {
  fill: [number, number] | null;
  ticks: number[];
  words: string;
  /** Where data can be had: a filled dot in the folder, a ring Logos can get, orange your file. */
  nodes?: SpanNode[];
  /** A series' stretch is solid when it is in the folder, outlined when Logos can get it. Default true. */
  fillHeld?: boolean;
}
export interface SpanNode { year: number; from: number; to: number; kind: NodeKind; held: boolean; label: string }
export const spanNodeOf = (n: DataNode): SpanNode => ({ year: n.year, from: n.from, to: n.to, kind: n.kind, held: n.held, label: `${n.yearText} · ${n.label}` });
const lowerFirst = (t: string) => t.charAt(0).toLowerCase() + t.slice(1);

/** An offer's span: a series fills its years; an edition ticks its first and last year. */
export function offerSpan(o: Pick<DataOffer, "shape" | "from" | "to" | "cadence">, today = thisYear()): SpanSpec {
  const { from, to } = o;
  if (from === null || to === null) return { fill: null, ticks: [], words: o.shape === "static" ? "shown as it is, with no year" : "no years recorded" };
  if (o.shape === "series") return { fill: [from, to], ticks: [], words: `${o.cadence ?? "yearly"}, ${formatYear(from, today)} to ${formatYear(to, today)}` };
  return { fill: null, ticks: from === to ? [from] : [from, to], words: from === to ? `edition ${formatYear(from, today)}` : `acquired ${formatYear(from, today)} to ${formatYear(to, today)}` };
}

/** True when the span starts at or after the axis start, so the shared axis can draw it. */
export function spanFits(s: SpanSpec, axis: Axis): boolean {
  const first = s.fill ? s.fill[0] : s.ticks.length ? Math.min(...s.ticks) : null;
  return first !== null && first >= axis.start;
}

export interface AxisLabel { year: number; text: string; fraction: number }
/** The few years written along the top of the axis: its start, round years, Today. Never closer than `gap` of its width. */
export function axisLabels(axis: Axis, today = thisYear(), gap = 0.085): AxisLabel[] {
  const cands = new Set<number>([axis.start, 1000, 1500, 1900, 1950, 2000].filter((y) => y >= axis.start && y < today));
  const list = [...cands].sort((a, b) => a - b).map((year) => ({ year, text: formatYear(year, today), fraction: axis.toF(year) }));
  const out: AxisLabel[] = [];
  for (const l of list) if (!out.length || l.fraction - out[out.length - 1].fraction >= gap) out.push(l);
  while (out.length && 1 - out[out.length - 1].fraction < gap) out.pop();
  out.push({ year: today, text: "Today", fraction: 1 });
  return out;
}

// ---- the folder's files ---------------------------------------------------------------------------------------------------

export interface FolderRow {
  key: string;
  /** The path under the model's folder, without the leading data/. */
  file: string;
  layersText: string;
  /** The source line from the file's dictionary, or "No citation recorded". Never invented. */
  source: string;
  hasSource: boolean;
  license: string;
  hasLicense: boolean;
  span: SpanSpec;
}

/** "1 layer: wind", "3 layers: a, b and c", "19 layers: a, b, c and 16 more". */
export function layersPhrase(names: string[]): string {
  const n = names.length;
  const head = `${n} layer${n === 1 ? "" : "s"}`;
  if (n === 0) return head;
  if (n === 1) return `${head}: ${names[0]}`;
  if (n <= 3) return `${head}: ${names.slice(0, -1).join(", ")} and ${names[n - 1]}`;
  return `${head}: ${names.slice(0, 3).join(", ")} and ${n - 3} more`;
}

/** One row per data file in the folder, from what the world info and the files' dictionaries record; a missing source says so. */
export function folderRows(state: WorldInfoWide | null, today = thisYear()): FolderRow[] {
  return folderFiles(state).map((f) => {
    const layers = (state?.layers ?? []).filter((l) => f.layers.includes(l.name));
    const spans = layers.map((l) => l.span).filter((s): s is [number, number] => !!s);
    const fill: [number, number] | null = spans.length ? [Math.min(...spans.map((s) => s[0])), Math.max(...spans.map((s) => s[1]))] : null;
    const held = f.eras.map((y) => formatYear(y, today));
    const words = fill ? `${yearRange(fill[0], fill[1])}` : held.length ? `held for ${held.join(", ")}` : "years not recorded";
    return {
      key: f.file, file: f.file.replace(/^data\//, ""), layersText: layersPhrase(f.layers),
      source: f.source ?? NO_CITATION, hasSource: !!f.source, license: f.license ?? NO_LICENSE, hasLicense: !!f.license,
      span: { fill, ticks: [], words, nodes: fill ? [] : f.eras.map((y) => ({ year: y, from: y, to: y, kind: "folder" as NodeKind, held: true, label: `${formatYear(y, today)} · ${f.file.replace(/^data\//, "")}` })) },
    };
  });
}

// ---- rows for the catalog ---------------------------------------------------------------------------------------------------

export interface SizeView { text: string; note: string | null }
export function sizeView(o: DataOffer, ctx: { area?: Area | null; years?: EraWindow | null }): SizeView {
  const s = sizeOf(o, ctx);
  if (!s.known) return { text: "size unknown", note: "until the server answers" };
  return { text: sizeText(s), note: s.note ?? (s.estimate ? "estimate" : null) };
}

export interface AvailableRow {
  id: string;
  /** What it makes: "Height of the land", "Rain, year by year". */
  makes: string;
  variable: string | null;
  product: string;
  resolution: string;
  shape: DataOffer["shape"];
  span: SpanSpec;
  license: string;
  credit: string;
  endNote: string | null;
  ticked: boolean;
  /** A rain source: the two choices tick like radio buttons. */
  radio: boolean;
  size: SizeView;
  /** Built, but this build cannot get it (rain in the "cut2" mode, everything in "cut3"): shown grayed in its place. */
  grayedWords: string | null;
  what: string | null;
  /** What the model gets, for rain. */
  gets: string | null;
  note: string | null;
  /** "Using the data for 2011–15 (nearest available)" and "61 years from 1950", when the carried era is outside the node. */
  nodeLine: { line: string; distance: string | null; picked: boolean } | null;
}

/** True when the catalog has it ready and only this build's mode grayed it ("cut2" and "cut3"): it keeps its place in Available. */
export function downgraded(o: DataOffer, catalog: CatalogSnapshot = CATALOG): boolean {
  return o.status === "later" && catalog.sources.find((s) => s.id === o.id)?.status === "ready";
}

export interface AvailableBlock { kind: "single" | "rain"; rows: AvailableRow[] }

function availableRow(o: DataOffer, ctx: { sel: DataSelection; area: Area | null; state: WorldInfoWide | null; today: number; mode: DownloadMode }): AvailableRow {
  const nodes = sourceNodes(o, ctx.state, ctx.today);
  const use = nodeInUse(o.id, ctx.sel.era, nodes, ctx.sel);
  const words = o.status === "ready" ? nodeUseWords(use, ctx.sel.era, ctx.today) : null;
  const base = offerSpan(o, ctx.today);
  const rain = o.exclusiveGroup === "rain";
  const held = hasFolderData(ctx.state) && ctx.state!.layers.some((l) => l.name === o.variable);
  const grayed = o.status === "later" ? LATER : null;
  return {
    id: o.id, makes: o.makes, variable: o.variable, product: o.title, resolution: o.resolution, shape: o.shape,
    span: { ...base, ticks: [], nodes: nodes.map(spanNodeOf), fillHeld: nodes.length ? nodes[0].held : true },
    nodeLine: words ? { line: words.line, distance: words.distance, picked: !!use?.picked } : null,
    license: o.license, credit: o.credit, endNote: o.endNote ?? null, ticked: !!ctx.sel.ticked[o.id], radio: rain,
    size: sizeView(o, { area: ctx.area, years: ctx.sel.years }), grayedWords: grayed, what: o.what ?? null,
    gets: rain ? "Each year of the run, every patch's rain total for that year." : null,
    // What a tick does to a folder that already holds this kind of layer (no claim about what happens to the held one).
    note: held ? "Added as a layer in this model's folder." : null,
  };
}

/** The Available group: ready sources (and ones this build grays in place), the two rain choices together as one radio group. */
export function availableBlocks(offers: DataOffer[], ctx: { sel: DataSelection; area: Area | null; state: WorldInfoWide | null; today: number; mode: DownloadMode; catalog?: CatalogSnapshot }): AvailableBlock[] {
  const sec = sourceSections(offers);
  const list = [...sec.available, ...sec.later.filter((o) => downgraded(o, ctx.catalog))].filter((o) => !inFolder(o, ctx.state));
  const blocks: AvailableBlock[] = [];
  for (const o of list) {
    const row = availableRow(o, ctx);
    if (row.radio) {
      const last = blocks.find((b) => b.kind === "rain");
      if (last) last.rows.push(row); else blocks.push({ kind: "rain", rows: [row] });
    } else blocks.push({ kind: "single", rows: [row] });
  }
  return blocks;
}

export interface QuietRow { id: string; title: string; makes: string; what: string | null; license: string; words: string; span: SpanSpec | null }

/** The "Not yet checked", "Coming soon" and "Not available here" rows. */
export function quietRows(offers: DataOffer[], axis: Axis, ctx: { today: number; catalog?: CatalogSnapshot }) {
  const sec = sourceSections(offers);
  const row = (o: DataOffer, words: string): QuietRow => {
    const sp = offerSpan(o, ctx.today);
    return { id: o.id, title: o.title, makes: o.makes, what: o.what ?? null, license: o.license, words, span: o.from !== null && spanFits(sp, axis) ? sp : null };
  };
  return {
    unchecked: sec.unchecked.map((o) => row(o, grayedWords(o) ?? NOT_CHECKED)),
    later: sec.later.filter((o) => !downgraded(o, ctx.catalog)).map((o) => row(o, grayedWords(o) ?? LATER)),
    unavailable: sec.unavailable.map((o) => ({ ...row(o, o.reason ?? o.coverageNote ?? "Not available for this area"), span: null })),
  };
}

// ---- rain outside a version's coverage ------------------------------------------------------------------------------

export interface RainCoverage { text: string; /** The rain source that does cover the area, when there is one ("Use v3"). */ useId: string | null; useLabel: string | null }
const deg = (lat: number) => `${Math.abs(lat)}° ${lat >= 0 ? "N" : "S"}`;
const rainName = (o: DataOffer) => (o.id.startsWith("chirps") ? `CHIRPS ${o.shortTitle ?? o.title}` : (o.shortTitle ?? o.title));

/**
 * The words for a rain version that has no rain here, worked out from the box alone (no network): the area's latitude,
 * what each version covers, and which one to use. Null when every rain version covers the area, or no area is known.
 */
export function rainCoverage(area: Area | null, offers: DataOffer[]): RainCoverage | null {
  if (!area) return null;
  const all = rainChoices(offers);
  // CHIRPS's versions are the ones with latitude limits; another built source (GPCC, worldwide) may cover what they do not.
  const choices = all.filter((o) => o.id.startsWith("chirps"));
  const cut = choices.filter((o) => o.status === "unavailable" && o.coverage.kind === "lat");
  if (!cut.length) return null;
  const ready = choices.find((o) => o.status === "ready");
  const lat = Math.round(((area.north + area.south) / 2) * 10) / 10;
  if (!ready) {
    const widest = Math.max(...choices.filter((o) => o.coverage.kind === "lat").map((o) => (o.coverage as { north: number }).north));
    const other = all.find((o) => !o.id.startsWith("chirps") && o.status === "ready");
    if (other) return { text: `Neither version of CHIRPS covers this area (it stops at ${widest}°). ${other.shortTitle ?? other.title} does, at ${other.resolution}; or you can add your own rain file.`, useId: other.id, useLabel: `Use ${other.shortTitle ?? other.title}` };
    return { text: `Neither version of CHIRPS covers this area (it stops at ${widest}°). You can add your own rain file.`, useId: null, useLabel: null };
  }
  const o = cut[0];
  const c = o.coverage as { kind: "lat"; north: number; south: number };
  const cov = coverageOf(o, area);
  const rc = ready.coverage as { kind: "lat"; north: number; south: number };
  const short = o.shortTitle ?? o.title;
  if (cov === "partial") {
    const side = area.north > c.north ? `north of ${deg(c.north)}` : `south of ${deg(c.south)}`;
    return { text: `Part of this area (${side}) has no ${short} rain. Use ${ready.shortTitle ?? ready.title}, or choose a smaller area.`, useId: ready.id, useLabel: `Use ${ready.shortTitle ?? ready.title}` };
  }
  return {
    text: `${rainName(o)} has no rain here. ${rainName(o)} covers ${c.north}° north to ${Math.abs(c.south)}° south. This area is at ${deg(lat)}. ${rainName(ready)} covers ${rc.north}° north to ${Math.abs(rc.south)}° south.`,
    useId: ready.id, useLabel: `Use ${ready.shortTitle ?? ready.title}`,
  };
}

// ---- the window of years ("Run the model through…") ---------------------------------------------------------------------------

export interface WindowModel {
  /** Live once a series is ticked or held; otherwise disabled with words. */
  enabled: boolean;
  from: number;
  to: number;
  /** The series that set it: "CHIRPS v3 covers 1981–2025". */
  coverage: string | null;
  /** "Rain covers 1981–2025" when the window and the series overlap. */
  overlap: string | null;
  disabledWords: string | null;
  helper: string;
  min: number;
  max: number;
}

/** The series offers that give the window something to run through: ticked (not in the folder yet) or already held. */
export function seriesInPlay(offers: DataOffer[], sel: DataSelection, state: WorldInfoWide | null): DataOffer[] {
  return offers.filter((o) => o.status === "ready" && o.shape === "series" && o.from !== null && o.to !== null && (sel.ticked[o.id] || inFolder(o, state)));
}

export function windowFor(o: { offers: DataOffer[]; selection: DataSelection; state: WorldInfoWide | null; today?: number }): WindowModel {
  const today = o.today ?? thisYear();
  const series = seriesInPlay(o.offers, o.selection, o.state);
  const all = o.offers.filter((x) => x.status === "ready" && x.shape === "series" && x.from !== null && x.to !== null);
  const min = all.length ? Math.min(...all.map((s) => s.from as number)) : 1900;
  const max = all.length ? Math.max(...all.map((s) => s.to as number)) : today;
  const w = o.selection.years ?? { from: min, to: max };
  if (!series.length) {
    return {
      enabled: false, from: w.from, to: w.to, coverage: null, overlap: null, min, max,
      disabledWords: "Tick a series to set its years",
      helper: hasFolderData(o.state) ? "The folder's own series run as the model's code says. Only a series you get here has years to run through." : "Only series (rain) have years to run through.",
    };
  }
  const first = series[0];
  const y = seriesYears(first, w);
  const name = first.makes.split(",")[0].replace(/ year by year$/i, "").trim() || "The series";
  return {
    enabled: true, from: w.from, to: w.to, min, max, disabledWords: null,
    coverage: `${first.title} covers ${yearRange(first.from as number, first.to as number)}`,
    overlap: y ? `${name} covers ${yearRange(y.from, y.to)}.` : `${first.title} has no years inside ${yearRange(w.from, w.to)}.`,
    helper: "Thumbs snap to whole years; Tab moves between them.",
  };
}

/** A year typed or dragged in the window, kept whole, in order, and inside the axis. */
export function windowYear(raw: number, axis: Axis): number { return Math.max(axis.start, Math.min(axis.end, Math.round(raw))); }

/** One key on a thumb of the window: arrows move a year, Shift ten, Home and End go to the window's ends. Null for any other key. */
export function windowAfterKey(year: number, k: { key: string; shift?: boolean }, bounds: { min: number; max: number }): number | null {
  const step = k.shift ? 10 : 1;
  if (k.key === "ArrowRight" || k.key === "ArrowUp") return Math.min(bounds.max, year + step);
  if (k.key === "ArrowLeft" || k.key === "ArrowDown") return Math.max(bounds.min, year - step);
  if (k.key === "Home") return bounds.min;
  if (k.key === "End") return bounds.max;
  return null;
}

// ---- terms -------------------------------------------------------------------------------------------------------------------

export interface TermsEntry { id: string; title: string; license: string; licenseFull: string; credit: string; endNote: string | null; added: boolean }
export interface TermsModel { heading: string; intro: string; entries: TermsEntry[]; none: boolean; outro: string }

/**
 * What the terms sheet lists. With a source named, just that one; otherwise what is ticked (and the files to be added);
 * with nothing ticked, every source Logos can get here, so the terms can be read before choosing.
 */
export function termsFor(o: { offers: DataOffer[]; selection: DataSelection; state: WorldInfoWide | null; host: DataHost; only?: string | null }): TermsModel {
  const toEntry = (x: DataOffer): TermsEntry => ({ id: x.id, title: x.title, license: x.license, licenseFull: x.licenseFull, credit: x.credit, endNote: x.endNote ?? null, added: false });
  const outro = "These credit lines go into ATTRIBUTION.md and each file's dictionary.toml, and travel with the model. Logos itself uploads nothing.";
  if (o.only) {
    const one = o.offers.find((x) => x.id === o.only);
    return { heading: one ? `Terms: ${one.title}` : "Terms", intro: "", entries: one ? [toEntry(one)] : [], none: false, outro };
  }
  const ticked = o.offers.filter((x) => x.status === "ready" && o.selection.ticked[x.id] && !inFolder(x, o.state)).map(toEntry);
  const files: TermsEntry[] = o.host === "picker" ? o.selection.added.map((f) => ({ id: `file:${f.name}`, title: f.name, license: f.license || NO_LICENSE, licenseFull: f.license || NO_LICENSE, credit: f.source || NO_CITATION, endNote: null, added: true })) : [];
  if (ticked.length || files.length) {
    return { heading: "The terms of what you ticked", intro: "One press is your OK to download from these sources. One record per source goes into the model's folder.", entries: [...ticked, ...files], none: false, outro };
  }
  return { heading: "The terms of every source you can get here", intro: "Nothing is ticked yet. These are the terms of the sources you can get here, so you can read them first.", entries: o.offers.filter((x) => x.status === "ready").map(toEntry), none: true, outro };
}

// ---- the press, as the view draws it ---------------------------------------------------------------------------------------

export interface PressUi {
  /** The Get button on the Landscape tab. Null: none (nothing to get, or the picker). */
  get: { label: string; enabled: boolean; grayed: boolean; tooltip: string | null } | null;
  /** The picker's "Next: Build": always there, nothing is fetched before Build. */
  next: { label: string } | null;
  /** The line over it. */
  line: string | null;
  /** Short words beside it: "Tick a source to get it". */
  note: string | null;
  offline: boolean;
}

const PICKER_OFFLINE_HINT = "You can still build a flat world now and add data later from the Landscape tab.";

/** pressFor's wordings mapped onto the two hosts' controls. The wording stays in logic.ts; the offline banner is drawn apart. */
export function pressUi(press: PressView, host: DataHost): PressUi {
  const offline = press.kind === "offline";
  if (host === "picker") {
    return {
      get: null, next: { label: press.next ?? "Next: Build" }, offline,
      line: offline ? PICKER_OFFLINE_HINT : press.line,
      note: press.kind === "nothing-ticked" ? press.note : null,
    };
  }
  const label = press.label;
  if (press.kind === "get") return { get: { label: label!, enabled: true, grayed: false, tooltip: null }, next: null, line: press.line, note: null, offline };
  if (press.kind === "in-folder") return { get: null, next: null, line: press.line, note: null, offline };
  if (press.kind === "later") return { get: { label: label!, enabled: false, grayed: true, tooltip: LATER }, next: null, line: press.line, note: press.note, offline };
  if (offline) return { get: { label: label!, enabled: false, grayed: false, tooltip: NEEDS_INTERNET }, next: null, line: null, note: null, offline };
  return { get: { label: label!, enabled: false, grayed: false, tooltip: null }, next: null, line: press.line, note: press.note, offline };
}

export interface Authorization { id: string; title: string; license: string; credit: string; years: EraWindow | null }

/** One authorization record per source the press gets: the press itself is the user's OK. */
export function authorizationsFor(press: PressView): Authorization[] {
  return press.items.filter((i) => i.kind === "get").map((i: PressItem) => ({ id: i.id, title: i.title, license: i.license, credit: i.credit, years: i.years }));
}

/** Takes a file back out of the pending list (the picker only: on the Landscape tab an added file is already in the folder). */
export function removeAdded(sel: DataSelection, name: string): DataSelection {
  return { ...sel, added: sel.added.filter((f) => f.name !== name) };
}

/** The words of the "Always get eras I pick" box and its tooltip: it is only remembered. */
export const ALWAYS_LABEL = "Always get eras I pick";
export const ALWAYS_TIP = "Only remembers your choice. Nothing downloads until you press Get. After you have pressed Get once, later areas start with those sources already ticked.";

/** Flips the box. Only the selection changes: no press, no request, nothing fetched. */
export function setAlways(sel: DataSelection, on: boolean): DataSelection { return { ...sel, always: on }; }

/**
 * What "Always get eras I pick" does for a later area: it only pre-ticks the sources the user has already pressed Get for
 * (`pressedIds`), never anything new, and only when the box is on. The press is still the authorization.
 */
export function preTickFor(sel: DataSelection, offers: DataOffer[], pressedIds: string[], state: WorldInfoWide | null): DataSelection {
  if (!sel.always || !pressedIds.length) return sel;
  const ticked = { ...sel.ticked };
  for (const o of offers) if (o.status === "ready" && pressedIds.includes(o.id) && !inFolder(o, state)) {
    if (o.exclusiveGroup) for (const x of offers) if (x.exclusiveGroup === o.exclusiveGroup) ticked[x.id] = false;
    ticked[o.id] = true;
  }
  return { ...sel, ticked };
}

/** What the host takes when the Landscape tab's press is used: the same shape as the picker's Build request. */
export function requestFromPress(press: PressView, selection: DataSelection): BuildRequest {
  const gets = press.items.filter((i) => i.kind === "get");
  return {
    era: selection.era, fetch: gets.map((i) => ({ id: i.id, years: i.years })),
    rainSource: gets.some((i) => i.id === selection.rainSource) ? selection.rainSource : null,
    files: [], windows: selection.windows, always: selection.always, view: "sources",
  };
}

export interface SourcePress {
  /** get: the Landscape tab's press (one authorization per source, then one undoable model edit). next: the picker's move on to Build. */
  kind: "get" | "next";
  view: "sources";
  host: DataHost;
  press: PressView;
  request: BuildRequest;
  authorizations: Authorization[];
  /** The picker's Build plan (what the Build step will list and the one authorizing press); null on the Landscape tab. */
  plan: BuildPlan | null;
}

export function pressEvent(o: { kind: "get" | "next"; host: DataHost; press: PressView; selection: DataSelection; offers: DataOffer[]; mode: DownloadMode; area: Area | null }): SourcePress {
  const plan = o.host === "picker" ? buildPlanFor({ view: "sources", selection: o.selection, offers: o.offers, mode: o.mode, area: o.area }) : null;
  return {
    kind: o.kind, view: "sources", host: o.host, press: o.press, plan,
    request: plan ? plan.request : requestFromPress(o.press, o.selection),
    authorizations: o.kind === "get" ? authorizationsFor(o.press) : [],
  };
}

// ---- the whole model of the view ---------------------------------------------------------------------------------------------

export interface SourceViewInput {
  host: DataHost;
  state: WorldInfoWide | null;
  offers: DataOffer[];
  selection: DataSelection;
  mode?: DownloadMode;
  area?: Area | null;
  deep?: boolean;
  today?: number;
  catalog?: CatalogSnapshot;
}

export interface SourceViewModel {
  axis: Axis;
  labels: AxisLabel[];
  deep: boolean;
  folder: FolderRow[];
  folderCount: string | null;
  available: AvailableBlock[];
  quiet: ReturnType<typeof quietRows>;
  window: WindowModel;
  rainCoverage: RainCoverage | null;
  press: PressView;
  ui: PressUi;
  /** "Catalog as of 2026-12-01; not checked live" and the line about estimates. */
  catalogLine: string;
  offlineText: string | null;
  excluded: { title: string; why: string }[];
  tickedCount: number;
  /** For each source being got, which data it uses at the era the host carries, when that is not the era. */
  nodeNotes: string[];
  /** The era carried from the host, when it is not Today: drawn as a thin marker on the axis. */
  era: number | null;
}

/** "Height of the land: using the data for 2011–15 (nearest available), 11 years from 1950." for each source in the press. */
export function nodeNotes(press: PressView, offers: DataOffer[], sel: DataSelection, state: WorldInfoWide | null, today = thisYear()): string[] {
  const out: string[] = [];
  for (const i of press.items) {
    const o = offers.find((x) => x.id === i.id);
    if (!o || i.kind !== "get") continue;
    const w = nodeUseWords(nodeInUse(o.id, sel.era, sourceNodes(o, state, today), sel), sel.era, today);
    if (w) out.push(`${o.makes}: ${lowerFirst(w.line)}${w.distance ? `, ${w.distance}` : ""}.`);
  }
  return out;
}

/** The slider's key words, from NODE_WORDS (the one copy). */
export const NODE_KEY = [
  { kind: "held" as const, text: NODE_WORDS.inFolder },
  { kind: "get" as const, text: NODE_WORDS.canGet },
  { kind: "user" as const, text: NODE_WORDS.yours },
];

export function sourceViewModel(i: SourceViewInput): SourceViewModel {
  const today = i.today ?? thisYear();
  const mode = i.mode ?? "live";
  const catalog = i.catalog ?? CATALOG;
  const area = i.area ?? null;
  const stops = stopsFor({ state: i.state, offers: i.offers, added: i.selection.added, today });
  const bands = bandsFor({ state: i.state, offers: i.offers, selection: i.selection, today });
  const { axis, deep } = axisFor({ stops, bands, deep: i.deep, today });
  const press = pressFor({ view: "sources", host: i.host, selection: i.selection, offers: i.offers, state: i.state, mode, area, today });
  const folder = folderRows(i.state, today);
  return {
    axis, deep, labels: axisLabels(axis, today), folder,
    folderCount: folder.length ? `${folder.length} file${folder.length === 1 ? "" : "s"}, from their dictionaries` : null,
    available: availableBlocks(i.offers, { sel: i.selection, area, state: i.state, today, mode, catalog }),
    quiet: quietRows(i.offers, axis, { today, catalog }),
    window: windowFor({ offers: i.offers, selection: i.selection, state: i.state, today }),
    rainCoverage: rainCoverage(area, i.offers),
    press, ui: pressUi(press, i.host),
    catalogLine: catalog.line,
    offlineText: mode === "offline" ? offlineBanner(catalog.asOf) : null,
    excluded: catalog.excluded,
    tickedCount: press.items.filter((x) => x.kind === "get").length,
    nodeNotes: nodeNotes(press, i.offers, i.selection, i.state, today),
    era: i.selection.era < today ? i.selection.era : null,
  };
}

/** The grayed items this view shows, so the harness and tests agree on which ones exist (from the shared list). */
export const SOURCE_VIEW_GRAYED = ["check-newer", "find-data", "monthly-rain"].map((id) => GRAYED.find((g) => g.id === id)!).filter(Boolean);
