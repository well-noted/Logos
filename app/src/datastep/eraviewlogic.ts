// The Era view's own arithmetic and words, on top of the shared model in logic.ts. Pure: no DOM, no host, no clock (pass
// `today`). EraView.tsx draws what these return.

import {
  CATALOG, LATER, axisFor, barFor, basisAt, bandsFor, eraChips, formatYear, grayedWords, groupLabel, hasFolderData, heldEras, inFolder,
  isGrayed, layerAtEra, layerSlots, mixedEras, normalizeBasis, pressFor, rainViews, readYear, recordedScore, seriesBasis, seriesYears, sizeOf,
  sizeText, stopsFor, thisYear, yearRange, NODE_WORDS, layerNodes, nearestNode, nodeDistance, nodeInUse, nodeUseWords, nodesForLayer,
  type Area, type DataNode, type EraChip, type LayerSlot, type MixedEras, type NodeUse, type PressView, type RainView,
} from "./logic";
import type {
  Axis, Band, BarView, BasisId, DataHost, DataOffer, DataSelection, DownloadMode, EraWindow, LayerInfoWide, PendingFile, Stop, WorldInfoWide,
} from "./types";

/** The groups in the order the Era view lists them; a folder's own order comes first when it has one. */
export const GROUP_ORDER = ["land", "water", "cover", "built", "weather", "soils", "records"];

/** A group with more layers than this, all from one file, is one row with its layers listed under it (Dust Bowl soils). */
export const SUMMARY_OVER = 6;

const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;

// ---- words for the states ----------------------------------------------------------------------------------------

/** The banner at the top of the data panel when offline. */
export function offlineBanner(asOf: string = CATALOG.asOf): { title: string; text: string } {
  return {
    title: "You're offline.",
    text: `The list below is from the catalog as of ${asOf}, not checked live. Get is off until you're back online. Layers already in your model's folder are still available.`,
  };
}

/** The line under the When? row. */
export function catalogLine(asOf: string = CATALOG.asOf): { title: string; text: string } {
  return { title: `Catalog as of ${asOf}; not checked live.`, text: "Sizes marked “~” are estimates. A score appears once the data are in." };
}

// There is no "only modern data" box: each row says which node it uses instead.

/**
 * How a stop is drawn on the slider as a node: "held" (in the folder: the model's era, a variant, an era set's era),
 * "get" (a catalog edition Logos can get), "user" (a file of yours). Today is the axis end, not a node.
 */
export function stopNodeKind(s: Pick<Stop, "kind">): "held" | "get" | "user" | null {
  if (s.kind === "today") return null;
  if (s.kind === "catalog") return "get";
  if (s.kind === "user") return "user";
  return "held";
}

/** Said on the rain row when CHIRPS v2 (or both versions) do not cover the area. Decided from the box alone. */
export function rainCoverageWords(area: Area | null, offers: DataOffer[]): { v2: string | null; neither: string | null } {
  const rain = offers.filter((o) => o.exclusiveGroup === "rain" && o.cadence === "yearly");
  if (!area || !rain.length) return { v2: null, neither: null };
  const outside = (o: DataOffer) => o.status === "unavailable";
  const chirps = rain.filter((o) => o.id.startsWith("chirps"));
  if (chirps.length && chirps.every(outside)) {
    // Another built source (GPCC, worldwide) may still cover it: say so, with how coarse it is.
    const other = rain.find((o) => !o.id.startsWith("chirps") && o.status === "ready");
    const rest = other ? ` ${other.shortTitle ?? other.title} does, at ${other.resolution}; or you can add your own rain file.` : " You can add your own rain file.";
    return { v2: null, neither: `Neither version of CHIRPS covers this area (it stops at 60°).${rest}` };
  }
  const v2 = rain.find((o) => o.shortTitle === "v2");
  if (!v2 || v2.coverage.kind !== "lat") return { v2: null, neither: null };
  const lim = v2.coverage.north;
  const north = area.north > lim, south = area.south < -lim;
  // offersFor makes v2 unavailable when any part of the box is outside; the words tell all-outside from part-outside.
  if (area.south >= lim || area.north <= -lim) {
    const lat = north ? area.south : area.north;
    const at = `${Math.abs(Math.round(lat * 10) / 10)}° ${lat >= 0 ? "N" : "S"}`;
    return { v2: `CHIRPS v2 has no rain here. CHIRPS v2 covers ${lim}° north to ${lim}° south. This area is at ${at}. CHIRPS v3 covers 60° north to 60° south.`, neither: null };
  }
  if (north || south) {
    const side = north ? `north of ${lim}° N` : `south of ${lim}° S`;
    return { v2: `Part of this area (${side}) has no v2 rain. Use v3, or choose a smaller area.`, neither: null };
  }
  return { v2: null, neither: null };
}

// ---- the When? row, the slider, the chips -----------------------------------------------------------------------------

export interface EraSlider { stops: Stop[]; bands: Band[]; axis: Axis; deep: boolean }

/** Everything the slider draws: stops where data are, shaded series, the axis (Deep time when asked or when the era needs it). */
export function eraSlider(o: { state: WorldInfoWide | null; offers: DataOffer[]; selection: DataSelection; deep?: boolean; today?: number }): EraSlider {
  const today = o.today ?? thisYear();
  const stops = stopsFor({ state: o.state, offers: o.offers, added: o.selection.added, today });
  // A series fetched into the folder is both a held offer and a layer with a span: draw it once.
  const raw = bandsFor({ state: o.state, offers: o.offers, selection: o.selection, today });
  const seen = new Set<string>();
  const bands = raw.filter((b) => { const k = `${b.from}-${b.to}`; if (seen.has(k)) return false; seen.add(k); return true; }).map((b, row) => ({ ...b, row }));
  const { axis, deep } = axisFor({ stops, bands, deep: o.deep, typed: o.selection.era, today });
  return { stops, bands, axis, deep };
}

/** The When? row's two choices: Today, or the era (the model's era, or "Another year" until one is picked). */
export function whenChoice(state: WorldInfoWide | null, era: number, today = thisYear()): { todayOn: boolean; eraName: string; eraTarget: number | null } {
  const base = state?.era ?? null;
  if (era < today) return { todayOn: false, eraName: formatYear(era, today), eraTarget: era };
  return { todayOn: true, eraName: base !== null && base < today ? formatYear(base, today) : "Another year", eraTarget: base !== null && base < today ? base : null };
}

export type TypedYear = { ok: true; year: number; deep: boolean } | { ok: false; message: string };
/** A typed year applied (Enter): read it, and say whether the axis must widen to Deep time. */
export function applyTypedYear(text: string, axisStart: number, today = thisYear()): TypedYear {
  const r = readYear(text, today);
  if (!r.ok) return r;
  return { ok: true, year: r.year, deep: r.year < axisStart };
}

/** The quick chips, with Earliest map's reason also when the only stops are today's (a new place after Build). */
export function quickChips(stops: Stop[], state: WorldInfoWide | null, today = thisYear()): ReturnType<typeof eraChips> {
  const c = eraChips(stops, state, today);
  const quick: EraChip[] = c.quick.map((q) => (q.id === "earliest" && !q.enabled ? { ...q, reason: "No older maps for this area" } : q));
  return { ...c, quick };
}

export type LabelPlace = "below" | "above" | null;
/**
 * Where each stop's label goes so labels never overlap: below the track, else above it, else none (the tooltip still says
 * it). On a phone (`compact`) only stops marked `keep` are labeled. Widths are estimated from the text.
 */
export function stopLabelPlaces(stops: Stop[], axis: Axis, widthPx: number, compact = false, charPx = 6): LabelPlace[] {
  const end: [number, number] = [-Infinity, -Infinity];
  return stops.map((s) => {
    // The thumb's own label and the axis already say Today.
    if (!s.label || (compact && !s.keep) || widthPx <= 0 || s.year >= axis.end) return null;
    const w = s.label.length * charPx + 8;
    const x = axis.toF(s.year) * widthPx;
    const a = Math.max(0, Math.min(widthPx - w, x - w / 2)), b = a + w;
    for (const row of [0, 1] as const) {
      if (a >= end[row] + 4) { end[row] = b; return row === 0 ? "below" : "above"; }
    }
    return null;
  });
}

/** The mixed-eras flag for what the view shows: the era set's groups, and a ticked or held series whose years miss the era. */
export function mixedForView(o: { state: WorldInfoWide | null; selection: DataSelection; offers: DataOffer[]; today?: number }): MixedEras {
  const today = o.today ?? thisYear();
  const st = o.state;
  const base = st?.era ?? o.selection.era;
  const set = st?.eraSet ? st.eraSets[st.eraSet] ?? {} : {};
  const series: { label: string; from: number; to: number }[] = [];
  for (const of of o.offers) {
    if (of.status !== "ready" || of.shape !== "series") continue;
    const held = inFolder(of, st);
    if (!held && !o.selection.ticked[of.id]) continue;
    const y = seriesYears(of, held ? null : o.selection.years);
    if (y) series.push({ label: of.variable ?? of.makes.toLowerCase(), from: y.from, to: y.to });
  }
  return mixedEras({ baseEra: base, groupEras: set, series, today });
}

// ---- the press, softened for the Era view ----------------------------------------------------------------

export interface EraPress extends PressView {
  /** One more line, when a ticked layer uses a node away from the era. */
  extra: string | null;
  /** "Tick something under “Also for this area” to get it." */
  alsoHint: string | null;
}

const lowerFirst = (s: string) => s.charAt(0).toLowerCase() + s.slice(1);

/**
 * The Era view's press: `pressFor` with two changes, so the button never says something untrue:
 * - A model whose folder holds data, with nothing new ticked, says its data are in the folder.
 * - A ticked layer whose nearest (or chosen) node is away from the era says which data it uses, beside the press.
 * "Nothing covers" means no node at all (`nothingCovers`), so an era with no node of its own is not "nothing".
 * Offline: the button is off with "Needs the internet"; the banner says the rest.
 */
export function eraPressFor(o: {
  host: DataHost; selection: DataSelection; offers: DataOffer[]; state: WorldInfoWide | null; mode?: DownloadMode; area?: Area | null; today?: number;
}): EraPress {
  const today = o.today ?? thisYear();
  const era = o.selection.era;
  const p = pressFor({ ...o, view: "eras" });
  const out: EraPress = { ...p, extra: null, alsoHint: null };
  if (p.kind === "offline") {
    return { ...out, note: "Needs the internet", line: o.host === "picker" ? "You can still build a flat world now and add data later from the Landscape tab." : null };
  }
  if (p.kind === "later") return out;
  if (p.kind === "get") {
    const lines: string[] = [];
    for (const i of p.items) {
      const x = o.offers.find((y) => y.id === i.id);
      if (!x || x.shape === "series" || !x.variable) continue;
      const nodes = nodesForLayer(x.variable, { state: o.state, offers: o.offers, added: o.selection.added, today });
      const w = nodeUseWords(nodeInUse(x.variable, era, nodes, o.selection), era, today);
      if (w) lines.push(`${x.makes}: ${lowerFirst(w.line)}${w.distance ? `, ${w.distance}` : ""}.`);
    }
    if (lines.length) out.extra = lines.join(" ");
    return out;
  }
  if (o.host === "land" && hasFolderData(o.state) && (p.kind === "nothing-covers" || p.kind === "nothing-ticked")) {
    const unheld = layerSlots(o.offers, o.selection).filter((s) => !s.offers.some((x) => inFolder(x, o.state)));
    return {
      ...out, kind: "in-folder", label: null, enabled: false, note: null,
      line: unheld.length ? "This era's data that the model uses are in the folder." : "This era's data are in the folder.",
      alsoHint: unheld.length ? "Tick something under “Also for this area” to get it." : null,
    };
  }
  return out;
}

// ---- rows ---------------------------------------------------------------------------------------------------------------

/** Which node a row uses at the thumb's era, the words for it, and every node the stand-in chooser lists. */
export interface RowNodes {
  /** The layer key the choice is stored under in `selection.standIns`. */
  key: string;
  nodes: DataNode[];
  use: NodeUse | null;
  /** "Using the data for 2011–15 (nearest available)", with "61 years from 1950"; null when the era is inside the node. */
  words: { line: string; distance: string | null } | null;
  /** Show "Use other data…": more than one node, or a choice already made. */
  chooser: boolean;
}

export function rowNodes(key: string, era: number, ctx: { state: WorldInfoWide | null; offers: DataOffer[]; selection: DataSelection; today?: number }): RowNodes {
  const today = ctx.today ?? thisYear();
  const nodes = nodesForLayer(key, { state: ctx.state, offers: ctx.offers, added: ctx.selection.added, today });
  const use = nodeInUse(key, era, nodes, ctx.selection);
  return { key, nodes, use, words: nodeUseWords(use, era, today), chooser: nodes.length > 1 || !!use?.picked };
}

/** One line of the stand-in chooser: the node, its years, where it is, how far from the era. */
export function nodeChoiceText(n: DataNode, era: number, today = thisYear()): { title: string; detail: string } {
  const where = n.kind === "user" ? NODE_WORDS.yours : n.held ? NODE_WORDS.inFolder : NODE_WORDS.canGet;
  const d = nodeDistance(era, n);
  return { title: `${n.yearText} · ${n.label}`, detail: `${where}${d ? ` · ${NODE_WORDS.distance(d, formatYear(era, today))}` : ""}` };
}

/** A catalog layer slot (elevation; rain with its v3/v2 choice), for a new place or held after Build. */
export interface SlotRowView {
  slot: LayerSlot;
  offer: DataOffer;
  held: boolean;
  ticked: boolean;
  /** Can be ticked now (ready, not held, Get not grayed). */
  tickable: boolean;
  basis: BasisId;
  basisWords: string;
  bar: BarView;
  size: string;
  sizeNote: string | null;
  segments: [number, number][];
  ticks: number[];
  ribLeft: string;
  ribRight: string;
  years: EraWindow | null;
  rain: RainView[] | null;
  /** The nodes of this layer (not for a series: it keeps its own years). */
  nodes: RowNodes | null;
}

export function slotRowView(slot: LayerSlot, o: { state: WorldInfoWide | null; selection: DataSelection; area: Area | null; mode: DownloadMode; today?: number; allOffers?: DataOffer[] }): SlotRowView {
  const today = o.today ?? thisYear();
  const heldOffer = slot.offers.find((x) => inFolder(x, o.state)) ?? null;
  const offer = heldOffer ?? slot.chosen;
  const held = !!heldOffer;
  const series = offer.shape === "series";
  const heldLayer = held ? o.state?.layers.find((l) => l.name === offer.variable) ?? null : null;
  const years = series ? (held && heldLayer?.span ? { from: heldLayer.span[0], to: heldLayer.span[1] } : seriesYears(offer, o.selection.years)) : null;
  const b = series ? seriesBasis(years ?? { from: offer.from ?? 0, to: offer.to ?? 0 }) : basisAt(offer, o.selection.era, today);
  const size = sizeOf(offer, { area: o.area, years: o.selection.years });
  const nodes = !series && offer.variable ? rowNodes(offer.variable, o.selection.era, { state: o.state, offers: o.allOffers ?? slot.offers, selection: o.selection, today }) : null;
  return {
    slot, offer, held, ticked: held || !!o.selection.ticked[offer.id], tickable: !held && offer.status === "ready" && o.mode !== "cut3",
    basis: b.basis, basisWords: b.words,
    bar: barFor(null, { missing: held ? "fetched" : "catalog" }),
    size: held ? "in the folder" : sizeText(size), sizeNote: held ? (heldLayer?.file ? heldLayer.file.replace(/[^/]+$/, "") : null) : size.known ? (size.note ?? (size.estimate ? "estimate" : null)) : null,
    segments: series ? (years ? [[years.from, years.to]] : []) : offer.from !== null ? [[offer.from, today]] : [],
    ticks: !series && offer.stopYear != null ? [offer.stopYear] : [],
    ribLeft: series ? (years ? yearRange(years.from, years.to) : "no years chosen") : offer.from !== null ? `observed from ${offer.from}` : "as it is now",
    ribRight: series ? "its own years; not the slider" : "hatched: before its years",
    years,
    // A slot holds only ready offers; the rain choice also shows a version that is not ready here (v2 north of 50°N), disabled.
    rain: offer.exclusiveGroup === "rain" ? rainViews(o.allOffers ?? slot.offers) : null,
    nodes,
  };
}

/** A layer already in the folder (an existing model), read at the node it uses. */
export interface FolderRowView {
  layer: LayerInfoWide;
  /** The era this row is asked about: the thumb's, or at the model's own era its group's era under the current era set. */
  era: number | null;
  /** The era came from the era set, not the thumb. */
  fromSet: boolean;
  basis: BasisId | null;
  basisWords: string;
  bar: BarView;
  series: boolean;
  held: number[];
  ribLeft: string;
  ribRight: string | null;
  /** Show the confidence ribbon (steps between recorded variants). */
  ribbon: boolean;
  nodes: RowNodes;
}

export function groupEraOf(layer: LayerInfoWide, state: WorldInfoWide): number | null {
  if (!layer.group || !state.eraSet) return null;
  return state.eraSets[state.eraSet]?.[layer.group] ?? null;
}

/**
 * A folder layer's row. At the model's own era it reads the era its group runs under the current era set; elsewhere the
 * thumb previews. It uses the node nearest that era (or the one the user chose) and says so when that is not the era.
 */
export function folderRowView(layer: LayerInfoWide, state: WorldInfoWide, thumb: number, today = thisYear(), ctx?: { offers?: DataOffer[]; selection?: DataSelection }): FolderRowView {
  const ge = groupEraOf(layer, state);
  const fromSet = ge !== null && (state.era === null || thumb === state.era);
  const e = fromSet ? (ge as number) : thumb;
  const sel = ctx?.selection ?? { ...emptySel(), era: thumb };
  const nodes = rowNodes(layer.name, e, { state, offers: ctx?.offers ?? [], selection: sel, today });
  const n = nodes.use?.node ?? null;
  // Read the layer at the node it uses: a held node's own era, clamped into a series' span.
  const readAt = n && n.held ? Math.max(n.from, Math.min(n.to, e)) : e;
  const at = layerAtEra(layer, readAt, state.era);
  const held = heldEras(layer, state.era);
  const series = layer.kind === "series";
  const f = (y: number) => formatYear(y, today);
  const exact = !!nodes.use?.exact;
  let words: string;
  if (series && layer.span) words = `its own record, ${yearRange(layer.span[0], layer.span[1])}`;
  else if (series) words = exact ? `${f(at.era ?? e)}, its own record` : `the record for ${f(at.era ?? e)}`;
  else words = exact || at.era === null ? "as recorded" : `as recorded for ${f(at.era)}`;
  const basis = at.basis ?? (series ? "observed" : null);
  const bar = barFor(at.confidence, { recordedFor: !exact || series ? at.era : null, today });
  const recorded = recordedScore(layer.confidence) !== null || layer.variants.some((v) => recordedScore(v.confidence) !== null);
  return {
    layer, era: e, fromSet, basis, basisWords: words, bar, series, held,
    ribLeft: layer.span ? `held ${yearRange(layer.span[0], layer.span[1])}` : held.length > 1 ? `held: ${held.map(f).join(", ")}` : held.length ? `one recorded variant (${f(held[0])})` : "no era recorded",
    ribRight: fromSet ? `its group's era: ${f(e)}` : held.length > 1 ? "steps between recorded variants" : null,
    ribbon: recorded, nodes,
  };
}

const emptySel = (): DataSelection => ({ era: thisYear(), ticked: {}, rainSource: "", years: null, windows: {}, added: [], always: false });

/** Many layers from one file in one group (Dust Bowl soils: 16 layers in morton-patches.csv) as one row. */
export interface GroupSummaryView {
  group: string;
  layers: LayerInfoWide[];
  used: number;
  file: string | null;
  source: string | null;
  basis: BasisId | null;
  basisWords: string;
  bar: BarView;
  /** One line per layer: "soil-weg · 0.85" or "sub-sand · 0.85 · not used". */
  lines: string[];
  /** "Using the data for 1935 (nearest available)" when the thumb is away from their era (the first layer's nodes). */
  words: { line: string; distance: string | null } | null;
}

export function groupSummaryView(group: string, layers: LayerInfoWide[], state: WorldInfoWide, today = thisYear(), thumb?: number): GroupSummaryView {
  const used = layers.filter((l) => l.usedByModel);
  const scores = used.map((l) => recordedScore(l.confidence));
  const recorded = scores.filter((s): s is number => s !== null);
  const same = recorded.length === used.length && recorded.length > 0 && recorded.every((s) => s === recorded[0]);
  const low = recorded.length ? Math.min(...recorded) : null;
  const bases = [...new Set(layers.map((l) => normalizeBasis(l.basis)))];
  const era = state.era;
  const words = era !== null ? `as recorded for ${formatYear(era, today)}` : "as recorded";
  let bar = barFor(low, { today });
  if (low !== null) bar = { ...bar, caption: same ? `${low.toFixed(2)} each, recorded` : `lowest recorded: ${low.toFixed(2)}${recorded.length < used.length ? `; ${used.length - recorded.length} with no score recorded` : ""}` };
  const files = [...new Set(layers.map((l) => l.file))];
  const at = thumb ?? era ?? today;
  const use = layers.length ? nearestNode(at, layerNodes(layers[0], state)) : null;
  return {
    group, layers, used: used.length, file: files.length === 1 ? files[0] : null, source: layers.find((l) => l.source)?.source ?? null,
    basis: bases.length === 1 ? bases[0] : null, basisWords: words, bar,
    lines: layers.map((l) => `${l.name} · ${recordedScore(l.confidence)?.toFixed(2) ?? "no score recorded"}${l.usedByModel ? "" : " · not used"}`),
    words: nodeUseWords(use, at, today),
  };
}

export type EraRowView =
  | { type: "slot"; key: string; v: SlotRowView }
  | { type: "folder"; key: string; v: FolderRowView }
  | { type: "summary"; key: string; v: GroupSummaryView }
  | { type: "later"; key: string; offer: DataOffer; words: string }
  | { type: "note"; key: string; title: string; text: string };

export interface EraGroupView { key: string; label: string; count: string | null; rows: EraRowView[] }
export interface EraLayout {
  /** True when the folder holds layers the catalog did not make (an existing model such as the Dust Bowl). */
  folderMode: boolean;
  groups: EraGroupView[];
  /** Folder mode: catalog layers this model does not use yet, nothing ticked, in a fold. */
  also: { rows: EraRowView[]; laterNames: string[] } | null;
  /** Sources that do not cover this area (United States only, outside a latitude band). */
  unavailable: { title: string; why: string }[];
  added: PendingFile[];
}

/**
 * The Era view's rows, by group. A new place (or one whose folder holds only what the catalog fetched) shows each layer
 * slot in its group with the grayed sources beside it. A model with its own folder data shows its layers by group, and the
 * catalog layers it does not use go into "Also for this area", nothing ticked.
 */
export function eraLayout(o: { state: WorldInfoWide | null; offers: DataOffer[]; selection: DataSelection; area: Area | null; mode: DownloadMode; today?: number }): EraLayout {
  const today = o.today ?? thisYear();
  const st = o.state;
  const slots = layerSlots(o.offers, o.selection);
  const slotViews = slots.map((s) => slotRowView(s, { state: st, selection: o.selection, area: o.area, mode: o.mode, today, allOffers: o.offers }));
  const claimed = new Set(slotViews.filter((v) => v.held).map((v) => v.offer.variable ?? ""));
  const own = (st?.layers ?? []).filter((l) => !claimed.has(l.name));
  const folderMode = own.length > 0;

  const grayed: DataOffer[] = [];
  const seenGroup = new Set<string>();
  for (const x of o.offers) {
    if (!isGrayed(x)) continue;
    if (x.exclusiveGroup && x.cadence === "yearly") {
      // A grayed rain version (a build without rain): one row for both versions.
      if (seenGroup.has(x.exclusiveGroup)) continue;
      seenGroup.add(x.exclusiveGroup);
    }
    grayed.push(x);
  }
  const laterRow = (x: DataOffer): EraRowView => ({ type: "later", key: `later:${x.id}`, offer: x, words: grayedWords(x) ?? LATER });
  const rainWords = rainCoverageWords(o.area, o.offers);
  const unavailable = o.offers.filter((x) => x.status === "unavailable" && !(x.exclusiveGroup === "rain" && x.cadence === "yearly" && !rainWords.neither))
    .map((x) => ({ title: x.title, why: x.reason ?? x.coverageNote ?? "Does not cover this area" }));

  const order = [...Object.keys(st?.groups ?? {}), ...GROUP_ORDER].filter((g, i, a) => a.indexOf(g) === i);
  const groupOf = (g: string | null | undefined) => g ?? "other";
  const groups: EraGroupView[] = [];
  const get = (g: string): EraGroupView => {
    let x = groups.find((y) => y.key === g);
    if (!x) { x = { key: g, label: groupLabel(g), count: null, rows: [] }; groups.push(x); }
    return x;
  };

  if (folderMode) {
    const byGroup = new Map<string, LayerInfoWide[]>();
    for (const l of own) byGroup.set(groupOf(l.group), [...(byGroup.get(groupOf(l.group)) ?? []), l]);
    for (const g of [...order, ...byGroup.keys()].filter((g, i, a) => a.indexOf(g) === i)) {
      const ls = byGroup.get(g);
      if (!ls?.length) continue;
      const grp = get(g);
      const ge = st!.eraSet ? st!.eraSets[st!.eraSet]?.[g] ?? null : null;
      grp.count = `${plural(ls.length, "layer")}${ge !== null && ge !== undefined ? ` · era ${formatYear(ge, today)} from the era set` : ""}`;
      const files = new Set(ls.map((l) => l.file));
      if (ls.length > SUMMARY_OVER && files.size === 1) grp.rows.push({ type: "summary", key: `sum:${g}`, v: groupSummaryView(g, ls, st!, today, o.selection.era) });
      else for (const l of ls) grp.rows.push({ type: "folder", key: `layer:${l.name}`, v: folderRowView(l, st!, o.selection.era, today, { offers: o.offers, selection: o.selection }) });
    }
    // Held catalog slots (fetched into this folder) sit in their groups too.
    for (const v of slotViews.filter((s) => s.held)) get(v.offer.group).rows.push({ type: "slot", key: `slot:${v.slot.key}`, v });
    const alsoRows: EraRowView[] = slotViews.filter((s) => !s.held).map((v) => ({ type: "slot", key: `slot:${v.slot.key}`, v }));
    if (rainWords.neither) alsoRows.push({ type: "note", key: "note:rain", title: "Rain", text: rainWords.neither });
    return {
      folderMode, groups: sortGroups(groups, order),
      also: { rows: alsoRows, laterNames: grayed.map((x) => x.title) },
      unavailable, added: o.selection.added,
    };
  }

  for (const v of slotViews) get(v.offer.group).rows.push({ type: "slot", key: `slot:${v.slot.key}`, v });
  if (rainWords.neither) get("weather").rows.push({ type: "note", key: "note:rain", title: "Rain, year by year", text: rainWords.neither });
  for (const x of grayed) get(x.group).rows.push(laterRow(x));
  return { folderMode, groups: sortGroups(groups, order), also: null, unavailable, added: o.selection.added };
}

function sortGroups(groups: EraGroupView[], order: string[]): EraGroupView[] {
  const rank = (g: string) => { const i = order.indexOf(g); return i < 0 ? order.length : i; };
  return groups.filter((g) => g.rows.length).sort((a, b) => rank(a.key) - rank(b.key));
}

// ---- "Always get eras I pick": a standing choice, never a press ------------------------------------------

export const ALWAYS_LABEL = "Always get eras I pick";
/** The same words as the Source view's box. */
export const ALWAYS_TIP = "Only remembers your choice. Nothing downloads until you press Get. After you have pressed Get once, later areas start with those sources already ticked.";

/** Flips the box. Only `always` changes: no tick, no era, nothing fetched. Off by default (`emptySelection`). */
export function toggleAlways(sel: DataSelection, on?: boolean): DataSelection {
  return { ...sel, always: on ?? !sel.always };
}

/** "Why these bars?": what the bars are and are not. */
export const WHY_BARS =
  "Each bar shows only a confidence number recorded in the model's logos.toml by whoever made the data. Logos does not work one out, so catalog layers and newly fetched data show a hatched bar and “No score recorded”. The chip beside it says where the layer comes from at this era: Observed, a Stand-in (today's data, shown as it is) or None.";

/** The Add mine entry: what it does, and what the picker and the Landscape tab say about when the file is copied. */
export function addMineWords(host: DataHost): string {
  return host === "picker" ? "Will be copied into the model's folder at Build" : "Copied into this model's folder now";
}

/** A short "~48–53 MB" for the picker's "About … in all". */
export function aboutLine(p: PressView): string | null {
  return p.sum.text ? `About ${p.sum.text} in all` : null;
}
