// The rain source list: the words for each state, the default span by era, the GPCC offer in the catalog, and what Choose
// writes into the data panel's selection. No host: the host's answer is a fixture shaped like its JSON.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  defaultRainSpan, erasOf, fitWords, headlineFor, rainSpanWords, rainYear, rowFor, rowsFor,
  gridWarningFor, plainLicense, plainRainText, type RainAssessment, type RainGrid, type RainSourceInfo, type RainSourcesReport,
} from "../src/datastep/rainsources";
import { readSpan } from "../src/datastep/RainSourceList";
import { CATALOG, defaultSelection, offersFor, setRainSource, setYears, toggleOffer } from "../src/datastep/logic";
import { approvedFor, isRainId, wantFor } from "../src/datastep/landlogic";
import { failureCard } from "../src/newplace/logic";
import { PENAGUILA } from "../dev/app-harness/datastep-fixtures";

const info = (o: Partial<RainSourceInfo>): RainSourceInfo => ({
  id: "x", name: "X", by: "", kind: "gridded", firstYear: 1981, lastYear: null, yearsToVerify: false, step: "monthly", resolution: "5 km",
  units: "mm per month", license: "Open", licenseUrl: "https://example.org", licenseToVerify: false, citation: "no citation recorded", access: "open",
  accessNote: "", host: "", built: true, notes: "", ...o,
});
const a = (o: Partial<RainAssessment> & { info: RainSourceInfo }): RainAssessment => ({
  fit: { kind: "whole" }, accessState: "ready", accessWords: "ready", message: "Covers all of it.", bytes: [3_000_000, 4_000_000], usableNow: true, grid: null, ...o,
});

const report = (from: number, to: number, sources: RainAssessment[], defaultSource: string | null, message: string | null = null): RainSourcesReport =>
  ({ defaultFrom: 2016, defaultTo: 2020, from, to, sources, defaultSource, message });

test("the default span follows the era; a modern model gets 2016 to 2020", () => {
  assert.deepEqual(defaultRainSpan(undefined), [2016, 2020]);
  assert.deepEqual(defaultRainSpan([]), [2016, 2020]);
  assert.deepEqual(defaultRainSpan([[-1500, -1400]]), [-1500, -1400]);
  assert.deepEqual(defaultRainSpan([[1930, 1930], [1880, 1880]]), [1880, 1930]);
});

test("years before the common era are written BCE", () => {
  assert.equal(rainYear(-1500), "1500 BCE");
  assert.equal(rainSpanWords(-1500, -1400), "1500 BCE to 1400 BCE");
  assert.equal(rainSpanWords(1935, 1935), "1935");
});

test("a model's eras make the span: today and no era are modern", () => {
  const w = (era: number | null, set: Record<string, number | null> = {}, eraSet: string | null = null) =>
    ({ name: null, era, eraLabel: null, eraSet, eraSets: eraSet ? { [eraSet]: set } : {}, groups: {}, uses: [], erasMixed: false, place: null, layers: [] }) as never;
  assert.equal(erasOf(null), undefined);
  assert.equal(erasOf(w(null), 2026), undefined);
  assert.equal(erasOf(w(2026), 2026), undefined);
  assert.deepEqual(erasOf(w(1935), 2026), [[1935, 1935]]);
  assert.deepEqual(erasOf(w(1935, { height: 1900, water: 1935 }, "Dust Bowl"), 2026), [[1900, 1900], [1935, 1935], [1935, 1935]]);
});

test("each fit has its own words", () => {
  const s = { from: 1850, to: 1900 };
  assert.equal(fitWords({ kind: "whole" }, s), "All of 1850 to 1900");
  assert.equal(fitWords({ kind: "part", from: 1891, to: 1900 }, s), "Only 1891 to 1900 of the 1850 to 1900");
  assert.equal(fitWords({ kind: "outside-place" }, s), "Not available for this place");
  assert.equal(fitWords({ kind: "outside-era" }, s), "Has none of these years");
});

test("a row is selectable only when it is ready and covers some of the span; a part row says which years", () => {
  const span = { from: 1850, to: 1900 };
  const gpcc = rowFor(a({ info: info({ id: "gpcc", name: "GPCC", licenseToVerify: true }), fit: { kind: "part", from: 1891, to: 1900 }, bytes: [30_486_980, 36_000_000] }), span);
  assert.equal(gpcc.selectable, true);
  assert.deepEqual(gpcc.useYears, { from: 1891, to: 1900 });
  assert.equal(gpcc.tone, "part");
  assert.equal(gpcc.toVerify, true);
  assert.match(gpcc.size ?? "", /about 30 MB to 36 MB/);
  const eobs = rowFor(a({ info: info({ id: "eobs", name: "E-OBS", built: false }), accessState: "not-built", accessWords: "not built yet", usableNow: false }), { from: 1991, to: 2020 });
  assert.equal(eobs.selectable, false);
  assert.equal(eobs.access, "Not in Logos yet");
  assert.equal(eobs.tone, "ok");
  const era5 = rowFor(a({ info: info({ id: "era5", name: "ERA5", built: false, access: "account-and-token", accessNote: "Needs your own free account" }), accessState: "needs-account", usableNow: false, bytes: null }), span);
  assert.equal(era5.access, "Needs your account");
  assert.equal(era5.size, null);
  assert.match(era5.note, /Needs your own free account/);
  const out = rowFor(a({ info: info({ id: "prism" }), fit: { kind: "outside-place" }, usableNow: false, bytes: null }), span);
  assert.equal(out.tone, "no");
  assert.equal(out.size, null);
  assert.equal(out.useYears, null);
  assert.equal(out.selectable, false);
});

test("a span no built source covers is said plainly, with no default, and the unbuilt sources are not listed", () => {
  const chelsa = a({ info: info({ id: "chelsa-trace21k", name: "CHELSA-TraCE21k", built: false, step: "century" }), accessState: "not-built", usableNow: false, bytes: null });
  const chirps = a({ info: info({ id: "chirps3" }), fit: { kind: "outside-era" }, usableNow: false });
  const msg = "No rain source Logos can fetch today covers 1500 BCE to 1400 BCE for this place, so the model gets no rain series rather than made-up numbers.";
  const r = report(-1500, -1400, [chelsa, chirps], null, msg);
  const h = headlineFor(r);
  assert.equal(h.tone, "no");
  assert.equal(h.text, msg);
  const rows = rowsFor(r);
  assert.deepEqual(rows.map((x) => x.selectable), [false]);
  assert.equal(rows[0].title, chirps.info.name);
  assert.ok(rows.every((x) => x.access !== "Not in Logos yet"));
});

test("the headline names the source that covers all of it, or says only part can be had", () => {
  const whole = report(1991, 2020, [a({ info: info({ id: "chirps3", name: "CHIRPS v3.0" }) })], "chirps3");
  assert.deepEqual(headlineFor(whole), { text: "Rain for 1991 to 2020: CHIRPS v3.0 covers all of it.", tone: "ok" });
  const part = report(1850, 1900, [a({ info: info({ id: "gpcc" }), fit: { kind: "part", from: 1891, to: 1900 } })], "gpcc", "GPCC covers part of it: 1891 to 1900.");
  const h = headlineFor(part);
  assert.equal(h.tone, "part");
  assert.match(h.text, /covers part of it/);
});

test("the two year boxes read whole years, negative for BCE, either order", () => {
  assert.deepEqual(readSpan("1991", "2020"), { from: 1991, to: 2020 });
  assert.deepEqual(readSpan(" 2020 ", "1991"), { from: 1991, to: 2020 });
  assert.deepEqual(readSpan("-1500", "-1400"), { from: -1500, to: -1400 });
  assert.equal(readSpan("19x1", "2020"), null);
  assert.equal(readSpan("", "2020"), null);
  assert.equal(readSpan("1991", "2999"), null);
});

// ---- the catalog's GPCC offer and the selection ------------------------------------------------------------------------------

test("GPCC is a ready rain source in the catalog with its license marked to verify, and shares CHIRPS's radio group", () => {
  const g = CATALOG.sources.find((s) => s.id === "gpcc")!;
  assert.equal(g.status, "ready");
  assert.equal(g.exclusiveGroup, "rain");
  assert.equal(g.from, 1891);
  assert.match(g.license, /to verify/);
  assert.match(g.licenseFull, /legal notice/);
  assert.match(g.credit, /^Ziese, Markus \(2025\): GPCC Precipitation Analysis Monthly Version 2025 at DOI: 10\.5676\/DWD_GPCC\/MONTHLY_V2025_100/);
  assert.equal(g.preselected, false);
  assert.equal(isRainId("gpcc"), true);
  assert.equal(isRainId("glo30"), false);
});

test("the default rain years are 2016 to 2020, not the source's whole span; an era gives its own", () => {
  const offers = offersFor(PENAGUILA, "live");
  const modern = defaultSelection("eras", { state: null, offers, today: 2026 });
  assert.deepEqual(modern.years, { from: 2016, to: 2020 });
  assert.equal(modern.rainSource, "chirps3");
  // A 1930s model: CHIRPS has nothing before 1981, so GPCC (from 1891) is the default, with the era's own years.
  const era = defaultSelection("eras", { state: null, offers, today: 2026, eras: [[1930, 1940]] });
  assert.equal(era.rainSource, "gpcc");
  assert.deepEqual(era.years, { from: 1930, to: 1940 });
  assert.equal(era.ticked.gpcc, true);
  // 1500 BCE: no source this build fetches has those years. Rain is not ticked, and the years stay the era's.
  const old = defaultSelection("eras", { state: null, offers, today: 2026, eras: [[-1500, -1400]] });
  assert.deepEqual(old.years, { from: -1500, to: -1400 });
  assert.notEqual(old.ticked.chirps3, true);
  assert.notEqual(old.ticked.gpcc, true);
  assert.notEqual(old.ticked.chirps2, true);
});

test("choosing GPCC for 1850 to 1900 ticks it with the years it covers, and the press asks the host for it", () => {
  const offers = offersFor(PENAGUILA, "live");
  const base = defaultSelection("eras", { state: null, offers, today: 2026 });
  let s = toggleOffer(base, "gpcc", offers, true);
  s = setRainSource(s, "gpcc", offers);
  s = setYears(s, offers, { from: 1891, to: 1900 }).sel;
  assert.equal(s.rainSource, "gpcc");
  assert.equal(s.ticked.gpcc, true);
  assert.equal(s.ticked.chirps3, false);
  assert.deepEqual(s.years, { from: 1891, to: 1900 });
  const item = { id: "gpcc", years: s.years } as never;
  assert.deepEqual(wantFor([item]).rain, { source: "gpcc", from: 1891, to: 1900 });
  assert.deepEqual(approvedFor([item]), ["gpcc"]);
});

test("a GPCC failure is worded as GPCC, not CHIRPS", () => {
  const c = failureCard({ id: "gpcc", title: "GPCC" }, { reason: "the server did not answer", unit: "months", done: 12, total: 60 });
  assert.match(c.text, /^GPCC rain: the server did not answer/);
  assert.match(failureCard({ id: "chirps2", title: "x" }, { reason: "r" }).text, /^CHIRPS v2 rain: r/);
});

// ---- the grid: honest words, and a larger box on one click ---------------------------------------------------------------------

const parisGpcc: RainGrid = {
  cellDegrees: 1, cellKm: [73, 111], cells: [1, 1], small: true, minUsefulBoxKm: [218.9, 222],
  words: "One value for the whole place: the place is inside one 1 degree cell (about 73 by 111 km), so every patch gets the same rain.",
  suggestedBox: { west: 0.85, east: 3.85, south: 47.9, north: 49.9 },
};

test("a Paris-sized box is one GPCC cell: the warning says so, names the larger box, and the row carries the grid words", () => {
  const w = gridWarningFor("GPCC", parisGpcc)!;
  assert.match(w.text, /^GPCC has 1 degree cells, about 73 by 111 km here, so this box holds one cell and the model gets one value of rain for the whole place\./);
  assert.match(w.text, /A box of at least 3 x 2 degrees gives about 6 cells of rain\. You can keep the small box\./);
  assert.deepEqual(w.box, parisGpcc.suggestedBox);
  const row = rowFor(a({ info: info({ id: "gpcc", name: "GPCC Precipitation Analysis Monthly, version 2025" }), grid: parisGpcc }), { from: 1991, to: 2020 });
  assert.match(row.gridWords ?? "", /^One value for the whole place/);
  assert.match(row.gridWarning?.text ?? "", /^GPCC Precipitation Analysis Monthly has 1 degree cells/);
  assert.equal(row.selectable, true, "a small box is warned about, never blocked");
});

test("a regional box has no warning, and a source with no grid has none either", () => {
  const basin: RainGrid = { ...parisGpcc, cells: [3, 2], small: false, suggestedBox: null, words: "About 3 x 2 cells of 1 degree (about 73 by 111 km each), averaged into one rain series for the whole place; every patch gets that series. Nothing is interpolated." };
  assert.equal(gridWarningFor("GPCC", basin), null);
  assert.equal(gridWarningFor("GHCN-Daily", null), null);
  assert.match(rowFor(a({ info: info({}), grid: basin }), { from: 1991, to: 2020 }).gridWords ?? "", /Nothing is interpolated/);
});

test("with no suggested box the warning gives the size in km", () => {
  const w = gridWarningFor("X", { ...parisGpcc, suggestedBox: null })!;
  assert.match(w.text, /at least 219 by 222 km/);
  assert.equal(w.box, null);
});

test("developer notes are not shown to a person choosing rain", () => {
  assert.equal(plainRainText("Years are approximate (to verify). The Europe box is from memory, to verify."), "Years are approximate.");
  assert.equal(plainRainText("about 1 degree (to verify)"), "about 1 degree");
  assert.match(plainLicense("Not read: to verify"), /Not confirmed yet/);
  assert.equal(plainLicense("Free, with credit"), "Free, with credit");
});
