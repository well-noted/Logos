// The Landscape tab's data panel host (landlogic.ts): what a Get asks the real-places host for, progress folded into rows,
// the failure words, the panel's top state, the area from a UTM box, and the World card.
import { test } from "node:test";
import assert from "node:assert/strict";
import { buildPlanFor, defaultSelection, offersFor, pressFor, pressItems, toggleOffer, FLAT_LABEL } from "../src/datastep/logic";
import {
  NOT_FETCHED, applyProgress, applyResult, approvedFor, approvedFromPlan, areaFromPlace, buildHeading, downloadModeFor, failedRun, failureCard,
  fetchLogLine, gotLine, madeRows, newRun, panelStateFor, placeLineFor, rowFraction, rowWords, runSummary, utmToLonLat, wantFor, worldCardFor,
  type FetchPlanDto,
} from "../src/datastep/landlogic";
import { PENAGUILA } from "../dev/app-harness/datastep-fixtures";
import type { PlaceInfo, WorldInfoWide } from "../src/datastep/types";

const offers = offersFor(PENAGUILA, "live");
const sel = defaultSelection("eras", { state: null, offers, today: 2026 });
const items = pressItems(sel, offers, { state: null, area: PENAGUILA, host: "land" }).filter((i) => i.kind === "get");

test("the default new-place selection asks for elevation and rain, and nothing else", () => {
  assert.deepEqual(items.map((i) => i.id), ["glo30", "chirps3"]);
  const w = wantFor(items);
  assert.equal(w.elevation, true);
  assert.equal(w.landCover, false);
  assert.equal(w.waterways, false);
  assert.deepEqual(w.rain, { source: "chirps3", from: 2016, to: 2020 });
});

test("only the pressed items are approved, never more than the plan lists", () => {
  assert.deepEqual(approvedFor(items), ["glo30", "chirps3"]);
  const one = items.filter((i) => i.id === "glo30");
  const plan: FetchPlanDto = {
    presses: [{ source: "glo30", title: "x", license: "y", bytes: 1, estimate: false }, { source: "chirps3", title: "x", license: "y", bytes: null, estimate: true }, { source: "other", title: "x", license: "y", bytes: 1, estimate: false }],
    totalBytes: 2, unknownCount: 1,
  };
  assert.deepEqual(approvedFromPlan(one, plan), ["glo30"]);
  assert.deepEqual(approvedFromPlan(items, plan), ["glo30", "chirps3"]);
  // The real host lists rain apart (`rain`), not in `presses`: it must still be approved, or the host skips the rain.
  const real: FetchPlanDto = { presses: [{ source: "glo30", title: "x", license: "y", bytes: 1, estimate: false }], rain: [{ source: "chirps3" }], totalBytes: 2, unknownCount: 0 };
  assert.deepEqual(approvedFromPlan(items, real), ["glo30", "chirps3"]);
  assert.deepEqual(approvedFromPlan(one, real), ["glo30"]);
});

test("rain v2 maps to the v2 source and an elevation-only press asks for no rain", () => {
  const v2 = toggleOffer(sel, "chirps2", offers, true);
  const got = pressItems(v2, offers, { state: null, area: PENAGUILA, host: "land" }).filter((i) => i.kind === "get");
  assert.equal(wantFor(got).rain?.source, "chirps2");
  assert.equal(wantFor(items.filter((i) => i.id === "glo30")).rain, null);
});

test("download mode: offline wins, then no host (cut 3), then no rain (cut 2)", () => {
  assert.equal(downloadModeFor({ online: false, caps: { get: true, rain: true } }), "offline");
  assert.equal(downloadModeFor({ online: true, caps: null }), "cut3");
  assert.equal(downloadModeFor({ online: true, caps: { get: false, rain: false } }), "cut3");
  assert.equal(downloadModeFor({ online: true, caps: { get: true, rain: false } }), "cut2");
  assert.equal(downloadModeFor({ online: true, caps: { get: true, rain: true } }), "live");
});

test("the offline and cut modes reach the press as D2 words them", () => {
  assert.equal(pressFor({ view: "eras", host: "land", selection: sel, offers: offersFor(PENAGUILA, "offline"), state: null, mode: "offline" }).kind, "offline");
  assert.equal(pressFor({ view: "eras", host: "land", selection: sel, offers: offersFor(PENAGUILA, "cut3"), state: null, mode: "cut3" }).kind, "later");
});

test("UTM to longitude and latitude: the central meridian at 45 degrees north, and the equator", () => {
  const a = utmToLonLat(31, false, 500000, 4982950.4);
  assert.ok(Math.abs(a.lon - 3) < 1e-6, `${a.lon}`);
  assert.ok(Math.abs(a.lat - 45) < 1e-4, `${a.lat}`);
  const b = utmToLonLat(30, false, 500000, 0);
  assert.ok(Math.abs(b.lon + 3) < 1e-9 && Math.abs(b.lat) < 1e-9);
  const s = utmToLonLat(19, true, 500000, 10000000 - 4982950.4);
  assert.ok(Math.abs(s.lat + 45) < 1e-4, `${s.lat}`);
});

test("a place's box comes out in degrees, near where the Penaguila valley is", () => {
  const place: PlaceInfo = { envelope: [713000, 749000, 4262000, 4289000], patchSizeM: 75, width: 480, height: 360, utmZone: 30, south: false, prj: "" };
  const a = areaFromPlace(place)!;
  assert.ok(a.west < a.east && a.south < a.north);
  assert.ok(a.west > -0.8 && a.east < 0.1, `${a.west} ${a.east}`);
  assert.ok(a.south > 38.3 && a.north < 38.9, `${a.south} ${a.north}`);
  assert.equal(areaFromPlace(null), null);
  assert.equal(areaFromPlace({ ...place, envelope: [NaN, 1, 2, 3] }), null);
});

test("the place line says size and patch size", () => {
  const info = { name: "Penàguila valley", place: { envelope: [0, 36000, 0, 27000], patchSizeM: 75, width: 480, height: 360, utmZone: 30, south: false, prj: "" } } as WorldInfoWide;
  assert.equal(placeLineFor(info), "Penàguila valley · 36 × 27 km · 75 m patches");
  assert.equal(placeLineFor({ ...info, place: null }), "Penàguila valley");
  assert.equal(placeLineFor(null), null);
});

test("panel states: untitled (S15), loading, no place (S16), ready", () => {
  const info = { name: "x" } as WorldInfoWide;
  const u = panelStateFor({ path: "", info: null, loaded: true });
  assert.equal(u.kind, "untitled");
  assert.equal(u.kind === "untitled" && u.title, "Save the model first.");
  assert.equal(panelStateFor({ path: "a.nlogox", info: null, loaded: false }).kind, "loading");
  const n = panelStateFor({ path: "a.nlogox", info: null, loaded: true });
  assert.equal(n.kind === "no-place" && n.title, "No place yet.");
  assert.equal(panelStateFor({ path: "a.nlogox", info: { name: null } as unknown as WorldInfoWide, loaded: true }).kind, "no-place");
  // A place added to an existing model has a georeference and no name.
  assert.equal(panelStateFor({ path: "a.nlogox", info: { name: null, place: { width: 3 } } as unknown as WorldInfoWide, loaded: true }).kind, "ready");
  assert.equal(panelStateFor({ path: "a.nlogox", info, loaded: true }).kind, "ready");
});

test("progress fills the rows, matched by the host's source id", () => {
  let run = newRun(items);
  assert.deepEqual(run.rows.map((r) => r.phase), ["waiting", "waiting"]);
  run = applyProgress(run, { job: 1, item: "glo30", done: 20.3e6, total: 32.7e6, unit: "bytes", state: "running" });
  assert.equal(run.job, 1);
  assert.equal(rowWords(run.rows[0]!), "20.3 of 32.7 MB");
  assert.ok(Math.abs(rowFraction(run.rows[0]!)! - 20.3 / 32.7) < 1e-9);
  run = applyProgress(run, { job: 1, item: "chirps3", done: 12, total: 45, unit: "years", state: "running" });
  assert.equal(rowWords(run.rows[1]!), "12 of 45 years");
  // a different job's event is ignored
  assert.equal(applyProgress(run, { job: 9, item: "glo30", done: 1, total: 2 }), run);
  const s = runSummary(run);
  assert.deepEqual([s.total, s.done, s.active, s.allDone], [2, 0, true, false]);
});

test("a result that is ok finishes the rows still going; a cancel stops them; a failure fails the running one, not the one never started", () => {
  const base = applyProgress(newRun(items), { job: 7, item: "glo30", done: 5, total: 10, state: "running" });
  const ok = applyResult(base, { job: 7, ok: true, cancelled: false, failed: [] });
  assert.ok(ok.finished && runSummary(ok).allDone);
  const stopped = applyResult(base, { job: 7, ok: false, cancelled: true, failed: [] });
  assert.deepEqual(stopped.rows.map((r) => r.phase), ["cancelled", "cancelled"]);
  const bad = applyResult(base, { job: 7, ok: false, cancelled: false, failed: ["glo30"] });
  assert.deepEqual(bad.rows.map((r) => r.phase), ["failed", "cancelled"]);
  const named = applyResult(applyProgress(base, { job: 7, item: "chirps3", done: 0, total: 45, state: "running" }), { job: 7, ok: false, cancelled: false, failed: ["chirps3"] });
  assert.deepEqual(named.rows.map((r) => r.phase), ["failed", "failed"]);
  const all = failedRun(newRun(items), "your computer is offline", "no host");
  assert.deepEqual(all.rows.map((r) => r.reason), ["your computer is offline", "your computer is offline"]);
  assert.equal(all.error, "no host");
});

test("S10: elevation failed, with each of the reasons D4 lists", () => {
  const row = (reason: string | null, http: number | null = null) => ({ ...newRun(items).rows[0]!, phase: "failed" as const, reason, http });
  const c = failureCard(row(null))!;
  assert.equal(c.id, "S10");
  assert.equal(c.title, "Elevation could not be downloaded.");
  assert.equal(c.text, "Copernicus 30 m elevation: the server did not answer. Your other choices are fine.");
  assert.equal(c.primary, "Try again");
  assert.equal(c.secondary, "Build a flat world");
  assert.match(failureCard(row("the connection was lost after 12 MB"))!.text, /the connection was lost after 12 MB/);
  assert.match(failureCard(row(null, 503))!.text, /the server sent an error \(code 503\)/);
  assert.match(failureCard(row("your computer is offline"))!.text, /your computer is offline/);
});

test("S11, S12 and S13 words", () => {
  const rain = newRun(items).rows[1]!;
  const f = failureCard({ ...rain, phase: "failed", reason: "the connection was lost after 3 MB", unit: "months", done: 120, total: 540 })!;
  assert.equal(f.id, "S11");
  assert.equal(f.text, "CHIRPS v3 rain: the connection was lost after 3 MB. The land is fine. 120 of 540 months were saved before it stopped.");
  assert.equal(f.secondary, "Build without rain");
  const c = failureCard({ ...rain, phase: "cancelled" })!;
  assert.equal(c.id, "S12");
  assert.equal(c.title, "Download stopped.");
  assert.equal(c.text, "Rain was not added to your model. Nothing half-finished was saved. Parts already downloaded are kept on this computer.");
  const w = failureCard({ ...rain, phase: "throttled", waitSeconds: 40, tryNo: 2 })!;
  assert.equal(w.id, "S13");
  assert.equal(w.waiting, true);
  assert.equal(w.text, "Waiting 40 seconds, then trying again (try 2 of 3). The rain server only lets Logos ask a few times a minute, so rain takes a while.");
  assert.equal(w.primary, "Cancel");
  const g = failureCard({ ...rain, phase: "failed", reason: "the server is busy", http: 429 })!;
  assert.equal(g.title, "The rain server is busy.");
  assert.equal(g.text, "The rain server (CHIRPS) is busy right now. This is not a problem with your model. Try again in a few minutes.");
  assert.equal(failureCard({ ...rain, phase: "running" }), null);
  assert.equal(failureCard({ ...rain, phase: "done" }), null);
});

test("log lines carry no path or coordinates, and only for failures, stops and waits", () => {
  const e = newRun(items).rows[0]!;
  assert.equal(fetchLogLine({ ...e, phase: "running" }), null);
  assert.equal(fetchLogLine({ ...e, phase: "failed", reason: "x", http: 503, bytes: 4 }), "datastep fetch state=failed layer=elevation source=glo30 reason=http http=503 bytes_done=4");
  assert.equal(fetchLogLine({ ...e, phase: "cancelled", bytes: 7 }), "datastep fetch state=cancelled layer=elevation bytes_done=7");
  const r = newRun(items).rows[1]!;
  assert.equal(fetchLogLine({ ...r, phase: "throttled", waitSeconds: 20, tryNo: 1 }), "datastep fetch state=throttled source=chirps3 http=429 wait_s=20 try=1");
});

test("the Build card's heading says building, then ready, or what is missing", () => {
  const run = newRun(items);
  assert.equal(buildHeading(run, false, "Penàguila valley").heading, "Building…");
  const done = applyResult(run, { job: 7, ok: true, cancelled: false, failed: [] });
  assert.equal(buildHeading(done, false, "Penàguila valley").heading, "Penàguila valley is ready");
  assert.equal(buildHeading(failedRun(run), false, "Penàguila valley").heading, "Penàguila valley is built, with something missing");
  const flat = buildHeading(null, true, "Penàguila valley");
  assert.equal(flat.sub, FLAT_LABEL);
});

test("the World card lists what was made and says what is missing, with Next as D3 has it", () => {
  const got: WorldInfoWide = {
    name: "Penàguila valley", era: 2026, eraLabel: "today", eraSet: null, eraSets: {}, groups: {}, uses: [], erasMixed: false,
    place: { envelope: [0, 36000, 0, 27000], patchSizeM: 75, width: 480, height: 360, utmZone: 30, south: false, prj: "" },
    layers: [{ name: "elevation", kind: "relief", group: "land", era: null, file: "data/e.tif", basis: "observed", confidence: null, description: null, usedByModel: true, variants: [], source: "Copernicus DEM GLO-30", license: null, span: null }],
  };
  const run = { ...newRun(items), finished: true, rows: newRun(items).rows.map((r, i) => (i === 1 ? { ...r, phase: "failed" as const, reason: "the server is busy" } : { ...r, phase: "done" as const })) };
  const m = worldCardFor({ info: got, run, name: "Penàguila valley", today: 2026 });
  assert.equal(m.heading, "Penàguila valley is ready");
  assert.equal(m.flat, false);
  assert.deepEqual(m.rows.map((r) => r.label), ["Height of the land", "Rain, year by year"]);
  assert.equal(m.rows[0]!.basis, "observed");
  assert.equal(m.rows[1]!.muted, "not got");
  assert.equal(m.eraText, "Today");
  assert.equal(m.scoresText, "none recorded yet");
  assert.equal(m.patchesText, "480 × 360 · 75 m");
  assert.deepEqual(m.next, { addToModel: "Add to this model…", run: "Run" });
});

test("a world with no land data is the flat world, labeled as D4 S24 says", () => {
  const m = worldCardFor({ info: { name: "Penàguila valley", era: null, layers: [], place: null } as unknown as WorldInfoWide, run: null, name: "Penàguila valley", today: 2026 });
  assert.equal(m.flat, true);
  assert.equal(m.flatCaption, "Flat: no land data yet");
  assert.equal(m.creditsLine, null);
  assert.deepEqual(madeRows(null, null), []);
});

test("the Build plan the page hands over keeps its items, and a flat plan runs nothing", () => {
  const plan = buildPlanFor({ view: "eras", selection: sel, offers, mode: "live", area: PENAGUILA });
  assert.equal(plan.flat, false);
  assert.deepEqual(plan.items.filter((i) => i.kind === "get").map((i) => i.id), ["glo30", "chirps3"]);
  const flat = buildPlanFor({ view: "eras", selection: sel, offers: offersFor(PENAGUILA, "cut3"), mode: "cut3", area: PENAGUILA });
  assert.equal(flat.flat, true);
  assert.equal(flat.items.filter((i) => i.kind === "get").length, 0);
});

test("the line after a Get names what was added", () => {
  assert.match(gotLine(items), /^Added height of the land and rain, year by year, 2016–2020 to this model's folder \(.*MB\)\. One change you can undo\. In the model, setup now gives every patch .*logos-set-rain.*logos-rain-of-year 2018.*every patch has the same value\.$/);
});

test("a source the host did not write is not shown as done: an ok job only finishes the rows it names as written", () => {
  const base = applyProgress(newRun(items), { job: 7, item: "glo30", done: 10, total: 10, state: "done" });
  const r = applyResult(base, { job: 7, ok: true, cancelled: false, failed: [], written: ["glo30"] });
  assert.deepEqual(r.rows.map((x) => x.phase), ["done", "failed"]);
  assert.equal(r.rows[1].reason, NOT_FETCHED);
  assert.equal(runSummary(r).allDone, false);
  assert.match(failureCard(r.rows[1])!.text, /did not get it/);
  // A host that does not say what it wrote (older) keeps the old reading.
  assert.equal(runSummary(applyResult(base, { job: 7, ok: true, cancelled: false, failed: [] })).allDone, true);
  // Both written: all done.
  assert.equal(runSummary(applyResult(base, { job: 7, ok: true, cancelled: false, failed: [], written: ["glo30", "chirps3"] })).allDone, true);
});
