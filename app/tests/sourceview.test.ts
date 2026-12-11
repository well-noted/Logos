// The Source view's arithmetic: spans, the folder's files, the groups, the rain coverage words, the window, the terms, the press.
import { test } from "node:test";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { LATER, NOT_CHECKED, defaultSelection, offersFor, pressFor, setRainSource, toggleOffer } from "../src/datastep/logic";
import {
  ALWAYS_LABEL, ALWAYS_TIP, NEEDS_INTERNET, NO_CITATION, preTickFor, setAlways, OFFLINE_TITLE, authorizationsFor, availableBlocks, axisLabels, folderRows, layersPhrase, offerSpan, offlineBanner,
  pressEvent, pressUi, quietRows, rainCoverage, removeAdded, requestFromPress, sourceViewModel, spanFits, termsFor, windowAfterKey, windowFor,
} from "../src/datastep/sourceviewlogic";
import { defaultAxis } from "../src/datastep/logic";
import { DUSTBOWL_WORLD, FETCHED_WORLD, PENAGUILA } from "../dev/app-harness/datastep-fixtures";
import type { PendingFile } from "../src/datastep/types";

const T = 2026;
const live = offersFor(PENAGUILA, "live");
const byId = (id: string, list = live) => list.find((o) => o.id === id)!;
const none = (offers = live, state = null as typeof DUSTBOWL_WORLD | null) => defaultSelection("sources", { state, offers, today: T });

// ---- spans on the shared axis ----

test("a series fills its years; an edition ticks its first and last year", () => {
  const rain = offerSpan(byId("chirps3"), T);
  assert.deepEqual(rain.fill, [1981, 2025]);
  assert.equal(rain.words, "yearly, 1981 to 2025");
  const dem = offerSpan(byId("glo30"), T);
  assert.deepEqual(dem.ticks, [2011, 2015]);
  assert.equal(dem.fill, null);
  assert.equal(dem.words, "acquired 2011 to 2015");
  assert.equal(offerSpan({ shape: "edition", from: 2020, to: 2020, cadence: null }, T).words, "edition 2020");
  assert.equal(offerSpan({ shape: "static", from: null, to: null, cadence: null }, T).words, "shown as it is, with no year");
});

test("a span is drawn only when the axis reaches it", () => {
  const axis = defaultAxis(1900, T);
  assert.equal(spanFits(offerSpan(byId("chirps3"), T), axis), true);
  assert.equal(spanFits({ fill: [-10000, 2020], ticks: [], words: "" }, axis), false);
  assert.equal(spanFits({ fill: null, ticks: [], words: "" }, axis), false);
});

test("the axis names a few round years, never crowded, and ends with Today", () => {
  const labels = axisLabels(defaultAxis(1900, T), T);
  assert.deepEqual(labels.map((l) => l.text), ["1900", "1950", "2000", "Today"]);
  for (let i = 1; i < labels.length; i++) assert.ok(labels[i].fraction - labels[i - 1].fraction >= 0.085);
  const deep = axisLabels(defaultAxis(-1000, T), T);
  assert.equal(deep[0].text, "1001 BC");
  assert.equal(deep[deep.length - 1].text, "Today");
  for (let i = 1; i < deep.length; i++) assert.ok(deep[i].fraction > deep[i - 1].fraction);
});

// ---- the folder ----

test("layers are listed in a few words", () => {
  assert.equal(layersPhrase(["wind"]), "1 layer: wind");
  assert.equal(layersPhrase(["a", "b", "c"]), "3 layers: a, b and c");
  assert.equal(layersPhrase(["a", "b", "c", "d", "e"]), "5 layers: a, b, c and 2 more");
});

test("the Dust Bowl folder shows one row per data file with its dictionary's source and license, and its years", () => {
  const rows = folderRows(DUSTBOWL_WORLD, T);
  assert.equal(rows.length, 5);
  const patches = rows.find((r) => r.file === "morton-patches.csv")!;
  assert.match(patches.layersText, /^19 layers: relief, section and quarter, and 16 more$|^19 layers: relief, section, quarter and 16 more$/);
  assert.match(patches.source, /Public Land Survey System|Elevation from the USGS/);
  assert.equal(patches.license, "Public domain");
  assert.deepEqual(patches.span.nodes!.map((n) => [n.year, n.kind, n.held]), [[1935, "folder", true]]);
  assert.equal(patches.span.words, "held for 1935");
  const census = rows.find((r) => r.file === "morton-county-census.csv")!;
  assert.deepEqual(census.span.fill, [1930, 1940]);
  assert.equal(census.span.words, "1930–1940");
  const rainDays = rows.find((r) => r.file === "rain-days.csv")!;
  assert.deepEqual(rainDays.span.fill, [1900, 1939]);
  const wind17 = rows.find((r) => r.file === "morton-wind-months.csv")!;
  assert.deepEqual(wind17.span.nodes!.map((n) => n.year), [2017]);
});

test("a file with no recorded source says so; nothing is invented", () => {
  const world = { ...DUSTBOWL_WORLD, layers: [{ ...DUSTBOWL_WORLD.layers[0], source: null, license: null }] };
  const [r] = folderRows(world, T);
  assert.equal(r.source, NO_CITATION);
  assert.equal(r.hasSource, false);
  assert.equal(r.license, "License not recorded");
  assert.equal(r.hasLicense, false);
});

test("a fetched world's folder lists what Build fetched, with its credit", () => {
  const rows = folderRows(FETCHED_WORLD, T);
  assert.deepEqual(rows.map((r) => r.file), ["elevation/elevation.tif", "rain/rain-1981-2025.csv"]);
  assert.match(rows[0].source, /Copernicus/);
  assert.deepEqual(rows[1].span.fill, [1981, 2025]);
});

// ---- the groups ----

const ctx = (sel = none(), state = null as typeof DUSTBOWL_WORLD | null, offers = live, mode: "live" | "cut2" | "cut3" | "offline" = "live") => ({ sel, area: PENAGUILA, state, today: T, mode, offers });

test("Available holds elevation and the two rain choices, rain together as one radio group; nothing is ticked", () => {
  const blocks = availableBlocks(live, ctx());
  assert.deepEqual(blocks.map((b) => b.kind), ["single", "rain", "single", "single"]);
  assert.deepEqual(blocks.slice(2).map((b) => b.rows[0].id), ["osm-roads", "osm-lakes"]);
  assert.deepEqual(blocks[1].rows.map((r) => r.id), ["chirps3", "chirps2", "gpcc"]);
  assert.ok(blocks.flatMap((b) => b.rows).every((r) => !r.ticked && r.grayedWords === null));
  assert.equal(blocks[0].rows[0].size.text, "~3–4 MB");
  assert.match(blocks[0].rows[0].size.note ?? "", /^This area touches 1 tile of 1 degree \(a whole tile is about 33 to 44 MB\), but Logos downloads only the part inside your area, so it is ~3–4 MB\./);
  const v2 = blocks[1].rows[1];
  assert.equal(v2.size.text, "size unknown");
  assert.match(v2.endNote ?? "", /Production of CHIRPS v2 ends after December 2026/);
  assert.ok(blocks[1].rows.every((r) => r.gets === "Each year of the run, every patch's rain total for that year."));
});

test("rain choice: v3 preselected, ticking v2 clears v3 like a radio button", () => {
  let sel = toggleOffer(none(), "chirps3", live);
  assert.equal(sel.ticked.chirps3, true);
  sel = toggleOffer(sel, "chirps2", live);
  assert.equal(sel.ticked.chirps3, false);
  assert.equal(sel.ticked.chirps2, true);
  assert.equal(sel.rainSource, "chirps2");
  assert.deepEqual(sel.years, { from: 2016, to: 2024 });
  const rows = availableBlocks(live, ctx(sel))[1].rows;
  assert.deepEqual(rows.map((r) => r.ticked), [false, true, false]);
});

test("a source already in the folder leaves Available; the other rain version stays", () => {
  const blocks = availableBlocks(live, ctx(none(), FETCHED_WORLD));
  assert.deepEqual(blocks.flatMap((b) => b.rows.map((r) => r.id)), ["chirps2", "gpcc", "osm-roads", "osm-lakes"]);
});

test("Cut 2 keeps rain in its place, grayed with the later words; Cut 3 grays everything", () => {
  const cut2 = offersFor(PENAGUILA, "cut2");
  const b2 = availableBlocks(cut2, ctx(none(cut2), null, cut2, "cut2"));
  assert.equal(b2[0].rows[0].grayedWords, null);
  assert.ok(b2.find((b) => b.kind === "rain")!.rows.every((r) => r.grayedWords === LATER));
  const cut3 = offersFor(PENAGUILA, "cut3");
  const b3 = availableBlocks(cut3, ctx(none(cut3), null, cut3, "cut3"));
  assert.ok(b3.flatMap((b) => b.rows).every((r) => r.grayedWords === LATER));
  // The later group does not list them twice.
  const q = quietRows(cut3, defaultAxis(1900, T), { today: T });
  assert.ok(!q.later.some((r) => r.id === "glo30" || r.id === "chirps3"));
});

test("not yet checked, later and unavailable rows keep their own words", () => {
  const q = quietRows(live, defaultAxis(1900, T), { today: T });
  assert.deepEqual(q.unchecked.map((r) => [r.id, r.words]), [["gwa", NOT_CHECKED]]);
  assert.ok(q.later.every((r) => r.words === LATER));
  assert.ok(q.later.some((r) => r.id === "worldcover"));
  const worldcover = q.later.find((r) => r.id === "worldcover")!;
  assert.ok(worldcover.span, "WorldCover's editions fall inside the axis");
  assert.equal(q.later.find((r) => r.id === "hyde")!.span, null, "HYDE reaches before the axis, so it is not drawn");
});

// ---- rain beyond a version's coverage ----

test("no coverage words where every rain version covers the area, or no area is known", () => {
  assert.equal(rainCoverage(PENAGUILA, live), null);
  assert.equal(rainCoverage(null, live), null);
});

test("v2 north of 50 degrees: D4's words, and v3 to use", () => {
  const area = { west: 10, south: 55, east: 11, north: 56 };
  const offers = offersFor(area, "live");
  const c = rainCoverage(area, offers)!;
  assert.equal(c.text, "CHIRPS v2 has no rain here. CHIRPS v2 covers 50° north to 50° south. This area is at 55.5° N. CHIRPS v3 covers 60° north to 60° south.");
  assert.equal(c.useId, "chirps3");
  assert.equal(c.useLabel, "Use v3");
});

test("a box that crosses 50 degrees north: part has no v2 rain", () => {
  const area = { west: 10, south: 48, east: 11, north: 52 };
  const c = rainCoverage(area, offersFor(area, "live"))!;
  assert.equal(c.text, "Part of this area (north of 50° N) has no v2 rain. Use v3, or choose a smaller area.");
  assert.equal(c.useId, "chirps3");
});

test("beyond 60 degrees neither version covers it, and the way out is to add a rain file", () => {
  const area = { west: 10, south: 64, east: 11, north: 65 };
  const c = rainCoverage(area, offersFor(area, "live"))!;
  assert.equal(c.text, "Neither version of CHIRPS covers this area (it stops at 60°). GPCC does, at 1.0° (about 100 km); or you can add your own rain file.");
  assert.equal(c.useId, "gpcc", "GPCC covers it, so it is the way out; a file is the other");
});

// ---- the window of years ----

test("the window is off until a series is ticked or held, and says why", () => {
  const w = windowFor({ offers: live, selection: none(), state: null, today: T });
  assert.equal(w.enabled, false);
  assert.equal(w.disabledWords, "Tick a series to set its years");
  assert.equal(w.helper, "Only series (rain) have years to run through.");
  const folder = windowFor({ offers: live, selection: none(), state: DUSTBOWL_WORLD, today: T });
  assert.equal(folder.enabled, false);
  assert.match(folder.helper, /^The folder's own series run as the model's code says/);
});

test("ticking rain wakes the window and shows the overlap with the series", () => {
  const sel = toggleOffer(none(), "chirps3", live);
  const w = windowFor({ offers: live, selection: sel, state: null, today: T });
  assert.equal(w.enabled, true);
  assert.deepEqual([w.from, w.to], [2016, 2025]);
  assert.equal(w.coverage, "CHIRPS v3 covers 1981–2025");
  assert.equal(w.overlap, "Rain covers 2016–2025.");
  const narrower = windowFor({ offers: live, selection: { ...sel, years: { from: 1990, to: 2010 } }, state: null, today: T });
  assert.equal(narrower.overlap, "Rain covers 1990–2010.");
  const outside = windowFor({ offers: live, selection: { ...sel, years: { from: 1900, to: 1950 } }, state: null, today: T });
  assert.match(outside.overlap ?? "", /^CHIRPS v3 has no years inside 1900–1950/);
});

test("a held rain series keeps the window live with nothing ticked", () => {
  const w = windowFor({ offers: live, selection: none(), state: FETCHED_WORLD, today: T });
  assert.equal(w.enabled, true);
});

test("keys on a thumb: a year, ten with Shift, the ends with Home and End; held inside the series", () => {
  const b = { min: 1981, max: 2025 };
  assert.equal(windowAfterKey(2000, { key: "ArrowRight" }, b), 2001);
  assert.equal(windowAfterKey(2000, { key: "ArrowLeft", shift: true }, b), 1990);
  assert.equal(windowAfterKey(2024, { key: "ArrowRight", shift: true }, b), 2025);
  assert.equal(windowAfterKey(1985, { key: "Home" }, b), 1981);
  assert.equal(windowAfterKey(1985, { key: "End" }, b), 2025);
  assert.equal(windowAfterKey(1985, { key: "a" }, b), null);
});

// ---- the terms ----

test("the terms sheet lists what is ticked, with each license in full and its credit", () => {
  let sel = toggleOffer(none(), "glo30", live);
  sel = toggleOffer(sel, "chirps3", live);
  const t = termsFor({ offers: live, selection: sel, state: null, host: "picker" });
  assert.equal(t.none, false);
  assert.deepEqual(t.entries.map((e) => e.id), ["glo30", "chirps3"]);
  assert.match(t.entries[1].licenseFull, /Creative Commons Attribution 4\.0/);
  assert.match(t.entries[1].credit, /10\.15780\/G2JQ0P/);
  assert.match(t.outro, /Logos itself uploads nothing/);
});

test("with nothing ticked the sheet lists every source Logos can get here, so the terms can be read first", () => {
  const t = termsFor({ offers: live, selection: none(), state: null, host: "land" });
  assert.equal(t.none, true);
  assert.deepEqual(t.entries.map((e) => e.id), ["glo30", "chirps3", "chirps2", "gpcc", "osm-roads", "osm-lakes"]);
});

test("one source's terms; v2's end note rides along", () => {
  const t = termsFor({ offers: live, selection: none(), state: null, host: "land", only: "chirps2" });
  assert.deepEqual(t.entries.map((e) => e.id), ["chirps2"]);
  assert.match(t.entries[0].endNote ?? "", /ends after December 2026/);
});

test("in the picker a file you added is listed with the license and source you gave", () => {
  const f: PendingFile = { name: "gauge.csv", kind: "rain", variable: "rain-gauge", era: 1985, short: "gauge 1985", source: "Our school's rain gauge", license: "Mine, share freely", attested: true };
  const t = termsFor({ offers: live, selection: { ...none(), added: [f] }, state: null, host: "picker" });
  assert.deepEqual(t.entries.map((e) => [e.id, e.added]), [["file:gauge.csv", true]]);
  assert.equal(t.entries[0].license, "Mine, share freely");
  assert.equal(removeAdded({ ...none(), added: [f] }, "gauge.csv").added.length, 0);
  // On the Landscape tab the file is already in the folder; the pending list is not the terms.
  assert.equal(termsFor({ offers: live, selection: { ...none(), added: [f] }, state: null, host: "land" }).entries.length, 6);
});

// ---- the press, in every state ----

const press = (sel = none(), over: Partial<Parameters<typeof pressFor>[0]> = {}) => pressFor({ view: "sources", host: "land", selection: sel, offers: live, state: null, area: PENAGUILA, today: T, ...over });

test("land: nothing ticked is a disabled Get 0 sources with the words to tick one", () => {
  const ui = pressUi(press(), "land");
  assert.deepEqual(ui.get, { label: "Get 0 sources", enabled: false, grayed: false, tooltip: null });
  assert.equal(ui.note, "Tick a source to get it");
  assert.equal(ui.next, null);
});

test("land: ticked sources make one Get press with its size", () => {
  let sel = toggleOffer(none(), "glo30", live);
  sel = toggleOffer(sel, "chirps3", live);
  const p = press(sel);
  const ui = pressUi(p, "land");
  assert.equal(ui.get?.enabled, true);
  assert.match(ui.get!.label, /^Get 2 sources \(~\d+–\d+ MB\)$|^Get 2 sources \(\d/);
  assert.match(ui.line ?? "", /^One press is your OK to download from Copernicus DEM GLO-30 and CHIRPS v3/);
  assert.equal(p.totals.count, 2);
});

test("land: everything already in the folder shows no button, only 'Nothing new ticked.'", () => {
  const both = offersFor(PENAGUILA, "live");
  const rainHeld = { ...FETCHED_WORLD, layers: FETCHED_WORLD.layers };
  const ui = pressUi(press(none(), { state: rainHeld, offers: both.filter((o) => o.id !== "chirps2") }), "land");
  assert.equal(ui.get, null);
  assert.equal(ui.line, "Nothing new ticked.");
});

test("land: Cut 3 is a grayed Get with the later words, never a button", () => {
  const cut3 = offersFor(PENAGUILA, "cut3");
  const ui = pressUi(press(none(cut3), { offers: cut3, mode: "cut3" }), "land");
  assert.deepEqual(ui.get, { label: "Get sources", enabled: false, grayed: true, tooltip: LATER });
  assert.match(ui.line ?? "", /^Getting data: Coming soon\. The model keeps what its folder holds\./);
  const picker = pressUi(press(none(cut3), { offers: cut3, mode: "cut3", host: "picker" }), "picker");
  assert.match(picker.line ?? "", /Build makes a flat world, labeled “Flat: no land data yet”\./);
  assert.equal(picker.next?.label, "Next: Build");
});

test("land: offline is a disabled Get that says it needs the internet; the banner carries D4's words", () => {
  const off = offersFor(PENAGUILA, "offline");
  const ui = pressUi(press(none(off), { offers: off, mode: "offline" }), "land");
  assert.deepEqual(ui.get, { label: "Get sources", enabled: false, grayed: false, tooltip: NEEDS_INTERNET });
  assert.equal(ui.offline, true);
  assert.equal(OFFLINE_TITLE, "You're offline.");
  assert.equal(offlineBanner("2026-12-01"), "The list below is from the catalog as of 2026-12-01, not checked live. Get is off until you're back online. Layers already in your model's folder are still available.");
  const picker = pressUi(press(none(off), { offers: off, mode: "offline", host: "picker" }), "picker");
  assert.equal(picker.next?.label, "Next: Build");
  assert.equal(picker.line, "You can still build a flat world now and add data later from the Landscape tab.");
});

test("picker: Next: Build always, and what Build will get; nothing is fetched before it", () => {
  const sel = toggleOffer(none(), "glo30", live);
  const ui = pressUi(press(sel, { host: "picker" }), "picker");
  assert.equal(ui.get, null);
  assert.equal(ui.next?.label, "Next: Build");
  assert.match(ui.line ?? "", /^At Build, Logos will get: height of the land \(Copernicus DEM GLO-30, ~3–4 MB\)\. Nothing is downloaded before you press Build in the next step\.$/);
  const empty = pressUi(press(none(), { host: "picker" }), "picker");
  assert.match(empty.line ?? "", /^Nothing ticked: Build will make a flat world/);
  assert.equal(empty.note, "Tick a source to get it");
});

test("the Get press hands the host one authorization per source and a request like Build's", () => {
  let sel = toggleOffer(none(), "glo30", live);
  sel = toggleOffer(sel, "chirps3", live);
  const p = press(sel);
  const auth = authorizationsFor(p);
  assert.deepEqual(auth.map((a) => a.id), ["glo30", "chirps3"]);
  assert.deepEqual(auth[1].years, { from: 2016, to: 2025 });
  assert.match(auth[0].credit, /Copernicus WorldDEM-30/);
  const e = pressEvent({ kind: "get", host: "land", press: p, selection: sel, offers: live, mode: "live", area: PENAGUILA });
  assert.equal(e.kind, "get");
  assert.equal(e.plan, null);
  assert.deepEqual(e.request.fetch.map((f) => f.id), ["glo30", "chirps3"]);
  assert.equal(e.request.rainSource, "chirps3");
  assert.equal(e.request.view, "sources");
  assert.deepEqual(requestFromPress(p, sel), e.request);
});

test("the picker's Next carries Build's plan and sends no authorization yet", () => {
  const sel = toggleOffer(none(), "glo30", live);
  const p = press(sel, { host: "picker" });
  const e = pressEvent({ kind: "next", host: "picker", press: p, selection: sel, offers: live, mode: "live", area: PENAGUILA });
  assert.equal(e.kind, "next");
  assert.deepEqual(e.authorizations, []);
  assert.match(e.plan!.button, /^Build and get 1 source \(~3–4 MB\)$/);
  assert.deepEqual(e.request, e.plan!.request);
  const flat = pressEvent({ kind: "next", host: "picker", press: press(none(), { host: "picker" }), selection: none(), offers: live, mode: "live", area: PENAGUILA });
  assert.equal(flat.plan!.button, "Build a flat world");
});

// ---- the whole model ----

test("an existing folder starts with nothing ticked, shows its files and a disabled press", () => {
  const sel = defaultSelection("sources", { state: DUSTBOWL_WORLD, offers: live, today: T });
  assert.ok(Object.values(sel.ticked).every((v) => !v));
  const m = sourceViewModel({ host: "land", state: DUSTBOWL_WORLD, offers: live, selection: sel, area: null, today: T });
  assert.equal(m.folder.length, 5);
  assert.equal(m.folderCount, "5 files, from their dictionaries");
  assert.equal(m.tickedCount, 0);
  assert.equal(m.window.enabled, false);
  assert.equal(m.catalogLine, "Catalog as of 2026-11-24; not checked live");
  assert.equal(m.axis.start, 1900);
  assert.equal(m.ui.get?.enabled, false);
});

test("a new place has no folder group; a host that has a folder (an existing model's place, or a Build just done) shows it in either host", () => {
  const m = sourceViewModel({ host: "picker", state: null, offers: live, selection: none(), area: PENAGUILA, today: T });
  assert.equal(m.folder.length, 0);
  assert.equal(m.folderCount, null);
  assert.equal(m.excluded.length, 5);
  const p = sourceViewModel({ host: "picker", state: DUSTBOWL_WORLD, offers: live, selection: none(), area: null, today: T });
  assert.equal(p.folder.length, 5);
});

test("Deep time widens the axis before 1900 and the labels follow", () => {
  const shallow = sourceViewModel({ host: "land", state: null, offers: live, selection: none(), area: PENAGUILA, today: T });
  const deep = sourceViewModel({ host: "land", state: null, offers: live, selection: none(), area: PENAGUILA, today: T, deep: true });
  assert.equal(shallow.deep, false);
  assert.equal(deep.deep, true);
  assert.ok(deep.axis.start < shallow.axis.start);
});

test("choosing the other rain source moves the tick and the years with it", () => {
  let sel = toggleOffer(none(), "chirps3", live);
  sel = setRainSource(sel, "chirps2", live);
  const m = sourceViewModel({ host: "land", state: null, offers: live, selection: sel, area: PENAGUILA, today: T });
  assert.equal(m.window.to, 2024);
  assert.equal(m.window.coverage, "CHIRPS v2.0 covers 1981–2024");
});

// ---- "Always get eras I pick": a stored choice, never a download ----

test("the box keeps D2's words and says it only remembers", () => {
  assert.equal(ALWAYS_LABEL, "Always get eras I pick");
  assert.match(ALWAYS_TIP, /^Only remembers your choice\. Nothing downloads until you press Get\./);
  assert.equal(none().always, false, "off by default");
});

test("flipping the box changes only the selection: no request, no ticks", () => {
  const before = toggleOffer(none(), "glo30", live);
  const after = setAlways(before, true);
  assert.equal(after.always, true);
  assert.deepEqual(after.ticked, before.ticked);
  assert.deepEqual(after.added, before.added);
  const untouched = setAlways(none(), true);
  assert.ok(Object.values(untouched.ticked).every((v) => !v), "on its own it ticks nothing");
  const p = press(untouched);
  assert.equal(p.items.length, 0, "nothing would be fetched without a tick and a press");
  assert.equal(pressUi(p, "land").get?.enabled, false);
});

test("the box only pre-ticks what the user already pressed Get for, and only when on", () => {
  const off = none();
  assert.deepEqual(preTickFor(off, live, ["glo30"], null).ticked, off.ticked);
  const on = setAlways(none(), true);
  assert.deepEqual(preTickFor(on, live, [], null).ticked, on.ticked, "no earlier press: nothing ticked");
  const t = preTickFor(on, live, ["glo30", "chirps2"], null);
  assert.equal(t.ticked.glo30, true);
  assert.equal(t.ticked.chirps2, true);
  assert.equal(t.ticked.chirps3, false, "the rain choice stays one of the two");
  assert.equal(preTickFor(on, live, ["worldcover"], null).ticked.worldcover, undefined, "never a source that cannot be got");
  assert.equal(preTickFor(on, live, ["glo30"], FETCHED_WORLD).ticked.glo30, undefined, "not what the folder already holds");
});

test("onPress is called from the two press buttons only, never by the box or a tick", () => {
  const src = readFileSync(new URL("../src/datastep/SourceView.tsx", import.meta.url), "utf8");
  assert.equal((src.match(/props\.onPress\(/g) ?? []).length, 1, "one call site");
  assert.match(src, /const fire = \(kind: "get" \| "next"\) => props\.onPress\(/);
  const calls = [...src.matchAll(/fire\("(get|next)"\)/g)];
  assert.equal(calls.length, 2, "fire is called twice: Get and Next");
  for (const m of calls) assert.match(src.slice(Math.max(0, m.index! - 160), m.index!), /<button|onClick/);
  const box = src.split("\n").find((l) => l.includes("setAlways(sel"))!;
  assert.ok(box && !box.includes("fire(") && !box.includes("onPress"), "the box's handler only sets the selection");
});

// ---- nodes and the nearest-node rule, on the Source view's path ----

const withEra = (era: number) => ({ ...none(), era });

test("a source row draws its node: a ring when Logos can get it, filled when it is in the folder", () => {
  const rows = availableBlocks(live, ctx()).flatMap((b) => b.rows);
  const dem = rows.find((r) => r.id === "glo30")!;
  assert.deepEqual(dem.span.nodes!.map((n) => [n.year, n.kind, n.held]), [[2013, "catalog", false]]);
  assert.equal(dem.span.ticks.length, 0);
  assert.equal(dem.span.fillHeld, false);
  const held = folderRows(FETCHED_WORLD, T);
  assert.ok(held.every((r) => r.span.fill || r.span.nodes!.every((n) => n.held && n.kind === "folder")));
});

test("an era with no node uses the nearest and says so, with the distance, in NODE_WORDS", () => {
  const sel = withEra(1950);
  const dem = availableBlocks(live, ctx(sel)).flatMap((b) => b.rows).find((r) => r.id === "glo30")!;
  assert.deepEqual(dem.nodeLine, { line: "Using the data for 2011–15 (nearest available)", distance: "61 years from 1950", picked: false });
  const rain = availableBlocks(live, ctx(sel)).flatMap((b) => b.rows).find((r) => r.id === "chirps3")!;
  assert.equal(rain.nodeLine?.line, "Using the data for 1981–2025 (nearest available)");
  assert.equal(rain.nodeLine?.distance, "31 years from 1950");
});

test("an era inside a node needs no line; a choice already stored is honored and called yours", () => {
  const inside = availableBlocks(live, ctx(withEra(2000))).flatMap((b) => b.rows).find((r) => r.id === "chirps3")!;
  assert.equal(inside.nodeLine, null);
  const picked = { ...withEra(2000), standIns: { glo30: "offer:glo30" } };
  const dem = availableBlocks(live, ctx(picked)).flatMap((b) => b.rows).find((r) => r.id === "glo30")!;
  assert.equal(dem.nodeLine?.picked, true);
  assert.match(dem.nodeLine!.line, /\(your choice\)$/);
});

test("a source Logos cannot get has no node and no line; the model carries the era to the axis only away from Today", () => {
  const cut3 = offersFor(PENAGUILA, "cut3");
  const rows = availableBlocks(cut3, ctx(withEra(1950), null, cut3, "cut3")).flatMap((b) => b.rows);
  assert.ok(rows.every((r) => r.nodeLine === null && r.span.nodes!.length === 0));
  assert.equal(sourceViewModel({ host: "land", state: null, offers: live, selection: withEra(1950), area: PENAGUILA, today: T }).era, 1950);
  assert.equal(sourceViewModel({ host: "land", state: null, offers: live, selection: withEra(T), area: PENAGUILA, today: T }).era, null);
});

test("beside the press, each source being got says which data it uses at the carried era", () => {
  let sel = toggleOffer(withEra(1950), "glo30", live);
  sel = toggleOffer(sel, "chirps3", live);
  const m = sourceViewModel({ host: "land", state: null, offers: live, selection: sel, area: PENAGUILA, today: T });
  assert.deepEqual(m.nodeNotes, [
    "Height of the land: using the data for 2011–15 (nearest available), 61 years from 1950.",
    "Rain, year by year: using the data for 1981–2025 (nearest available), 31 years from 1950.",
  ]);
  const none2 = sourceViewModel({ host: "land", state: null, offers: live, selection: withEra(1950), area: PENAGUILA, today: T });
  assert.deepEqual(none2.nodeNotes, [], "nothing ticked, nothing to say");
});
