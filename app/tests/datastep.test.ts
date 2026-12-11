// The data panel's shared model: years, stops, snapping, chips, rows, the press, the rain choice and Build.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  CATALOG, FLAT_LABEL, LATER, NOT_CHECKED, addFile, allInFolder, axisFor, barFor, basisAt, bandOf, bandsFor, buildPlanFor, clampYears, defaultAxis,
  defaultSelection, eraChips, eraSetChoices, eraValueText, formatYear, freeYear, groupEraLines, headlineFor, heldEras, inFolder, layerAtEra, layerCardForLayer,
  layerCardForOffer, layerSlots, makeAxis, mbText, mixedEras, mixedFromState, normalizeBasis, nothingCovers, offersFor, pressFor, previewLine, rainViews,
  readYear, recordedScore, seriesWithoutSpan, setRainSource, setYears, sizeOf, sourceSections, sourceTotals, stopsFor, sumSizes, tilesFor, toggleOffer,
  rainTimeWords, viewFromSetting, widenWorldInfo, yearAfterKey, yearAtPointer, folderFiles, grayedWords, GRAYED, emptySelection,
} from "../src/datastep/logic";
import { DUSTBOWL_WORLD, FETCHED_WORLD, PENAGUILA } from "../dev/app-harness/datastep-fixtures";

const T = 2026;
const offers = offersFor(PENAGUILA, "live");
const byId = (id: string) => offers.find((o) => o.id === id)!;

// ---- years ----

test("typed years: AD, CE, BC, BP, today, and refusals with the toast's words", () => {
  const y = (s: string) => { const r = readYear(s, T); return r.ok ? r.year : null; };
  assert.equal(y("1935"), 1935);
  assert.equal(y("AD 1100"), 1100);
  assert.equal(y("1100 CE"), 1100);
  assert.equal(y("ad1100"), 1100);
  assert.equal(y("500 BC"), -499);
  assert.equal(y("850 BP"), 1100);
  assert.equal(y("1,935"), 1935);
  assert.equal(y("today"), T);
  assert.equal(y("2090"), T, "later than today is Today");
  const bad = readYear("last tuesday", T);
  assert.equal(bad.ok, false);
  if (!bad.ok) assert.equal(bad.message, "“last tuesday” isn't a year Logos can read. Try “AD 1100”, “1935” or “850 BP”.");
  assert.equal(readYear("", T).ok, false);
  assert.equal(readYear("12.5", T).ok, false);
});

test("years print the way the slider labels them", () => {
  assert.equal(formatYear(T, T), "Today");
  assert.equal(formatYear(1935, T), "1935");
  assert.equal(formatYear(1100, T), "1100");
  assert.equal(formatYear(900, T), "AD 900");
  assert.equal(formatYear(-499, T), "500 BC");
});

// ---- the catalog for an area ----

test("the catalog snapshot says it was not checked live and carries credit for every ready source", () => {
  assert.equal(CATALOG.line, "Catalog as of 2026-11-24; not checked live");
  for (const s of CATALOG.sources.filter((x) => x.status === "ready")) assert.ok(s.credit.length > 10 && s.license && s.licenseFull, s.id);
  // No invented citation: a source without one says so.
  assert.equal(CATALOG.sources.find((s) => s.id === "worldcover")!.credit, "No citation recorded in this snapshot.");
});

test("release sources are ready; the rest are grayed with their words; unchecked ones say so", () => {
  assert.equal(byId("glo30").status, "ready");
  assert.equal(byId("chirps3").status, "ready");
  assert.equal(byId("worldcover").status, "later");
  assert.equal(grayedWords(byId("worldcover")), LATER);
  assert.equal(byId("gwa").status, "not-checked");
  assert.equal(grayedWords(byId("gwa")), NOT_CHECKED);
  assert.equal(grayedWords(byId("glo30")), null);
});

test("US-only sources are unavailable outside the United States, and not elsewhere", () => {
  assert.equal(byId("htmc").status, "unavailable");
  assert.equal(byId("htmc").reason, "United States only");
  const us = offersFor({ west: -102, south: 37, east: -101.5, north: 37.3 }, "live");
  assert.equal(us.find((o) => o.id === "htmc")!.status, "later");
});

test("v2 north of 50N is out of coverage and names v3; v3 covers up to 60N", () => {
  const north = offersFor({ west: 10, south: 55, east: 10.5, north: 55.4 }, "live");
  const v2 = north.find((o) => o.id === "chirps2")!;
  assert.equal(v2.status, "unavailable");
  assert.equal(v2.coverageNote, "Outside v2's coverage (50°N to 50°S); use v3");
  assert.equal(north.find((o) => o.id === "chirps3")!.status, "ready");
  const arctic = offersFor({ west: 10, south: 65, east: 10.5, north: 65.4 }, "live");
  assert.equal(arctic.find((o) => o.id === "chirps3")!.status, "unavailable");
  const straddle = offersFor({ west: 10, south: 49.8, east: 10.5, north: 50.4 }, "live");
  assert.equal(straddle.find((o) => o.id === "chirps2")!.status, "unavailable");
  assert.match(straddle.find((o) => o.id === "chirps2")!.coverageNote!, /^Part of this area is outside v2's coverage/);
});

test("cut modes gray what the build cannot get: rain for cut2, every Get for cut3", () => {
  const c2 = offersFor(PENAGUILA, "cut2");
  assert.equal(c2.find((o) => o.id === "glo30")!.status, "ready");
  assert.equal(c2.find((o) => o.id === "chirps3")!.status, "later");
  const c3 = offersFor(PENAGUILA, "cut3");
  assert.ok(c3.every((o) => o.status !== "ready"));
});

test("the rain choice: v3 first and preselected, v2 selectable, each with its credit line and v2's end note", () => {
  const v = rainViews(offers);
  assert.deepEqual(v.map((x) => x.id), ["chirps3", "chirps2", "gpcc"]);
  assert.equal(v[0].preselected, true);
  assert.equal(v[1].endNote?.startsWith("Production of CHIRPS v2 ends after December 2026."), true);
  assert.match(v[0].credit, /10\.15780\/G2JQ0P/);
  assert.match(v[1].credit, /Data Series 832/);
  assert.deepEqual(v[0].years, { from: 1981, to: 2025 });
  assert.deepEqual(v[1].years, { from: 1981, to: 2024 });
  assert.equal(v[0].endNote, null);
  // GPCC is the third choice: the older record (1891 on), its license still to verify, and no end note about CHIRPS.
  assert.deepEqual(v[2].years, { from: 1891, to: 2025 });
  assert.equal(v[2].preselected, false);
  assert.match(v[2].credit, /10\.5676\/DWD_GPCC/);
});

test("years for a series are held to the source's span, with the sentence for the toast", () => {
  const r = clampYears(byId("chirps3"), { from: 1970, to: 2030 });
  assert.deepEqual(r.years, { from: 1981, to: 2025 });
  assert.equal(r.message, "CHIRPS v3 has 1981 to 2025.");
  assert.equal(clampYears(byId("chirps3"), { from: 1990, to: 2000 }).changed, false);
});

// ---- the world info, widened ----

test("today's thin world info reads as a widened one with safe defaults", () => {
  const w = widenWorldInfo({ name: "X", eraLabel: "the 1930s", layers: [{ name: "relief", kind: "relief", basis: "stand-in", confidence: 0.5, description: null }] })!;
  assert.equal(w.era, null);
  assert.deepEqual(w.eraSets, {});
  assert.equal(w.layers[0].usedByModel, true);
  assert.deepEqual(w.layers[0].variants, []);
  assert.equal(widenWorldInfo(null), null);
  assert.equal(widenWorldInfo("x"), null);
});

test("a recorded score is a number from 0 to 1 and nothing else", () => {
  assert.equal(recordedScore(0.69), 0.69);
  assert.equal(recordedScore(0), 0);
  assert.equal(recordedScore(1.2), null);
  assert.equal(recordedScore(-1), null);
  assert.equal(recordedScore("0.9"), null);
  assert.equal(recordedScore(NaN), null);
  assert.equal(recordedScore(null), null);
  const w = widenWorldInfo({ layers: [{ name: "a", confidence: 7 }] })!;
  assert.equal(w.layers[0].confidence, null);
});

test("layers the model does not list in `uses` come out as unused when the host does not say", () => {
  const w = widenWorldInfo({ uses: ["relief"], layers: [{ name: "relief", kind: "relief" }, { name: "census", kind: "series" }] })!;
  assert.deepEqual(w.layers.map((l) => l.usedByModel), [true, false]);
});

// ---- basis chips ----

test("basis chips: recorded words map to chips; unknown words map to nothing", () => {
  assert.equal(normalizeBasis("stand-in"), "standin");
  assert.equal(normalizeBasis("Observed"), "observed");
  assert.equal(normalizeBasis("analogue"), "analog");
  assert.equal(normalizeBasis("wild guess"), null);
  assert.equal(normalizeBasis(null), null);
});

test("basis at an era: observed inside the span, stand-in for a snapshot outside it, none for a series outside its years", () => {
  const glo = byId("glo30"), rain = byId("chirps3");
  assert.equal(basisAt(glo, 2020, T).basis, "observed");
  assert.equal(basisAt(glo, 1935, T).basis, "standin");
  assert.match(basisAt(glo, 1935, T).words, /today's data, shown as it is \(measured 2011–2015\)/);
  assert.equal(basisAt(rain, 2000, T).basis, "observed");
  assert.equal(basisAt(rain, 1935, T).basis, "none");
});

// ---- bars: recorded scores only ----

test("the bar: three bands with the good end on the right; no score is a hatched empty bar, never a number", () => {
  assert.equal(bandOf(0.95)!.tone, "high");
  assert.equal(bandOf(0.69)!.tone, "mid");
  assert.equal(bandOf(0.4)!.tone, "mid");
  assert.equal(bandOf(0.39)!.tone, "low");
  assert.equal(bandOf(0.7)!.tone, "high");
  assert.equal(bandOf(null), null);
  const b = barFor(0.69, { recordedFor: 1935, today: T });
  assert.equal(b.valueText, "0.69, partly supported");
  assert.equal(b.caption, "0.69 Partly supported, recorded for 1935");
  const none = barFor(null);
  assert.equal(none.value, null);
  assert.equal(none.caption, "No score recorded");
  assert.equal(barFor(null, { missing: "catalog" }).caption, "No score recorded: a score once the data are in");
  assert.equal(barFor(null, { missing: "fetched" }).caption, "Scores for new data: Coming soon");
  assert.equal(barFor(1.7).value, null, "an out-of-range number is not a score");
});

// ---- stops, axis, snapping, keys ----

test("stops on a new place: the fetchable elevation edition and Today, nothing from grayed sources", () => {
  const s = stopsFor({ state: null, offers, today: T });
  assert.deepEqual(s.map((x) => [x.year, x.kind]), [[2013, "catalog"], [T, "today"]]);
  assert.equal(s[0].label, "elevation 2011–15");
  assert.equal(stopsFor({ state: null, offers: offersFor(PENAGUILA, "cut3"), today: T }).length, 1, "with every Get grayed only Today remains");
});

test("stops on the Dust Bowl: the model's era, the 2017 wind variant and era set, the catalog edition, Today", () => {
  const s = stopsFor({ state: DUSTBOWL_WORLD, offers: offersFor({ west: -102, south: 37, east: -101.5, north: 37.3 }), today: T });
  assert.deepEqual(s.map((x) => x.year), [1935, 2013, 2017, T]);
  assert.equal(s[0].kind, "base");
  assert.ok(s[0].notes.includes("the model's era"));
  assert.ok(s[2].notes.some((n) => /wind, variant 2017/.test(n)) && s[2].notes.some((n) => /era set land-1935-weather-2017/.test(n)), "two sources at 2017 merge into one stop whose tooltip lists both");
});

test("stops from different sources within two years merge; two editions of one source never do; user files stay apart", () => {
  const st = { ...DUSTBOWL_WORLD, eraSets: {}, layers: [{ ...DUSTBOWL_WORLD.layers[0], variants: [
    { eraTag: "1999", era: 1999, file: "a", basis: null, confidence: null, present: true },
    { eraTag: "2000", era: 2000, file: "b", basis: null, confidence: null, present: true },
  ] }, { ...DUSTBOWL_WORLD.layers[1], variants: [{ eraTag: "2001", era: 2001, file: "c", basis: null, confidence: null, present: true }] }] };
  const s = stopsFor({ state: st, offers: [], today: T });
  assert.deepEqual(s.map((x) => x.year), [1935, 1999, 2000, T], "1999 and 2000 are two editions of one layer; 2001 joins 2000 (other layer)");
  const withFile = stopsFor({ state: null, offers, today: T, added: [{ name: "g.csv", kind: "Rain", variable: "gauge", era: 2013, short: "your gauge", source: "us", license: "ours", attested: true }] });
  assert.deepEqual(withFile.map((x) => [x.year, x.user]), [[2013, false], [2013, true], [T, false]]);
});

test("a stop at the same year as Today joins Today", () => {
  const st = { ...DUSTBOWL_WORLD, era: T, layers: [], eraSets: {} };
  const s = stopsFor({ state: st, offers: [], today: T });
  assert.equal(s.length, 1);
  assert.equal(s[0].kind, "today");
});

test("the axis starts at the earliest stop rounded down, never later than 1900; Deep time and typed years widen it", () => {
  const stops = stopsFor({ state: null, offers, today: T });
  const a = axisFor({ stops, today: T });
  assert.equal(a.axis.start, 1900);
  assert.equal(a.deep, false);
  const dust = axisFor({ stops: stopsFor({ state: DUSTBOWL_WORLD, offers: [], today: T }), today: T });
  assert.equal(dust.axis.start, 1900);
  const typed = axisFor({ stops, typed: -499, today: T });
  assert.equal(typed.deep, true);
  assert.ok(typed.axis.start <= -1000);
  const deep = axisFor({ stops, deep: true, today: T });
  assert.equal(deep.axis.start, -1000);
});

test("the axis is monotonic, reaches both ends, and gives the last 200 years about as much room as the 2,000 before", () => {
  const ax = defaultAxis(-1000, T);
  assert.equal(ax.toF(-1000), 0);
  assert.equal(ax.toF(T), 1);
  let last = -1;
  for (let y = -1000; y <= T; y += 7) { const f = ax.toF(y); assert.ok(f >= last); last = f; assert.ok(Math.abs(ax.toY(f) - y) < 1e-6 * 1 + 1e-6 || Math.abs(ax.toY(f) - y) < 0.01, `round trip ${y}`); }
  const lastTwoHundred = 1 - ax.toF(T - 200), twoThousandBefore = ax.toF(T - 200) - ax.toF(T - 2200);
  assert.ok(lastTwoHundred >= twoThousandBefore * 0.9, `${lastTwoHundred} vs ${twoThousandBefore}`);
  const m = makeAxis([[0, 0], [10, 0.5], [20, 1]]);
  assert.equal(m.toF(5), 0.25);
  assert.equal(m.toY(0.75), 15);
});

test("the thumb snaps to a stop within 8 px, Alt places freely and rounds by era", () => {
  const stops = stopsFor({ state: DUSTBOWL_WORLD, offers: [], today: T });
  const ax = axisFor({ stops, today: T }).axis;
  const w = 800;
  const f1935 = ax.toF(1935);
  assert.equal(yearAtPointer(f1935 + 5 / w, w, ax, stops, false), 1935);
  assert.notEqual(yearAtPointer(f1935 + 40 / w, w, ax, stops, false), 1935);
  assert.equal(yearAtPointer(f1935 + 5 / w, w, ax, stops, true), freeYear(ax.toY(f1935 + 5 / w)));
  assert.equal(freeYear(1234), 1230);
  assert.equal(freeYear(1637), 1635);
  assert.equal(freeYear(1937.4), 1937);
  assert.equal(yearAtPointer(2, w, ax, stops, true), ax.end, "off the end clamps to Today");
});

test("arrow keys: next or previous stop; Shift 10 years; Ctrl 1 year; Home and End", () => {
  const stops = stopsFor({ state: DUSTBOWL_WORLD, offers: [], today: T });
  const ax = axisFor({ stops, today: T }).axis;
  assert.equal(yearAfterKey(1935, { key: "ArrowRight" }, stops, ax), 2017);
  assert.equal(yearAfterKey(2017, { key: "ArrowLeft" }, stops, ax), 1935);
  assert.equal(yearAfterKey(1935, { key: "ArrowLeft" }, stops, ax), ax.start);
  assert.equal(yearAfterKey(2017, { key: "ArrowRight" }, stops, ax), T);
  assert.equal(yearAfterKey(1935, { key: "ArrowRight", shift: true }, stops, ax), 1945);
  assert.equal(yearAfterKey(1935, { key: "ArrowLeft", ctrl: true }, stops, ax), 1934);
  assert.equal(yearAfterKey(1935, { key: "Home" }, stops, ax), ax.start);
  assert.equal(yearAfterKey(1935, { key: "End" }, stops, ax), T);
  assert.equal(yearAfterKey(1935, { key: "x" }, stops, ax), null);
  assert.equal(yearAfterKey(T - 3, { key: "ArrowRight", shift: true }, stops, ax), T, "never past Today");
});

test("the slider's spoken value names what is there", () => {
  const stops = stopsFor({ state: DUSTBOWL_WORLD, offers: [], today: T });
  assert.equal(eraValueText(stops, 1935, T), "1935: the model's era, era set as-it-was: weather 1935");
  assert.equal(eraValueText(stops, 1950, T), "1950");
});

// ---- chips ----

test("chips: Today always; Earliest map only where older data exist; My eras from the era sets; grayed ones named", () => {
  const stops = stopsFor({ state: null, offers, today: T });
  const c = eraChips(stops, null, T);
  assert.equal(c.quick[0].enabled, true);
  assert.equal(c.quick[1].enabled, false);
  assert.equal(c.quick[1].reason, "No older maps for this area");
  assert.equal(c.myErasEmpty, "No era sets yet. A new model runs one era.");
  assert.deepEqual(c.grayed.map((g) => g.label), ["Before the dam", "Before the city"]);
  const ds = stopsFor({ state: DUSTBOWL_WORLD, offers: [], today: T });
  const d = eraChips(ds, DUSTBOWL_WORLD, T);
  assert.equal(d.quick[1].enabled, true);
  assert.equal(d.quick[1].year, 1935);
  assert.deepEqual(d.myEras.map((e) => [e.name, e.gloss, e.current]), [["as-it-was", "weather 1935", true], ["land-1935-weather-2017", "weather 2017", false]]);
  assert.equal(d.myErasEmpty, null);
});

test("every grayed feature has a unique id and says what it will do", () => {
  assert.equal(new Set(GRAYED.map((g) => g.id)).size, GRAYED.length);
  assert.ok(GRAYED.every((g) => g.label && g.what));
});

// ---- per-group lines, previews, the mixed flag ----

test("a group whose era differs from the model's gets a line; the base era's own do not", () => {
  assert.deepEqual(groupEraLines(DUSTBOWL_WORLD, T), []);
  const s2 = { ...DUSTBOWL_WORLD, eraSet: "land-1935-weather-2017" };
  const l = groupEraLines(s2, T);
  assert.equal(l.length, 1);
  assert.equal(l[0].text, "Weather: 2017, from the era set land-1935-weather-2017");
});

test("the preview line appears only when the thumb is off the model's era", () => {
  assert.equal(previewLine(DUSTBOWL_WORLD, 1935, T), null);
  assert.equal(previewLine(DUSTBOWL_WORLD, 2017, T), "Previewing 2017. The model still runs its era set as-it-was (1935). To run another era, pick one in My eras.");
  assert.equal(previewLine(null, 2017, T), null);
});

test("the mixed-eras sentence is computed from the era set, not the stored flag", () => {
  assert.equal(DUSTBOWL_WORLD.erasMixed, true, "logos.toml stores true for as-it-was");
  const a = mixedFromState(DUSTBOWL_WORLD, T);
  assert.equal(a.mixed, false);
  assert.equal(a.sentence, null);
  const b = mixedFromState({ ...DUSTBOWL_WORLD, eraSet: "land-1935-weather-2017" }, T);
  assert.equal(b.sentence, "This model combines eras: land 1935, weather 2017.");
});

test("a series whose years miss the model's era makes the sentence name it", () => {
  const m = mixedEras({ baseEra: 1935, series: [{ label: "rain", from: 1981, to: 2025 }], today: T });
  assert.equal(m.sentence, "This model combines eras: land 1935, rain 1981–2025.");
  assert.equal(mixedEras({ baseEra: T, series: [{ label: "rain", from: 1981, to: 2025 }], today: T }).mixed, false, "Today with rain through 2025 is not mixed");
  assert.equal(mixedEras({ baseEra: 2000, series: [{ label: "rain", from: 1981, to: 2025 }], today: T }).mixed, false);
  assert.equal(mixedEras({ baseEra: null, today: T }).mixed, false);
  assert.equal(eraSetChoices(null).length, 0);
});

// ---- layers at an era ----

test("a folder layer at an era is the nearest recorded variant, with its own recorded score", () => {
  const wind = DUSTBOWL_WORLD.layers.find((l) => l.name === "wind")!;
  assert.equal(layerAtEra(wind, 1935, 1935).variantTag, null);
  assert.equal(layerAtEra(wind, 2017, 1935).variantTag, "2017");
  assert.equal(layerAtEra(wind, 2017, 1935).exact, true);
  assert.equal(layerAtEra(wind, 1990, 1935).variantTag, "2017");
  assert.equal(layerAtEra(wind, 1960, 1935).variantTag, null);
  assert.equal(layerAtEra(wind, 1990, 1935).confidence, 0.69);
  assert.deepEqual(heldEras(wind, 1935), [1935, 2017]);
  const census = DUSTBOWL_WORLD.layers.find((l) => l.name === "census")!;
  assert.equal(layerAtEra(census, 1935, 1935).confidence, null);
});

test("series with no span cannot be drawn as a band, and are listed", () => {
  assert.deepEqual(seriesWithoutSpan(DUSTBOWL_WORLD), ["wind"]);
  const b = bandsFor({ state: DUSTBOWL_WORLD, offers: [], selection: null });
  assert.deepEqual(b.map((x) => [x.from, x.to]), [[1930, 1940], [1900, 1939]]);
});

// ---- headline ----

test("the Dust Bowl headline limits to the lowest recorded score of the layers it uses and counts honestly", () => {
  const h = headlineFor({ state: DUSTBOWL_WORLD, era: 1935, today: T });
  assert.equal(h.text, "1935 · Partly supported · limited by wind (0.69) · 0 of 22 layers are stand-ins");
  assert.equal(h.lowest!.name, "wind");
  assert.equal(h.noScoreUsed, 2, "section and quarter carry no recorded score");
  assert.equal(h.bar.value, 0.69);
  assert.match(headlineFor({ state: DUSTBOWL_WORLD, era: 2017, today: T }).detail, /for 1935; previewing 2017/);
});

test("an unused layer's score does not limit the headline; stand-ins are counted", () => {
  const st = { ...DUSTBOWL_WORLD, layers: [
    { ...DUSTBOWL_WORLD.layers[0], confidence: 0.95, basis: "stand-in" },
    { ...DUSTBOWL_WORLD.layers[1], confidence: 0.2, usedByModel: false },
  ] };
  const h = headlineFor({ state: st, era: 1935, today: T });
  assert.equal(h.lowest!.name, "relief");
  assert.equal(h.standIns, 1);
  assert.equal(h.total, 2);
});

test("a new place's headline says what it would hold and that no scores are recorded; no number appears", () => {
  const sel = defaultSelection("eras", { state: null, offers, today: T });
  const h = headlineFor({ state: null, era: T, offers, selection: sel, today: T });
  assert.equal(h.text, "Today: elevation 2011–15, rain 2016–2020");
  assert.match(h.detail, /^No scores recorded yet\./);
  assert.equal(h.bar.value, null);
  assert.doesNotMatch(h.text, /0\.\d\d/);
  const earlier = headlineFor({ state: null, era: 1900, offers, selection: sel, today: T });
  assert.equal(earlier.text, "1900: elevation 2011–15 (nearest available), rain 2016–2020");
  assert.equal(headlineFor({ state: null, era: T, offers, selection: emptySelection(T), today: T }).text, "Today: nothing chosen yet");
});

// ---- sizes and totals ----

test("sizes: GLO-30 per tile, CHIRPS a per-year estimate, v2 unknown; estimates are marked", () => {
  assert.equal(tilesFor(PENAGUILA), 1);
  assert.equal(tilesFor({ west: 0.5, south: 38.5, east: 1.5, north: 38.7 }), 2);
  assert.equal(tilesFor({ west: 0, south: 38, east: 1, north: 39 }), 1);
  const g = sizeOf(byId("glo30"), { area: PENAGUILA });
  // Only the share of the tile inside the area is downloaded (PENAGUILA is a tenth of a tile).
  const share = (PENAGUILA.east - PENAGUILA.west) * (PENAGUILA.north - PENAGUILA.south);
  assert.deepEqual([g.lo, g.hi, g.estimate, g.known], [32.7 * share, 32.7 * 1.35 * share, true, true]);
  assert.equal(sizeOf(byId("glo30"), { area: { west: 0.5, south: 38.5, east: 1.5, north: 38.7 } }).estimate, true);
  const r = sizeOf(byId("chirps3"), { years: { from: 1981, to: 2025 } });
  assert.equal(r.estimate, true);
  assert.equal(mbText(r.lo, r.hi), "~45–79 MB");
  assert.equal(sizeOf(byId("chirps2"), { years: { from: 1981, to: 2024 } }).known, false);
  assert.equal(sizeOf(byId("chirps3"), { years: { from: 2030, to: 2031 } }).hi, 0);
});

test("totals: measured sizes add exactly, estimates stay a range, unknown ones are counted", () => {
  const s = sumSizes([{ lo: 32.7, hi: 32.7, estimate: false, known: true, note: null }, { lo: 14.7, hi: 19.6, estimate: true, known: true, note: null }, { lo: 0, hi: 0, estimate: true, known: false, note: null }]);
  assert.equal(s.knownMB, 32.7);
  assert.equal(s.text, "~47–52 MB + 1 size unknown");
  assert.equal(mbText(32.7, 32.7), "32.7 MB");
});

// ---- selection ----

test("the Era view ticks what a new place would use; the Source view and an existing folder tick nothing", () => {
  const e = defaultSelection("eras", { state: null, offers, today: T });
  assert.deepEqual(Object.keys(e.ticked).filter((k) => e.ticked[k]).sort(), ["chirps3", "glo30"]);
  assert.deepEqual(e.years, { from: 2016, to: 2020 }, "a modern model gets 2016 to 2020, not the source's whole span");
  assert.equal(e.era, T);
  const s = defaultSelection("sources", { state: null, offers, today: T });
  assert.deepEqual(Object.values(s.ticked).filter(Boolean), []);
  const d = defaultSelection("eras", { state: DUSTBOWL_WORLD, offers, today: T });
  assert.deepEqual(Object.values(d.ticked).filter(Boolean), []);
  assert.equal(d.era, 1935);
});

test("rain sources exclude each other like radio buttons, and the choice carries the tick and the years", () => {
  let sel = defaultSelection("eras", { state: null, offers, today: T });
  sel = setRainSource(sel, "chirps2", offers);
  assert.equal(sel.rainSource, "chirps2");
  assert.equal(sel.ticked.chirps2, true);
  assert.equal(sel.ticked.chirps3, false);
  assert.deepEqual(sel.years, { from: 2016, to: 2024 }, "the years start where they were and end where v2 ends");
  sel = toggleOffer(sel, "chirps3", offers);
  assert.equal(sel.ticked.chirps2, false);
  assert.equal(sel.ticked.chirps3, true);
  assert.equal(sel.rainSource, "chirps3");
  const off = toggleOffer(sel, "chirps3", offers);
  assert.equal(off.ticked.chirps3, false);
  assert.equal(toggleOffer(sel, "worldcover", offers), sel, "a grayed source cannot be ticked");
  assert.equal(setRainSource(sel, "worldcover", offers), sel);
});

test("typed years are held to the source and the toast says so", () => {
  const sel = defaultSelection("eras", { state: null, offers, today: T });
  const r = setYears(sel, offers, { from: 1960, to: 2030 });
  assert.deepEqual(r.sel.years, { from: 1981, to: 2025 });
  assert.equal(r.message, "CHIRPS v3 has 1981 to 2025.");
  assert.equal(setYears(sel, offers, { from: 2000, to: 2010 }).message, null);
});

test("layer slots: rain is one row with two sources; the chosen one follows the rain source", () => {
  const sel = defaultSelection("eras", { state: null, offers, today: T });
  const slots = layerSlots(offers, sel);
  assert.deepEqual(slots.map((s) => s.key), ["glo30", "rain", "osm-roads", "osm-lakes"]);
  assert.equal(slots[1].chosen.id, "chirps3");
  assert.equal(layerSlots(offers, { ...sel, rainSource: "chirps2" })[1].chosen.id, "chirps2");
});

test("adding a file is refused without the attestation, and replaces a file of the same name", () => {
  const f = { name: "g.csv", kind: "Rain, year by year", variable: "rain-gauge", era: 1985, short: "your gauge", source: "School gauge", license: "Ours", attested: false };
  const sel = emptySelection(T);
  const no = addFile(sel, f);
  assert.equal(no.ok, false);
  if (!no.ok) assert.equal(no.message, "Confirm you have the right to use this file.");
  const yes = addFile(sel, { ...f, attested: true });
  assert.equal(yes.ok, true);
  if (yes.ok) {
    assert.equal(yes.sel.added.length, 1);
    const again = addFile(yes.sel, { ...f, attested: true, era: 1990 });
    assert.ok(again.ok && again.sel.added.length === 1 && again.sel.added[0].era === 1990);
  }
});

// ---- the press ----

const press = (view: "eras" | "sources", host: "picker" | "land", sel = defaultSelection(view, { state: null, offers, today: T }), extra: object = {}) =>
  pressFor({ view, host, selection: sel, offers, state: null, area: PENAGUILA, today: T, ...extra });

test("Era view on the Landscape tab: 'Get this era (~8–13 MB: elevation, rain 2016–2020)'", () => {
  const p = press("eras", "land");
  assert.equal(p.kind, "get");
  assert.equal(p.enabled, true);
  assert.equal(p.label, "Get this era (~8–13 MB: elevation, rain 2016–2020)");
  assert.equal(p.line, "One press is your OK to download from Copernicus DEM GLO-30 and CHIRPS v3. It adds 2 layers to this model as one change you can undo.");
});

test("Source view: 'Get 2 sources (~13–22 MB)', singular for one", () => {
  let sel = defaultSelection("sources", { state: null, offers, today: T });
  assert.equal(press("sources", "land", sel).kind, "nothing-ticked");
  assert.equal(press("sources", "land", sel).label, "Get 0 sources");
  assert.equal(press("sources", "land", sel).note, "Tick a source to get it");
  sel = toggleOffer(sel, "glo30", offers);
  assert.equal(press("sources", "land", sel).label, "Get 1 source (~3–4 MB)");
  sel = toggleOffer(sel, "chirps3", offers);
  assert.equal(press("sources", "land", sel).label, "Get 2 sources (~13–22 MB)");
});

test("the picker has Next: Build and says what Build will get; nothing is fetched before", () => {
  const p = press("eras", "picker");
  assert.equal(p.next, "Next: Build");
  assert.equal(p.label, null);
  assert.equal(p.line, "At Build, Logos will get: height of the land (Copernicus DEM GLO-30, ~3–4 MB) and rain, year by year, 2016–2020 (CHIRPS v3, ~5–9 MB). Nothing is downloaded before you press Build in the next step.");
  const none = press("eras", "picker", emptySelection(T));
  assert.equal(none.kind, "nothing-ticked");
  assert.equal(none.line, `Nothing ticked: Build will make a flat world, labeled “${FLAT_LABEL}”.`);
  const withFile = addFile(defaultSelection("eras", { state: null, offers, today: T }), { name: "g.csv", kind: "Rain", variable: "x", era: 1985, short: "gauge", source: "s", license: "l", attested: true });
  assert.ok(withFile.ok);
  if (withFile.ok) assert.match(press("eras", "picker", withFile.sel).line!, /, and copy 1 file of yours\. Nothing is downloaded/);
});

test("nothing to get means no node at all (Q19): an era with no node of its own is not 'nothing'", () => {
  const sel = { ...defaultSelection("eras", { state: null, offers, today: T }), ticked: {}, era: 1900 };
  const p = press("eras", "land", sel);
  assert.equal(p.kind, "nothing-ticked", "1900 has no node, but elevation and rain have nodes: the nearest is used");
  assert.equal(nothingCovers(offers, 1900, T), false);
  assert.equal(nothingCovers(offers, T, T), false);
  const none = offers.filter((o) => o.status !== "ready");
  assert.equal(nothingCovers(none, 1900, T), true);
  const q = pressFor({ view: "eras", host: "land", selection: sel, offers: none, state: null, today: T });
  assert.equal(q.kind, "nothing-covers");
  assert.equal(q.note, "Nothing Logos can get covers this area.");
  assert.equal(q.enabled, false);
});

test("everything in the folder: no button, a sentence; for the Source view 'Nothing new ticked.'", () => {
  const sel = { ...emptySelection(T), ticked: {} };
  const e = pressFor({ view: "eras", host: "land", selection: sel, offers, state: FETCHED_WORLD, area: PENAGUILA, today: T });
  assert.equal(e.kind, "in-folder");
  assert.equal(e.label, null);
  assert.equal(e.line, "This era's data are in the folder.");
  const s = pressFor({ view: "sources", host: "land", selection: sel, offers, state: FETCHED_WORLD, area: PENAGUILA, today: T });
  assert.equal(s.line, "Nothing new ticked.");
  assert.equal(inFolder(byId("glo30"), FETCHED_WORLD), true);
  assert.equal(inFolder(byId("chirps3"), FETCHED_WORLD), true);
  assert.equal(inFolder(byId("chirps2"), FETCHED_WORLD), false, "v2 is a different source from the v3 in the folder");
  assert.equal(allInFolder(offers, FETCHED_WORLD), true);
  assert.equal(allInFolder(offers, DUSTBOWL_WORLD), false);
  assert.equal(allInFolder(offers, null), false);
});

test("what is already in the folder is not asked for again", () => {
  const sel = { ...defaultSelection("eras", { state: null, offers, today: T }) };
  const p = pressFor({ view: "eras", host: "land", selection: sel, offers, state: FETCHED_WORLD, area: PENAGUILA, today: T });
  assert.equal(p.items.length, 0);
});

test("cut 3 grays the press and says what Build does; offline disables it with the offline words; rain grayed counts elevation only", () => {
  const o3 = offersFor(PENAGUILA, "cut3");
  const p3 = pressFor({ view: "eras", host: "picker", selection: defaultSelection("eras", { state: null, offers: o3, today: T }), offers: o3, state: null, mode: "cut3", today: T });
  assert.equal(p3.kind, "later");
  assert.equal(p3.grayed, true);
  assert.equal(p3.note, LATER);
  assert.equal(p3.label, "Get this era");
  assert.match(p3.line!, /Build makes a flat world, labeled “Flat: no land data yet”\./);
  const l3 = pressFor({ view: "sources", host: "land", selection: emptySelection(T), offers: o3, state: null, mode: "cut3", today: T });
  assert.equal(l3.label, "Get sources");
  assert.match(l3.line!, /The model keeps what its folder holds\./);
  const off = press("eras", "land", undefined, { mode: "offline" });
  assert.equal(off.kind, "offline");
  assert.equal(off.enabled, false);
  assert.equal(off.line, "You're offline. Getting data works when you're back online.");
  const o2 = offersFor(PENAGUILA, "cut2");
  const p2 = pressFor({ view: "eras", host: "land", selection: defaultSelection("eras", { state: null, offers: o2, today: T }), offers: o2, state: null, mode: "cut2", area: PENAGUILA, today: T });
  assert.equal(p2.label, "Get this era (~3–4 MB: elevation)");
});

test("the Source view's totals line splits measured from estimated", () => {
  const sel = toggleOffer(toggleOffer(defaultSelection("sources", { state: null, offers, today: T }), "glo30", offers), "chirps3", offers);
  const p = press("sources", "land", sel);
  assert.equal(p.totals.text, "2 sources · ~13–22 MB estimated · 2 licenses");
  assert.equal(sourceTotals([]).text, "0 sources · 0 MB · 0 licenses");
});

// ---- Build ----

test("Build carries step 3's choices: the request, the button and the credit lines (Q5 = B)", () => {
  const sel = defaultSelection("eras", { state: null, offers, today: T });
  const b = buildPlanFor({ view: "eras", selection: sel, offers, area: PENAGUILA });
  assert.equal(b.button, "Build and get 2 sources (~8–13 MB)");
  assert.equal(b.flat, false);
  assert.equal(b.flatLabel, null);
  assert.deepEqual(b.request.fetch, [{ id: "glo30", years: null }, { id: "chirps3", years: { from: 2016, to: 2020 } }]);
  assert.equal(b.request.rainSource, "chirps3");
  assert.equal(b.request.era, T);
  assert.equal(b.request.view, "eras");
  assert.equal(b.attribution.length, 2);
  assert.match(b.attribution[0], /Copernicus WorldDEM-30/);
  assert.deepEqual(b.terms.map((t) => t.id), ["glo30", "chirps3"]);
  assert.match(b.line, /OK to download these 2 sources/);
});

test("the rain choice and its years reach Build", () => {
  let sel = setRainSource(defaultSelection("eras", { state: null, offers, today: T }), "chirps2", offers);
  sel = setYears(sel, offers, { from: 1990, to: 2000 }).sel;
  const b = buildPlanFor({ view: "sources", selection: sel, offers, area: PENAGUILA });
  assert.deepEqual(b.request.fetch.find((f) => f.id === "chirps2"), { id: "chirps2", years: { from: 1990, to: 2000 } });
  assert.equal(b.request.rainSource, "chirps2");
  assert.equal(b.request.view, "sources");
  assert.match(b.items.find((i) => i.id === "chirps2")!.endNote!, /ends after December 2026/);
  assert.equal(b.items.find((i) => i.id === "chirps2")!.size.known, false);
  assert.match(b.button, /1 size unknown/);
});

test("with nothing ticked, or every Get grayed, Build makes a flat world labeled as such", () => {
  const none = buildPlanFor({ view: "eras", selection: emptySelection(T), offers, area: PENAGUILA });
  assert.equal(none.button, "Build a flat world");
  assert.equal(none.flatLabel, "Flat: no land data yet");
  const o3 = offersFor(PENAGUILA, "cut3");
  const c3 = buildPlanFor({ view: "eras", selection: defaultSelection("eras", { state: null, offers, today: T }), offers: o3, mode: "cut3", area: PENAGUILA });
  assert.equal(c3.flat, true);
  assert.equal(c3.request.fetch.length, 0);
  const f = addFile(emptySelection(T), { name: "g.csv", kind: "Rain", variable: "x", era: 1985, short: "gauge", source: "s", license: "l", attested: true });
  assert.ok(f.ok);
  if (f.ok) {
    const w = buildPlanFor({ view: "eras", selection: f.sel, offers, area: PENAGUILA });
    assert.equal(w.button, "Build and add 1 file");
    assert.equal(w.flat, true, "a file with no download is still a flat world beneath it");
    assert.equal(w.request.files.length, 1);
  }
});

// ---- cards and sections ----

test("a folder layer's card carries its recorded score, source and the era-set line", () => {
  const wind = DUSTBOWL_WORLD.layers.find((l) => l.name === "wind")!;
  const c = layerCardForLayer(wind, { ...DUSTBOWL_WORLD, eraSet: "land-1935-weather-2017" }, 2017, T);
  assert.equal(c.bar.value, 0.69);
  assert.equal(c.bar.caption, "0.69 Partly supported, recorded for 2017");
  assert.equal(c.eraLine, "Its group (weather) runs 2017 in the era set land-1935-weather-2017.");
  assert.equal(c.variants.length, 2);
  assert.match(c.source!, /GHCNh/);
  const census = layerCardForLayer(DUSTBOWL_WORLD.layers.find((l) => l.name === "census")!, DUSTBOWL_WORLD, 1935, T);
  assert.equal(census.bar.value, null);
  assert.equal(census.bar.caption, "No score recorded");
  assert.ok(census.tags.includes("not used by this model"));
});

test("a catalog card has no score, says where the data are from, and keeps v2's end note", () => {
  const c = layerCardForOffer(byId("chirps2"), { era: T, held: false, years: { from: 1981, to: 2024 }, today: T });
  assert.equal(c.bar.value, null);
  assert.equal(c.bar.caption, "No score recorded: a score once the data are in");
  assert.match(c.endNote!, /Production of CHIRPS v2 ends after December 2026/);
  assert.equal(c.basis, "observed");
  assert.match(c.inModel!, /rain \(name proposed\)/);
  assert.equal(layerCardForOffer(byId("glo30"), { era: 1935, held: true, today: T }).bar.caption, "Scores for new data: Coming soon");
  assert.equal(layerCardForOffer(byId("glo30"), { era: 1935, held: true, today: T }).basis, "standin");
});

test("source sections: available, not yet checked, coming later, not available here", () => {
  const s = sourceSections(offers);
  assert.deepEqual(s.available.map((o) => o.id), ["glo30", "chirps3", "chirps2", "gpcc", "osm-roads", "osm-lakes"]);
  assert.deepEqual(s.unchecked.map((o) => o.id), ["gwa"]);
  assert.ok(s.later.some((o) => o.id === "worldcover"));
  assert.ok(s.unavailable.some((o) => o.id === "htmc"));
  assert.ok(s.unavailable.every((o) => o.reason));
});

test("the folder's files: one row per data file with its layers", () => {
  const f = folderFiles(DUSTBOWL_WORLD);
  const patches = f.find((x) => x.file === "data/morton-patches.csv")!;
  assert.equal(patches.layers.length, 19);
  assert.equal(f.length, 5);
  assert.deepEqual(f.find((x) => x.file === "data/morton-wind-months.csv")!.eras, [2017]);
});

test("the view setting: unset or odd values mean By era", () => {
  assert.equal(viewFromSetting(undefined), "eras");
  assert.equal(viewFromSetting("sources"), "sources");
  assert.equal(viewFromSetting("eras"), "eras");
  assert.equal(viewFromSetting("both"), "eras");
});

test("a rain download estimated over 45 minutes warns; the new five-year default does not", () => {
  assert.doesNotMatch(rainTimeWords(60), /long wait/, "five years is minutes");
  assert.match(rainTimeWords(360), /about 84 min to download.*That is a long wait: pick fewer years/, "30 years is the 84 minutes of pass 4");
});
