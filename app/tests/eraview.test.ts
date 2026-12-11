// The Era view's own logic (eraviewlogic.ts): the press as the Era view says it, rows by group for the three moments,
// stop labels, the When? row, typed years, the state words.
import { test } from "node:test";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { defaultSelection, offersFor, setStandIn, stopsFor, toggleOffer, axisFor, type Area } from "../src/datastep/logic";
import {
  ALWAYS_LABEL, ALWAYS_TIP, toggleAlways, applyTypedYear, catalogLine, eraLayout, eraPressFor, eraSlider, folderRowView, groupSummaryView, mixedForView, nodeChoiceText, offlineBanner, stopNodeKind,
  quickChips, rainCoverageWords, stopLabelPlaces, whenChoice,
} from "../src/datastep/eraviewlogic";
import type { DataSelection, Stop, WorldInfoWide } from "../src/datastep/types";
import { DUSTBOWL_WORLD, FETCHED_WORLD, PENAGUILA } from "../dev/app-harness/datastep-fixtures";

const T = 2026;
const MORTON: Area = { west: -102.05, south: 37.0, east: -101.55, north: 37.39 };
const penOffers = offersFor(PENAGUILA, "live");
const dustOffers = offersFor(MORTON, "live");
const DUST_SET2: WorldInfoWide = { ...DUSTBOWL_WORLD, eraSet: "land-1935-weather-2017" };
const at = (sel: DataSelection, era: number): DataSelection => ({ ...sel, era });
const wind = DUSTBOWL_WORLD.layers.find((l) => l.name === "wind")!;
const relief = DUSTBOWL_WORLD.layers.find((l) => l.name === "relief")!;
const census = DUSTBOWL_WORLD.layers.find((l) => l.name === "census")!;

// ---- the press ----

test("Dust Bowl with nothing new ticked: its data are in the folder, not 'nothing covers 1935'", () => {
  const sel = defaultSelection("eras", { state: DUSTBOWL_WORLD, offers: dustOffers, today: T });
  assert.equal(sel.era, 1935);
  const p = eraPressFor({ host: "land", selection: sel, offers: dustOffers, state: DUSTBOWL_WORLD, today: T });
  assert.equal(p.kind, "in-folder");
  assert.equal(p.label, null);
  assert.equal(p.line, "This era's data that the model uses are in the folder.");
  assert.equal(p.alsoHint, "Tick something under “Also for this area” to get it.");
});

test("Dust Bowl with rain ticked under Also: a live Get this era with the rain years", () => {
  const sel = toggleOffer(defaultSelection("eras", { state: DUSTBOWL_WORLD, offers: dustOffers, today: T }), "chirps3", dustOffers, true);
  const p = eraPressFor({ host: "land", selection: sel, offers: dustOffers, state: DUSTBOWL_WORLD, area: MORTON, today: T });
  assert.equal(p.kind, "get");
  assert.ok(p.enabled);
  assert.match(p.label!, /^Get this era \(~\d+–\d+ MB: rain 2016–2025\)$/);
  assert.equal(p.extra, null, "a series is never a stand-in: it has its own years");
});

test("a new place after Build: everything is in the folder, at Today and before it", () => {
  const sel = defaultSelection("eras", { state: FETCHED_WORLD, offers: penOffers, today: T });
  for (const era of [T, 1950]) {
    const p = eraPressFor({ host: "land", selection: at(sel, era), offers: penOffers, state: FETCHED_WORLD, today: T });
    assert.equal(p.kind, "in-folder");
    assert.equal(p.line, "This era's data are in the folder.");
    assert.equal(p.alsoHint, null);
  }
});

test("before 2011 with nothing ticked: elevation has a node (the nearest), so it asks for a tick, not 'nothing covers'", () => {
  const sel = { ...defaultSelection("eras", { state: null, offers: penOffers, today: T }), ticked: {}, era: 1950 };
  const p = eraPressFor({ host: "land", selection: sel, offers: penOffers, state: null, today: T });
  assert.equal(p.kind, "nothing-ticked");
  assert.equal(p.note, "Tick a layer to get it");
  assert.equal(p.line, null);
});

test("'nothing covers' only when no source has any node (Q19)", () => {
  const none = penOffers.filter((o) => o.status !== "ready");
  const sel = { ...defaultSelection("eras", { state: null, offers: none, today: T }), ticked: {}, era: 1950 };
  const p = eraPressFor({ host: "land", selection: sel, offers: none, state: null, today: T });
  assert.equal(p.kind, "nothing-covers");
  assert.equal(p.note, "Nothing Logos can get covers this area.");
});

test("a ticked layer away from its node says which data it uses beside the press, in both hosts (Q19)", () => {
  const sel = at(defaultSelection("eras", { state: null, offers: penOffers, today: T }), 1950);
  for (const host of ["picker", "land"] as const) {
    const p = eraPressFor({ host, selection: sel, offers: penOffers, state: null, area: PENAGUILA, today: T });
    assert.equal(p.kind, "get");
    assert.equal(p.extra, "Height of the land: using the data for 2011–15 (nearest available), 61 years from 1950.");
  }
  const inside = eraPressFor({ host: "picker", selection: at(sel, 2013), offers: penOffers, state: null, area: PENAGUILA, today: T });
  assert.equal(inside.extra, null, "2013 is inside GLO-30's years");
  const now = eraPressFor({ host: "picker", selection: at(sel, T), offers: penOffers, state: null, area: PENAGUILA, today: T });
  assert.equal(now.extra, "Height of the land: using the data for 2011–15 (nearest available), 11 years before today.");
  assert.match(now.line!, /^At Build, Logos will get: height of the land \(Copernicus DEM GLO-30, ~3–4 MB\) and rain, year by year, 2016–2020/);
  assert.equal(now.next, "Next: Build");
});

test("offline: the button is off with D4's 'Needs the internet'; the picker still offers a flat world", () => {
  const sel = defaultSelection("eras", { state: null, offers: penOffers, today: T });
  const land = eraPressFor({ host: "land", selection: sel, offers: penOffers, state: null, mode: "offline", today: T });
  assert.equal(land.kind, "offline");
  assert.equal(land.enabled, false);
  assert.equal(land.note, "Needs the internet");
  assert.equal(land.line, null);
  const pick = eraPressFor({ host: "picker", selection: sel, offers: penOffers, state: null, mode: "offline", today: T });
  assert.equal(pick.line, "You can still build a flat world now and add data later from the Landscape tab.");
  assert.equal(offlineBanner("2026-12-01").text, "The list below is from the catalog as of 2026-12-01, not checked live. Get is off until you're back online. Layers already in your model's folder are still available.");
});

test("every Get grayed (Cut 3): grayed, not a button, with the flat-world line in the picker", () => {
  const off3 = offersFor(PENAGUILA, "cut3");
  const sel = defaultSelection("eras", { state: null, offers: off3, today: T });
  const p = eraPressFor({ host: "picker", selection: sel, offers: off3, state: null, mode: "cut3", today: T });
  assert.equal(p.kind, "later");
  assert.ok(p.grayed);
  assert.match(p.line!, /Build makes a flat world, labeled “Flat: no land data yet”/);
});

// ---- rows ----

test("a new place: one slot per layer in its group, grayed sources beside them, US-only ones not available here", () => {
  const sel = defaultSelection("eras", { state: null, offers: penOffers, today: T });
  const L = eraLayout({ state: null, offers: penOffers, selection: sel, area: PENAGUILA, mode: "live", today: T });
  assert.equal(L.folderMode, false);
  assert.equal(L.also, null);
  assert.deepEqual(L.groups.map((g) => g.key), ["land", "water", "cover", "built", "weather", "soils"]);
  const land = L.groups[0].rows;
  assert.equal(land[0].type, "slot");
  const elev = land[0].type === "slot" ? land[0].v : null;
  assert.equal(elev!.offer.id, "glo30");
  assert.ok(elev!.ticked && elev!.tickable && !elev!.held);
  assert.equal(elev!.size, "~3–4 MB");
  assert.equal(elev!.bar.value, null);
  assert.equal(elev!.bar.caption, "No score recorded: a score once the data are in");
  const weather = L.groups.find((g) => g.key === "weather")!.rows;
  const rain = weather.find((r) => r.type === "slot");
  assert.ok(rain && rain.type === "slot" && rain.v.rain?.length === 3);
  assert.equal(rain.type === "slot" && rain.v.ribRight, "its own years; not the slider");
  assert.ok(weather.some((r) => r.type === "later" && r.offer.id === "gwa" && r.words === "Not checked by the Logos project"));
  assert.deepEqual(L.unavailable.map((u) => u.why), Array(6).fill("United States only"));
});

test("Cut 2: rain is one grayed row; elevation stays live", () => {
  const off2 = offersFor(PENAGUILA, "cut2");
  const sel = defaultSelection("eras", { state: null, offers: off2, today: T });
  const L = eraLayout({ state: null, offers: off2, selection: sel, area: PENAGUILA, mode: "cut2", today: T });
  const weather = L.groups.find((g) => g.key === "weather")!.rows;
  assert.equal(weather.filter((r) => r.type === "later" && r.offer.exclusiveGroup === "rain").length, 1);
  assert.ok(!weather.some((r) => r.type === "slot"));
  assert.equal(L.groups[0].rows[0].type, "slot");
});

test("a new place after Build: the slots are held, in the folder, with 'Scores for new data' under the empty bar", () => {
  const sel = defaultSelection("eras", { state: FETCHED_WORLD, offers: penOffers, today: T });
  const L = eraLayout({ state: FETCHED_WORLD, offers: penOffers, selection: sel, area: PENAGUILA, mode: "live", today: T });
  assert.equal(L.folderMode, false);
  const slots = L.groups.flatMap((g) => g.rows).filter((r) => r.type === "slot").map((r) => (r.type === "slot" ? r.v : null)!);
  // Roads and lakes are optional layers: not in the folder, and offered unticked.
  const optional = slots.filter((s) => s.offer.optional);
  assert.deepEqual(optional.map((s) => s.offer.id).sort(), ["osm-lakes", "osm-roads"]);
  assert.ok(optional.every((s) => !s.held && !s.ticked));
  const wanted = slots.filter((s) => !s.offer.optional);
  assert.equal(wanted.length, 2);
  for (const s of wanted) {
    assert.ok(s.held && !s.tickable);
    assert.equal(s.size, "in the folder");
    assert.equal(s.bar.caption, "Scores for new data: Coming soon");
  }
  assert.equal(slots.find((s) => s.offer.id === "chirps3")!.sizeNote, "data/rain/");
});

test("Dust Bowl: its own layers by group, soils as one row, the catalog under 'Also for this area'", () => {
  const sel = defaultSelection("eras", { state: DUSTBOWL_WORLD, offers: dustOffers, today: T });
  const L = eraLayout({ state: DUSTBOWL_WORLD, offers: dustOffers, selection: sel, area: MORTON, mode: "live", today: T });
  assert.ok(L.folderMode);
  assert.deepEqual(L.groups.map((g) => g.key), ["land", "records", "soils", "weather"]);
  const soils = L.groups.find((g) => g.key === "soils")!;
  assert.equal(soils.rows.length, 1);
  assert.equal(soils.rows[0].type, "summary");
  assert.equal(soils.count, "16 layers");
  assert.equal(L.groups.find((g) => g.key === "weather")!.count, "1 layer · era 1935 from the era set");
  assert.equal(L.also!.rows.length, 4, "the optional roads and lakes are in the catalog fold");
  assert.ok(L.also!.rows.every((r) => r.type === "slot" && !r.v.ticked));
  assert.ok(L.also!.laterNames.length > 5, "US historical listings are named in the fold (the county is in the US)");
  assert.equal(L.unavailable.length, 0);
});

test("soils summary: one recorded score for every used layer, and who is not used", () => {
  const soils = DUSTBOWL_WORLD.layers.filter((l) => l.group === "soils");
  const v = groupSummaryView("soils", soils, DUSTBOWL_WORLD, T);
  assert.equal(v.used, 11);
  assert.equal(v.file, "data/morton-patches.csv");
  assert.equal(v.bar.value, 0.85);
  assert.equal(v.bar.caption, "0.85 each, recorded");
  assert.ok(v.lines.includes("sub-sand · 0.85 · not used"));
});

test("folder rows: at the model's era, the era set's group era; elsewhere the thumb, read at the nearest node", () => {
  const w0 = folderRowView(wind, DUSTBOWL_WORLD, 1935, T, { offers: dustOffers });
  assert.deepEqual([w0.era, w0.fromSet, w0.basisWords, w0.bar.value, w0.nodes.words], [1935, true, "1935, its own record", 0.69, null]);
  const w1 = folderRowView(wind, DUSTBOWL_WORLD, 2017, T);
  assert.deepEqual([w1.era, w1.fromSet, w1.basisWords, w1.nodes.words], [2017, false, "2017, its own record", null]);
  assert.ok(w1.nodes.chooser, "two nodes: 1935 and 2017");
  const w2 = folderRowView(wind, DUST_SET2, 1935, T);
  assert.equal(w2.era, 2017);
  assert.equal(w2.basisWords, "2017, its own record");
  assert.equal(w2.ribRight, "its group's era: 2017");
  const r = folderRowView(relief, DUSTBOWL_WORLD, 2017, T);
  assert.equal(r.basisWords, "as recorded for 1935");
  assert.equal(r.bar.caption, "0.95 Well supported, recorded for 1935");
  assert.deepEqual(r.nodes.words, { line: "Using the data for 1935 (nearest available)", distance: "82 years from 2017" });
  assert.equal(r.nodes.chooser, false, "one node: nothing else to choose");
  const c1 = folderRowView(census, DUSTBOWL_WORLD, 1935, T);
  assert.equal(c1.basis, "observed");
  assert.equal(c1.bar.caption, "No score recorded");
  assert.equal(c1.nodes.words, null);
  const c2 = folderRowView(census, DUSTBOWL_WORLD, 2017, T);
  assert.equal(c2.basis, "observed");
  assert.deepEqual(c2.nodes.words, { line: "Using the data for 1930–40 (nearest available)", distance: "77 years from 2017" });
});

test("the stand-in chooser: the user's node replaces the nearest one for that row; clearing it goes back", () => {
  const base = { ...defaultSelection("eras", { state: DUSTBOWL_WORLD, offers: dustOffers, today: T }), era: 2000 };
  const near = folderRowView(wind, DUSTBOWL_WORLD, 2000, T, { offers: dustOffers, selection: base });
  assert.equal(near.nodes.use!.node.from, 2017);
  assert.deepEqual(near.nodes.words, { line: "Using the data for 2017 (nearest available)", distance: "17 years from 2000" });
  const sel = setStandIn(base, "wind", "layer:wind@1935");
  const mine = folderRowView(wind, DUSTBOWL_WORLD, 2000, T, { offers: dustOffers, selection: sel });
  assert.deepEqual([mine.nodes.use!.node.from, mine.nodes.use!.picked, mine.basisWords], [1935, true, "the record for 1935"]);
  assert.deepEqual(mine.nodes.words, { line: "Using the data for 1935 (your choice)", distance: "65 years from 2000" });
  const L = eraLayout({ state: DUSTBOWL_WORLD, offers: dustOffers, selection: sel, area: MORTON, mode: "live", today: T });
  const row = L.groups.find((g) => g.key === "weather")!.rows[0];
  assert.ok(row.type === "folder" && row.v.nodes.use!.picked, "the layout passes the choice to the row");
  const back = folderRowView(wind, DUSTBOWL_WORLD, 2000, T, { offers: dustOffers, selection: setStandIn(sel, "wind", null) });
  assert.equal(back.nodes.use!.picked, false);
  assert.deepEqual(nodeChoiceText(near.nodes.nodes[0], 2000, T), { title: "1935 · wind", detail: "in the folder · 65 years from 2000" });
});

test("a catalog row's nodes: elevation at 1950 uses GLO-30 (nearest available); rain has none (its own years)", () => {
  const sel = at(defaultSelection("eras", { state: null, offers: penOffers, today: T }), 1950);
  const L = eraLayout({ state: null, offers: penOffers, selection: sel, area: PENAGUILA, mode: "live", today: T });
  const elev = L.groups[0].rows[0];
  assert.ok(elev.type === "slot");
  assert.deepEqual(elev.v.nodes!.words, { line: "Using the data for 2011–15 (nearest available)", distance: "61 years from 1950" });
  assert.deepEqual(nodeChoiceText(elev.v.nodes!.nodes[0], 1950, T), { title: "2011–15 · Copernicus DEM GLO-30", detail: "Logos can get it · 61 years from 1950" });
  const rain = L.groups.find((g) => g.key === "weather")!.rows.find((r) => r.type === "slot");
  assert.ok(rain && rain.type === "slot" && rain.v.nodes === null);
});

test("nodes on the slider: in the folder, can get, yours; Today is not a node", () => {
  assert.deepEqual((["base", "folder", "set", "catalog", "user", "today"] as const).map((kind) => stopNodeKind({ kind })), ["held", "held", "held", "get", "user", null]);
});

// ---- the When? row, slider, chips ----

test("the When? row: Today or the model's era; a new place says 'Another year'", () => {
  assert.deepEqual(whenChoice(DUSTBOWL_WORLD, T, T), { todayOn: true, eraName: "1935", eraTarget: 1935 });
  assert.deepEqual(whenChoice(DUSTBOWL_WORLD, 2017, T), { todayOn: false, eraName: "2017", eraTarget: 2017 });
  assert.deepEqual(whenChoice(null, T, T), { todayOn: true, eraName: "Another year", eraTarget: null });
});

test("typed years apply on Enter, widen to Deep time before the axis, and refuse with the toast's words", () => {
  assert.deepEqual(applyTypedYear("AD 1100", 1900, T), { ok: true, year: 1100, deep: true });
  assert.deepEqual(applyTypedYear("1935", 1900, T), { ok: true, year: 1935, deep: false });
  assert.deepEqual(applyTypedYear("850 BP", 1900, T), { ok: true, year: 1100, deep: true });
  assert.deepEqual(applyTypedYear("3000", 1900, T), { ok: true, year: T, deep: false });
  const bad = applyTypedYear("soon", 1900, T);
  assert.ok(!bad.ok && bad.message === "“soon” isn't a year Logos can read. Try “AD 1100”, “1935” or “850 BP”.");
});

test("the slider widens to Deep time when the era is before its start", () => {
  const sel = defaultSelection("eras", { state: null, offers: penOffers, today: T });
  const s = eraSlider({ state: null, offers: penOffers, selection: sel, today: T });
  assert.equal(s.deep, false);
  assert.equal(s.axis.start, 1900);
  const d = eraSlider({ state: null, offers: penOffers, selection: at(sel, 1100), today: T });
  assert.ok(d.deep);
  assert.ok(d.axis.start <= -1000);
});

test("Earliest map is off, with its reason, on a new place and after Build (only today's stops)", () => {
  const fetched = stopsFor({ state: FETCHED_WORLD, offers: penOffers, today: T });
  const e = quickChips(fetched, FETCHED_WORLD, T).quick.find((q) => q.id === "earliest")!;
  assert.equal(e.enabled, false);
  assert.equal(e.reason, "No older maps for this area");
  const dust = quickChips(stopsFor({ state: DUSTBOWL_WORLD, offers: [], today: T }), DUSTBOWL_WORLD, T);
  assert.ok(dust.quick.find((q) => q.id === "earliest")!.enabled);
  assert.equal(dust.myEras.length, 2);
});

test("stop labels never overlap: below, then above, then none; a phone labels only kept stops", () => {
  const ax = axisFor({ stops: [], today: T }).axis;
  const mk = (year: number, label: string | null, keep = true): Stop => ({ year, label, keep, user: false, notes: [], kind: "catalog", sources: [] });
  const stops = [mk(1935, "1935 wind"), mk(1936, "1936 soils"), mk(1937, "1937 rain"), mk(2013, "elevation 2011–15"), mk(2020, "unkept", false)];
  assert.deepEqual(stopLabelPlaces(stops, ax, 600), ["below", "above", null, "below", "above"]);
  assert.deepEqual(stopLabelPlaces(stops, ax, 600, true), ["below", "above", null, "below", null]);
});

// ---- state words ----

test("the catalog line (D4 S06)", () => {
  assert.equal(catalogLine("2026-12-01").title, "Catalog as of 2026-12-01; not checked live.");
});

test("rain coverage words (D4 S14): v2 outside, v2 partly outside, neither", () => {
  const north: Area = { west: 10, south: 55, east: 11, north: 56 };
  assert.equal(rainCoverageWords(north, offersFor(north)).v2, "CHIRPS v2 has no rain here. CHIRPS v2 covers 50° north to 50° south. This area is at 55° N. CHIRPS v3 covers 60° north to 60° south.");
  const edge: Area = { west: 10, south: 49.5, east: 11, north: 50.5 };
  assert.equal(rainCoverageWords(edge, offersFor(edge)).v2, "Part of this area (north of 50° N) has no v2 rain. Use v3, or choose a smaller area.");
  const far: Area = { west: 10, south: 61, east: 11, north: 62 };
  assert.match(rainCoverageWords(far, offersFor(far)).neither!, /^Neither version of CHIRPS covers this area/);
  assert.deepEqual(rainCoverageWords(PENAGUILA, penOffers), { v2: null, neither: null });
});

test("the mixed-eras flag: the era set's groups, and rain years that miss the era", () => {
  assert.equal(mixedForView({ state: DUST_SET2, selection: defaultSelection("eras", { state: DUST_SET2, offers: dustOffers, today: T }), offers: dustOffers, today: T }).sentence,
    "This model combines eras: land 1935, weather 2017.");
  assert.equal(mixedForView({ state: DUSTBOWL_WORLD, selection: defaultSelection("eras", { state: DUSTBOWL_WORLD, offers: dustOffers, today: T }), offers: dustOffers, today: T }).mixed, false);
  const sel = defaultSelection("eras", { state: null, offers: penOffers, today: T });
  assert.equal(mixedForView({ state: null, selection: at(sel, 1950), offers: penOffers, today: T }).sentence, "This model combines eras: land 1950, rain 2016–2020.");
  assert.equal(mixedForView({ state: null, selection: sel, offers: penOffers, today: T }).mixed, false);
});

// ---- "Always get eras I pick" ----

test("the Always box: off by default, its words, and toggling changes only selection.always", () => {
  const sel = defaultSelection("eras", { state: null, offers: penOffers, today: T });
  assert.equal(sel.always, false);
  assert.equal(ALWAYS_LABEL, "Always get eras I pick");
  assert.equal(ALWAYS_TIP, "Only remembers your choice. Nothing downloads until you press Get. After you have pressed Get once, later areas start with those sources already ticked.");
  const on = toggleAlways(sel);
  assert.deepEqual(on, { ...sel, always: true });
  assert.deepEqual(toggleAlways(on), sel);
  assert.equal(toggleAlways(sel, false).always, false);
  // The press is unchanged by the box: same kind, label and items.
  const a = eraPressFor({ host: "land", selection: sel, offers: penOffers, state: null, area: PENAGUILA, today: T });
  const b = eraPressFor({ host: "land", selection: on, offers: penOffers, state: null, area: PENAGUILA, today: T });
  assert.deepEqual([b.kind, b.label, b.items.map((i) => i.id)], [a.kind, a.label, a.items.map((i) => i.id)]);
});

test("toggling the Always box never calls onPress: the press button is the only call site", () => {
  const src = readFileSync("src/datastep/EraView.tsx", "utf8");
  const calls = [...src.matchAll(/p\.onPress\(/g)].length;
  assert.equal(calls, 2, "doPress has one call per host, and nothing else calls onPress");
  const doPress = src.slice(src.indexOf("const doPress = () => {"), src.indexOf("const openSlot"));
  assert.equal([...doPress.matchAll(/p\.onPress\(/g)].length, 2);
  assert.match(src, /onChange=\{\(\) => p\.onSelectionChange\(toggleAlways\(sel\)\)\}/);
  assert.equal([...src.matchAll(/onClick=\{doPress\}/g)].length, 2, "Get this era and Next: Build are the only buttons that press");
});
