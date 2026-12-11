// The place search of the map step: matching, accents, ties, the size of the bundled list and the box around a place.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { allPlaces, boxAround, normalize, parsePlaces, placeLabel, searchPlaces } from "../src/placesearch/placesearch";
import { areaProblem } from "../src/newplace/placelogic";

const top = (q: string) => searchPlaces(q, 1)[0];

test("the places the journey needs are found, each by its name", () => {
  for (const [q, country] of [["Paris", "France"], ["Cairo", "Egypt"], ["Phoenix", "United States of America"], ["Nome", "United States of America"], ["Nairobi", "Kenya"]]) {
    const p = top(q!);
    assert.ok(p, q);
    assert.equal(p.name, q);
    assert.equal(p.country, country);
  }
});

test("case, accents and punctuation do not matter", () => {
  assert.equal(normalize("  São  Paulo "), "sao paulo");
  assert.equal(top("SAO PAULO")?.country, "Brazil");
  assert.equal(top("sao paulo")?.name, top("São Paulo")?.name);
  assert.equal(top("zurich")?.country, "Switzerland");
  assert.equal(top("malmo")?.country, "Sweden");
});

test("'saint' finds 'St.' and 'st' finds 'Saint'", () => {
  const names = searchPlaces("saint louis", 5).map((p) => p.name);
  assert.ok(names.includes("St. Louis"), names.join(", "));
  assert.ok(searchPlaces("st. lou", 5).some((p) => p.name === "St. Louis"));
  assert.equal(normalize("St. Petersburg"), normalize("Saint Petersburg"));
});

test("ties go to the larger place", () => {
  const r = searchPlaces("paris", 10);
  assert.equal(r[0]!.country, "France");
  const same = searchPlaces("san", 20).filter((p) => p.key.startsWith("san "));
  for (let i = 1; i < same.length; i++) assert.ok(same[i - 1]!.pop >= same[i]!.pop);
  // two places of the same name: the one with more people first
  const pl = parsePlaces("#countries\nA\nB\n#regions\nR\n#places\nSpringfield|0|0|40|-90|100\nSpringfield|0|1|10|10|500\n");
  assert.deepEqual(searchPlaces("springfield", 5, pl).map((p) => p.country), ["B", "A"]);
});

test("an exact name beats a longer name that starts with it, whatever the size", () => {
  const pl = parsePlaces("#countries\nA\n#regions\nR\n#places\nCairo Heights|0|0|1|1|9000000\nCairo|0|0|2|2|10\n");
  assert.equal(searchPlaces("cairo", 5, pl)[0]!.name, "Cairo");
});

test("a region or country can finish the query", () => {
  const r = searchPlaces("portland maine", 5);
  assert.ok(r.length > 0 && r[0]!.name === "Portland" && r[0]!.region === "Maine", JSON.stringify(r.map(placeLabel)));
  assert.ok(searchPlaces("nairobi kenya", 3).some((p) => p.name === "Nairobi"));
});

test("an empty or unmatched query gives nothing, and the list is cut to the limit", () => {
  assert.deepEqual(searchPlaces("   "), []);
  assert.deepEqual(searchPlaces("zzzzqqq"), []);
  assert.equal(searchPlaces("a", 8).length, 8);
});

test("the label names the place, its region and its country, without repeating the name", () => {
  assert.equal(placeLabel(top("nome")!), "Nome, Alaska, United States of America");
  assert.equal(placeLabel(top("nairobi")!), "Nairobi, Kenya");
});

test("the bundled list stays small and complete enough", () => {
  const bytes = readFileSync("../app/src/placesearch/places.txt").length;
  assert.ok(bytes < 400_000, `${bytes} bytes`);
  const all = allPlaces();
  assert.ok(all.length > 7000 && all.length < 20000, String(all.length));
  for (const p of all) {
    assert.ok(Number.isFinite(p.lat) && Math.abs(p.lat) <= 90 && Number.isFinite(p.lon) && Math.abs(p.lon) <= 180, p.name);
    assert.ok(p.country, p.name);
  }
});

test("the box around a place holds the place and is a box the map step accepts", () => {
  const checks = ["Paris", "Cairo", "Phoenix", "Nome", "Nairobi", "Tromso", "Honolulu", "Anchorage"];
  for (const q of checks) {
    const p = top(q);
    if (!p) continue;
    const b = boxAround(p);
    assert.ok(b.west < p.lon && p.lon < b.east && b.south < p.lat && p.lat < b.north, q);
    assert.equal(areaProblem(b), null, q);
  }
  const paris = boxAround(top("Paris")!);
  assert.ok(paris.east - paris.west > 0.3 && paris.north - paris.south >= 0.5 - 1e-9);
  // bigger cities get bigger boxes; far north the box widens in degrees of longitude but stays within the limit
  assert.ok(boxAround({ lat: 10, lon: 0, pop: 9e6 }).north - boxAround({ lat: 10, lon: 0, pop: 9e6 }).south > boxAround({ lat: 10, lon: 0, pop: 1e4 }).north - boxAround({ lat: 10, lon: 0, pop: 1e4 }).south);
  assert.equal(areaProblem(boxAround({ lat: 83.9, lon: 20, pop: 9e6 })), null);
  assert.equal(areaProblem(boxAround({ lat: -79.9, lon: 170, pop: 9e6 })), null);
  assert.equal(areaProblem(boxAround({ lat: 78, lon: 15, pop: 9e6 })), null);
});

test("a wheel notch zooms a modest step, a fast spin is capped, and the zoom stays within the map's limits", async () => {
  const { wheelStep, clampZoom } = await import("../src/placesearch/wheelzoom");
  assert.ok(Math.abs(wheelStep(-100) - 0.2) < 1e-9);
  assert.ok(wheelStep(-100) > 0 && wheelStep(100) < 0);
  assert.equal(wheelStep(-5000), 0.5);
  assert.equal(wheelStep(5000), -0.5);
  assert.equal(wheelStep(-3, 1), 0.096); // line mode: 16 px a line
  assert.equal(clampZoom(9, 0, 6), 6);
  assert.equal(clampZoom(-1, 0, 6), 0);
});

test("city names: big cities from far away, smaller towns closer, none overlapping, none outside the view", async () => {
  const { pickLabels, minPopAt } = await import("../src/placesearch/cityLabels");
  assert.ok(minPopAt(1) > minPopAt(4) && minPopAt(4) > minPopAt(7) && minPopAt(9) === 0);
  const pl = parsePlaces("#countries\nA\n#regions\nR\n#places\nBig|0|0|0|0|9000000\nBigNeighbor|0|0|0|0|8000000\nFar|0|0|0|0|7000000\nSmall|0|0|0|0|2000\n");
  const proj = (p: { name: string }) => (p.name === "Far" ? { x: 900, y: 50 } : p.name === "Small" ? { x: 300, y: 300 } : { x: 100 + (p.name === "Big" ? 0 : 5), y: 100 });
  const w = () => 40;
  const near = pickLabels(pl, 9, { w: 500, h: 400 }, proj, w).map((s) => s.place.name);
  assert.deepEqual(near, ["Big", "Small"]); // BigNeighbor overlaps Big; Far is off screen
  assert.deepEqual(pickLabels(pl, 1, { w: 500, h: 400 }, proj, w).map((s) => s.place.name), ["Big"]); // Small is below the zoom's limit
  assert.equal(pickLabels(pl, 9, { w: 500, h: 400 }, proj, w, 1).length, 1);
});
