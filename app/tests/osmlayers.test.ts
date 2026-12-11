// Roads and lakes in the data panel: the two OpenStreetMap layers are ready sources, sized by the area with plain words for the
// size and the time, wanted and approved by their own ids, and in the folder once their layers are.
import { test } from "node:test";
import assert from "node:assert/strict";
import { areaKm2, defaultSelection, inFolder, offersFor, overpassTimeWords, pressItems, sizeOf, toggleOffer, CATALOG } from "../src/datastep/logic";
import { approvedFor, approvedFromPlan, isOsmId, wantFor, type FetchPlanDto } from "../src/datastep/landlogic";
import { failureCard, wantFor as newPlaceWant } from "../src/newplace/logic";
import { PENAGUILA } from "../dev/app-harness/datastep-fixtures";
import type { WorldInfoWide } from "../src/datastep/types";

// Northwest Montana, about 22 by 22 km: a typical research area (lakes, roads).
const MONTANA = { west: -114.2, south: 47.9, east: -113.95, north: 48.1 };
const offers = offersFor(MONTANA, "live");
const byId = (id: string) => offers.find((o) => o.id === id)!;

test("roads and lakes are ready sources with the ODbL credit, off until the user ticks them", () => {
  for (const id of ["osm-roads", "osm-lakes"]) {
    const o = byId(id);
    assert.equal(o.status, "ready", id);
    assert.equal(o.preselected, false, id);
    assert.equal(o.optional, true, id);
    assert.match(o.credit, /OpenStreetMap contributors/);
    assert.match(o.credit, /Open Database License/);
    assert.match(o.license, /ODbL/);
  }
  assert.equal(byId("osm-roads").variable, "road-distance");
  assert.equal(byId("osm-lakes").variable, "lakes");
  const sel = defaultSelection("eras", { state: null, offers, today: 2026 });
  assert.ok(!sel.ticked["osm-roads"] && !sel.ticked["osm-lakes"], "nothing is fetched that was not ticked");
});

test("the size is an estimate that grows with the area, with the time in plain words", () => {
  const small = sizeOf(byId("osm-lakes"), { area: { west: -114.0, south: 48.0, east: -113.99, north: 48.01 } });
  const big = sizeOf(byId("osm-lakes"), { area: MONTANA });
  assert.ok(small.known && small.estimate && big.known && big.estimate);
  assert.ok(small.lo >= 0.05, "a floor: even a small answer is a file");
  assert.ok(big.hi > small.hi && big.lo > small.lo);
  assert.match(big.note ?? "", /usually 5 seconds to 1½ minutes/);
  assert.match(big.note ?? "", /sometimes busy/);
  assert.match(big.note ?? "", /square km asked for/);
  // Roads look 0.05 degrees beyond the edge, so they ask for more ground than lakes do.
  assert.ok(areaKm2(MONTANA, 0.05) > areaKm2(MONTANA, 0));
  const roads = sizeOf(byId("osm-roads"), { area: MONTANA });
  assert.ok(roads.hi > big.hi * 0.9);
  assert.equal(sizeOf(byId("osm-roads"), { area: null }).known, false, "without an area nothing is claimed");
  assert.equal(overpassTimeWords([10, 180]), "usually 10 seconds to 3 minutes; the public map server is sometimes busy, so it can take a few minutes, and Logos asks again up to 3 times before it gives up");
});

test("a ticked road or lake is pressed, wanted and approved by its own id", () => {
  let sel = defaultSelection("eras", { state: null, offers, today: 2026 });
  sel = toggleOffer(sel, "osm-roads", offers);
  sel = toggleOffer(sel, "osm-lakes", offers);
  const items = pressItems(sel, offers, { state: null, area: MONTANA, host: "land" }).filter((i) => i.kind === "get");
  assert.deepEqual(items.map((i) => i.id).sort(), ["chirps3", "glo30", "osm-lakes", "osm-roads"]);
  const w = wantFor(items);
  assert.equal(w.roads, true);
  assert.equal(w.lakes, true);
  assert.equal(w.elevation, true);
  assert.ok(approvedFor(items).includes("osm-roads") && approvedFor(items).includes("osm-lakes"));
  const roadsOnly = items.filter((i) => i.id === "osm-roads");
  assert.deepEqual(wantFor(roadsOnly), { elevation: false, landCover: false, waterways: false, roads: true, lakes: false, rain: null });
  const plan: FetchPlanDto = { presses: [{ source: "osm-roads", title: "OpenStreetMap roads", license: "ODbL", bytes: null, estimate: true }, { source: "osm-lakes", title: "OpenStreetMap lakes", license: "ODbL", bytes: null, estimate: true }], totalBytes: 0, unknownCount: 2 };
  assert.deepEqual(approvedFromPlan(roadsOnly, plan), ["osm-roads"], "never more than was pressed");
  assert.ok(isOsmId("osm-roads") && isOsmId("osm-lakes") && !isOsmId("osm"));
});

test("the new-place page asks for them too, and a failed one is told in plain words", () => {
  const plan = { request: { fetch: [{ id: "osm-roads" }, { id: "osm-lakes" }] } } as never;
  const w = newPlaceWant(plan);
  assert.equal(w.roads, true);
  assert.equal(w.lakes, true);
  assert.equal(w.elevation, false);
  const card = failureCard({ id: "osm-roads", title: "Get roads" }, { reason: "the server did not answer" });
  assert.equal(card.title, "Roads could not be downloaded.");
  assert.match(card.text, /sometimes busy/);
  assert.equal(failureCard({ id: "osm-lakes", title: "Get lakes" }, {}).title, "Lakes could not be downloaded.");
});

test("once the folder holds the layers, the sources show as in the folder", () => {
  const layer = (name: string, source: string, file: string) => ({ name, kind: "x", group: null, era: null, file, basis: "observed", confidence: null, description: null, usedByModel: true, variants: [], source });
  const state = { layers: [layer("road-distance", "OpenStreetMap roads", "data/road-distance.asc"), layer("lakes", "OpenStreetMap lakes and water bodies", "data/lakes.asc")] } as unknown as WorldInfoWide;
  assert.equal(inFolder(byId("osm-roads"), state), true);
  assert.equal(inFolder(byId("osm-lakes"), state), true);
  assert.equal(inFolder(byId("glo30"), state), false);
  assert.equal(inFolder(byId("osm-roads"), null), false);
});

test("the old waterways entry stays a later source under its own id", () => {
  const w = CATALOG.sources.find((s) => s.id === "osm-waterways")!;
  assert.equal(w.status, "later");
  assert.equal(CATALOG.sources.some((s) => s.id === "osm"), false);
  assert.ok(PENAGUILA);
});
