import assert from "node:assert/strict";
import { test } from "node:test";
import { buildPlanFor, defaultSelection, offersFor } from "../src/datastep/logic";
import type { PendingFile } from "../src/datastep/types";
import { folderPart, modelsBase, savePathIn, applyAfterPlace, bboxOfCorners, fitWorld } from "../src/newplace/logic";
import { sizeOf, tilesFor, CATALOG } from "../src/datastep/logic";
import {
  applyProgress, areaKey, buildRows, cancelRows, canEnter, carryFile, downloadModeFor, dropFile, failureCard, filesForPlan, finishGets, furthestStep,
  gaugeScale, nextStep, nothingForArea, phaseOf, prevStep, railKey, railStates, setRow, skipOpen, staleFiles, stepProblem, summaryOf, wantFor, withCarried,
  withExtension, type BuildRow, type PendingAddFile, type StepFacts,
} from "../src/newplace/logic";

const TODAY = 2026;
const PEN = { west: -0.5, south: 38.6, east: -0.2, north: 38.85 }; // Penàguila valley, about 26 x 28 km
const penEdges = { west: "-0.5", south: "38.6", east: "-0.2", north: "38.85" };
const facts = (o: Partial<StepFacts> = {}): StepFacts => ({ edges: penEdges, patchSizeM: 75, canCreate: true, building: false, ...o });

// ---- steps ----------------------------------------------------------------------------------------------------------------

test("no area yet: only Where can be shown, and its Next says what is missing", () => {
  const f = facts({ edges: { west: "", south: "", east: "", north: "" } });
  assert.equal(canEnter("where", f), true);
  assert.equal(canEnter("detail", f), false);
  assert.equal(furthestStep(f), "where");
  assert.equal(nextStep("where", f), null);
  assert.match(stepProblem("where", f)!, /Draw a box/);
  assert.deepEqual(railStates("where", f), ["on", "locked", "locked", "locked"]);
});

test("a valid area opens every step; nothing ticked does not block Build", () => {
  const f = facts();
  assert.equal(furthestStep(f), "build");
  assert.equal(nextStep("where", f), "detail");
  assert.equal(nextStep("detail", f), "data");
  assert.equal(nextStep("data", f), "build");
  assert.equal(nextStep("build", f), null);
  assert.equal(prevStep("data", f), "detail");
  assert.deepEqual(railStates("data", f), ["done", "done", "on", "open"]);
});

test("too many patches stops at Detail with the size words", () => {
  const f = facts({ patchSizeM: 30, exactPatches: 1_200_000 });
  assert.equal(canEnter("data", f), false);
  assert.match(stepProblem("detail", f)!, /bigger patches/);
  assert.equal(nextStep("detail", f), null);
});

test("a box past the limits is refused at Where", () => {
  const f = facts({ edges: { west: "-10", south: "38", east: "0", north: "39" } });
  assert.notEqual(stepProblem("where", f), null);
  assert.equal(canEnter("detail", f), false);
});

test("while building, the rail is locked except Build and Back is gone", () => {
  const f = facts({ building: true });
  assert.equal(canEnter("where", f), false);
  assert.equal(canEnter("build", f), true);
  assert.equal(prevStep("build", f), null);
  assert.deepEqual(railStates("build", f), ["locked", "locked", "locked", "on"]);
});

test("without model_new_from_place, Build says so", () => {
  assert.match(stepProblem("build", facts({ canCreate: false }))!, /can't make a model from a place/);
});

test("rail keys move focus around the four steps", () => {
  assert.equal(railKey("ArrowRight", 3), 0);
  assert.equal(railKey("ArrowLeft", 0), 3);
  assert.equal(railKey("Home", 2), 0);
  assert.equal(railKey("End", 0), 3);
  assert.equal(railKey("a", 0), null);
});

test("the gauge is logarithmic and clamped to its ends", () => {
  assert.equal(gaugeScale(500), 0);
  assert.equal(gaugeScale(4_000_000), 1);
  assert.ok(Math.abs(gaugeScale(63_246) - 0.5) < 0.01);
});

// ---- mode -----------------------------------------------------------------------------------------------------------------

test("download mode: no R3 grays every Get; offline wins over rain; no rain grays rain", () => {
  assert.equal(downloadModeFor({ online: true, fetch: false, rain: true }), "cut3");
  assert.equal(downloadModeFor({ online: false, fetch: true, rain: true }), "offline");
  assert.equal(downloadModeFor({ online: true, fetch: true, rain: false }), "cut2");
  assert.equal(downloadModeFor({ online: true, fetch: true, rain: true }), "live");
});

test("nothing for the area: far north, neither rain source nor anything else is ready", () => {
  assert.equal(nothingForArea(offersFor(PEN, "live")), false);
  assert.equal(nothingForArea(offersFor(PEN, "cut3")), true);
});

// ---- carried files ---------------------------------------------------------------------------------------------------------

const summary = (name: string, attested = true): PendingFile => ({ name, kind: "Height of the land", variable: "terraces", era: 1912, short: "terraces 1912", source: "My own field work", license: "CC BY 4.0", attested });
const entry = (name: string, attested = true): PendingAddFile => ({ path: `C:/data/${name}.asc`, fileName: `${name}.asc`, layer: { name, attested }, summary: summary(name, attested) });

test("a file without the attestation is refused; one with it is carried and replaces its namesake", () => {
  const key = areaKey(PEN, 75);
  assert.equal(carryFile([], entry("t", false), key).ok, false);
  const a = carryFile([], entry("t"), key);
  assert.ok(a.ok);
  const b = carryFile(a.ok ? a.list : [], entry("t"), key);
  assert.equal(b.ok && b.list.length, 1);
  assert.equal(dropFile(b.ok ? b.list : [], "t").length, 0);
});

test("files checked for another area are stale and leave the selection", () => {
  const key = areaKey(PEN, 75), other = areaKey(PEN, 90);
  const r = carryFile([], entry("t"), key);
  assert.ok(r.ok);
  const list = r.ok ? r.list : [];
  const sel = defaultSelection("eras", { state: null, offers: offersFor(PEN, "live"), today: TODAY });
  assert.equal(withCarried(sel, list, key).added.length, 1);
  assert.equal(withCarried(sel, list, other).added.length, 0);
  assert.equal(staleFiles(list, other).length, 1);
  assert.equal(staleFiles(list, key).length, 0);
  // Same list twice: the same selection object (no needless redraws).
  const once = withCarried(sel, list, key);
  assert.equal(withCarried(once, list, key), once);
});

test("step 3 into step 4: the plan's copy rows are exactly the carried files", () => {
  const key = areaKey(PEN, 75);
  const r = carryFile([], entry("terraces"), key);
  const list = r.ok ? r.list : [];
  const offers = offersFor(PEN, "live");
  const sel = withCarried(defaultSelection("eras", { state: null, offers, today: TODAY }), list, key);
  const plan = buildPlanFor({ view: "eras", selection: sel, offers, mode: "live", area: PEN });
  assert.deepEqual(filesForPlan(plan, list).map((f) => f.path), ["C:/data/terraces.asc"]);
  const rows = buildRows(plan, "Penaguila");
  assert.equal(rows[0]!.id, "create");
  assert.ok(rows.some((x) => x.id === "glo30" && x.kind === "get"));
  assert.ok(rows.some((x) => x.id === "file:terraces" && x.kind === "copy"));
});

test("Want: elevation and the chosen rain with its years; `only` narrows to a retry", () => {
  const offers = offersFor(PEN, "live");
  const sel = defaultSelection("eras", { state: null, offers, today: TODAY });
  const plan = buildPlanFor({ view: "eras", selection: sel, offers, mode: "live", area: PEN });
  const w = wantFor(plan);
  assert.equal(w.elevation, true);
  assert.equal(w.rain?.source, "chirps3");
  assert.ok(w.rain!.from <= w.rain!.to);
  const only = wantFor(plan, ["glo30"]);
  assert.equal(only.elevation, true);
  assert.equal(only.rain, null);
  // The "cut3" offers: nothing to get, a flat world.
  const flat = buildPlanFor({ view: "eras", selection: sel, offers: offersFor(PEN, "cut3"), mode: "cut3", area: PEN });
  assert.equal(flat.flat, true);
  assert.deepEqual(wantFor(flat), { elevation: false, landCover: false, waterways: false, roads: false, lakes: false, rain: null });
});

// ---- the Build list ----------------------------------------------------------------------------------------------------------

const planRows = (): BuildRow[] => {
  const offers = offersFor(PEN, "live");
  const sel = defaultSelection("eras", { state: null, offers, today: TODAY });
  return buildRows(buildPlanFor({ view: "eras", selection: sel, offers, mode: "live", area: PEN }), "Penaguila");
};

test("progress moves a row; done, failed (S10) and throttled (S13) have their words", () => {
  let rows = setRow(planRows(), "create", { state: "done" });
  rows = applyProgress(rows, { job: 1, item: "glo30", done: 20 * 1_048_576, total: 32.7 * 1_048_576 });
  const g = rows.find((r) => r.id === "glo30")!;
  assert.equal(g.state, "running");
  assert.equal(g.progress, "20.0 of 32.7 MB");
  assert.equal(phaseOf(rows, true), "working");
  rows = applyProgress(rows, { job: 1, item: "chirps3", done: 12, total: 45, unit: "years", state: "waiting", waitS: 15, tryN: 2 });
  assert.match(rows.find((r) => r.id === "chirps3")!.card!.text, /Waiting 15 seconds, then trying again \(try 2 of 3\)/);
  rows = applyProgress(rows, { job: 1, item: "glo30", done: 0, total: 0, state: "failed", reason: "the server did not answer" });
  assert.equal(rows.find((r) => r.id === "glo30")!.card!.title, "Elevation could not be downloaded.");
  assert.equal(rows.find((r) => r.id === "glo30")!.card!.text, "Copernicus 30 m elevation: the server did not answer. Your other choices are fine.");
  rows = applyProgress(rows, { job: 1, item: "chirps3", done: 45, total: 45, unit: "years", state: "done" });
  assert.equal(phaseOf(rows, false), "stopped");
});

test("rain failure says the land is fine and how many months were saved (S11)", () => {
  const c = failureCard({ id: "chirps2", title: "Get rain" }, { reason: "the connection was lost after 3 MB", done: 10, total: 24, unit: "months" });
  assert.equal(c.text, "CHIRPS v2 rain: the connection was lost after 3 MB. The land is fine. 10 of 24 months were saved before it stopped.");
});

test("Cancel mid-Build stops the running and waiting Gets (S12); done rows stay done", () => {
  let rows = setRow(planRows(), "create", { state: "done" });
  rows = applyProgress(rows, { job: 1, item: "glo30", done: 1, total: 2 });
  rows = cancelRows(rows);
  const g = rows.find((r) => r.id === "glo30")!;
  assert.equal(g.state, "cancelled");
  assert.equal(g.card!.title, "Download stopped.");
  assert.match(g.card!.text, /^Elevation was not added to your model\./);
  assert.equal(rows.find((r) => r.id === "create")!.state, "done");
  assert.equal(phaseOf(rows, false), "stopped");
  // Build without it: skipped, done, and named as missing.
  const s = summaryOf(skipOpen(rows), "Penaguila");
  assert.equal(phaseOf(skipOpen(rows), false), "done");
  assert.ok(s.missing.includes("Elevation"));
  assert.equal(s.flat, true);
});

test("the job's end settles open rows: failed sources fail, the rest are done", () => {
  let rows = setRow(planRows(), "create", { state: "done" });
  rows = applyProgress(rows, { job: 1, item: "glo30", done: 1, total: 2 });
  rows = finishGets(rows, { cancelled: false, failed: ["chirps3"] });
  assert.equal(rows.find((r) => r.id === "glo30")!.state, "done");
  assert.equal(rows.find((r) => r.id === "chirps3")!.state, "failed");
  const all = finishGets(setRow(planRows(), "create", { state: "done" }).map((r) => (r.kind === "get" ? { ...r, state: "running" as const } : r)), { cancelled: false });
  assert.equal(phaseOf(all, false), "done");
  const s = summaryOf(all, "Penaguila");
  assert.equal(s.flat, false);
  assert.match(s.toast, /^Penaguila is ready: elevation, rain\. Credits are in ATTRIBUTION\.md\.$/);
});

test("phases: ready before the press, creating while the model is made, ready again if it failed", () => {
  const rows = planRows();
  assert.equal(phaseOf(rows, false), "ready");
  assert.equal(phaseOf(setRow(rows, "create", { state: "running" }), true), "creating");
  assert.equal(phaseOf(setRow(rows, "create", { state: "failed" }), false), "ready");
});

test("the Save dialog's name gets .nlogox when left off", () => {
  assert.equal(withExtension("C:/m/Penaguila"), "C:/m/Penaguila.nlogox");
  assert.equal(withExtension("C:/m/P.nlogox"), "C:/m/P.nlogox");
});

test("Add a place fits the world with one world edit: corner at 0, 0, the place's patches, a patch size that fits 600 pixels", () => {
  assert.deepEqual(fitWorld(287, 286), { minPxcor: 0, maxPxcor: 286, minPycor: 0, maxPycor: 285, patchSize: 2.091 });
  // A small world keeps NetLogo's usual patch size; the origin stays inside the world (set_world needs that).
  const small = fitWorld(33, 33);
  assert.equal(small.patchSize, 13);
  assert.ok(small.minPxcor <= 0 && small.maxPxcor >= 0 && small.minPycor <= 0 && small.maxPycor >= 0);
});

test("Build shows a Get as done only when the host says it wrote it", () => {
  const rows = [
    { id: "glo30", kind: "get", state: "running", title: "Get height of the land" },
    { id: "chirps3", kind: "get", state: "waiting", title: "Get rain" },
  ] as unknown as BuildRow[];
  const r = finishGets(rows, { cancelled: false, failed: [], written: ["glo30"] });
  assert.deepEqual(r.map((x) => x.state), ["done", "failed"]);
  assert.match(r[1].card!.text, /did not get it/);
  assert.deepEqual(finishGets(rows, { cancelled: false, failed: [] }).map((x) => x.state), ["done", "done"]);
});

test("Add a place applies the new world only when nothing else is unsaved; a running model is paused first", () => {
  assert.equal(applyAfterPlace({ hadEdits: false, running: false }), "apply");
  assert.equal(applyAfterPlace({ hadEdits: false, running: true }), "pause-and-apply");
  assert.equal(applyAfterPlace({ hadEdits: true, running: false }), "leave");
  assert.equal(applyAfterPlace({ hadEdits: true, running: true }), "leave");
});

test("the download size is for the tiles under the host's grid, as a range: a box ending on a tile edge needs a second tile once the grid is snapped", () => {
  // Phoenix 33.42 to 33.50 N, 112.12 to 112.00 W at 100 m: the grid reaches a little east of -112, so two tiles, as the host fetched (40.6 and 41.3 MB).
  const typed = { west: -112.12, south: 33.42, east: -112.0, north: 33.5 };
  assert.equal(tilesFor(typed), 1);
  const grid = bboxOfCorners([[-112.1201, 33.4199], [-111.9993, 33.4199], [-111.9993, 33.5004], [-112.1201, 33.5004]]);
  assert.equal(tilesFor(grid), 2);
  const glo = CATALOG.sources.find((s) => s.id === "glo30")!;
  const z = sizeOf(glo, { area: grid });
  // Only the part of each tile inside the area is downloaded: far less than the two whole tiles (40.6 + 41.3 MB measured).
  assert.ok(z.lo > 0 && z.hi < 40.6 + 41.3 && z.lo <= z.hi && z.estimate, `${z.lo}-${z.hi}`);
  const whole = sizeOf(glo, { area: { west: -112, south: 33, east: -111, north: 34 } });
  assert.ok(Math.abs(whole.lo - glo.size.mbPerTile!) < 1e-6, `${whole.lo}`);
});

test("the Save window starts in the user's folder, never in a folder the system remembers", () => {
  assert.equal(savePathIn("C:\\Users\\a\\Documents", "m.nlogox"), "C:\\Users\\a\\Documents\\m.nlogox");
  assert.equal(savePathIn("/home/a/", "m.nlogox"), "/home/a/m.nlogox");
  assert.equal(savePathIn(null, "m.nlogox"), "m.nlogox");
  assert.equal(folderPart("C:\\x\\y\\m.nlogox"), "C:\\x\\y");
  assert.equal(folderPart("m.nlogox"), null);
});

test("the path the user picked reaches the host unchanged, and the folder is the one remembered", () => {
  for (const picked of ["D:\\Models\\Paris", "D:\\My Models\\paris v1.2", "C:\\Users\\a\\OneDrive\\Documents\\place-48.85N-2.35E", "/home/a/x/paris.nlogox"]) {
    const path = withExtension(picked);
    assert.ok(path.startsWith(picked), path);
    assert.ok(/\.nlogox$/.test(path), path);
    assert.equal(folderPart(path), folderPart(picked));
    // The next Save window starts where this one ended.
    assert.equal(folderPart(savePathIn(folderPart(path), "next.nlogox")!), folderPart(path));
  }
});

test("Logos models goes in Documents, or in the home folder when Documents is in OneDrive", () => {
  assert.equal(modelsBase("C:\Users\a\Documents", "C:\Users\a"), "C:\Users\a\Documents");
  assert.equal(modelsBase("C:\Users\a\OneDrive\Documents", "C:\Users\a"), "C:\Users\a");
  assert.equal(modelsBase("C:\Users\a\OneDrive\Documents", null), "C:\Users\a\OneDrive\Documents");
  assert.equal(modelsBase(null, "/home/a"), "/home/a");
});
