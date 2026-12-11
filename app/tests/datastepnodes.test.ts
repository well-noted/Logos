// Nodes and the nearest-node rule: which nodes a layer or a source has, the nearest one (ties, edges), the words,
// and the user's stand-in choice.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  NODE_WORDS, buildPlanFor, defaultSelection, layerNodes, nearestNode, nodeDistance, nodeInUse, nodeUseWords, nodeYearText, nodesFor, nodesForLayer,
  offersFor, setStandIn, sourceNodes, type DataNode,
} from "../src/datastep/logic";
import { DUSTBOWL_WORLD, FETCHED_WORLD, PENAGUILA } from "../dev/app-harness/datastep-fixtures";

const T = 2026;
const offers = offersFor(PENAGUILA, "live");
const byId = (id: string) => offers.find((o) => o.id === id)!;
const wind = DUSTBOWL_WORLD.layers.find((l) => l.name === "wind")!;
const windNodes = layerNodes(wind, DUSTBOWL_WORLD);
const pt = (id: string, year: number, held: boolean): DataNode => ({ id, key: "x", kind: held ? "folder" : "catalog", from: year, to: year, year, yearText: String(year), label: id, held, offerId: null });

test("a folder layer's nodes: its own era and each variant (per layer)", () => {
  assert.deepEqual(windNodes.map((n) => [n.id, n.kind, n.from, n.held]), [["layer:wind@1935", "folder", 1935, true], ["layer:wind@2017", "variant", 2017, true]]);
  const census = DUSTBOWL_WORLD.layers.find((l) => l.name === "census")!;
  assert.deepEqual(layerNodes(census, DUSTBOWL_WORLD).map((n) => [n.from, n.to, n.yearText]), [[1930, 1940, "1930–40"]]);
});

test("a source's nodes (per source): an edition at its stop, a series over its years; none for what this build cannot get", () => {
  const g = sourceNodes(byId("glo30"), null, T);
  assert.deepEqual(g.map((n) => [n.id, n.key, n.kind, n.from, n.to, n.year, n.yearText, n.held]), [["offer:glo30", "glo30", "catalog", 2011, 2015, 2013, "2011–15", false]]);
  assert.deepEqual(sourceNodes(byId("chirps3"), null, T).map((n) => [n.from, n.to, n.yearText]), [[1981, 2025, "1981–2025"]]);
  assert.deepEqual(sourceNodes(byId("worldcover"), null, T), []);
  assert.equal(sourceNodes(byId("glo30"), FETCHED_WORLD, T)[0].kind, "folder", "fetched into the folder: held");
  assert.deepEqual(nodesFor(byId("glo30"), null, offers, T).map((n) => n.id), ["offer:glo30"]);
});

test("the Era view's nodes for a layer: the folder layer, the sources for its variable, the user's files; a series has none here", () => {
  assert.deepEqual(nodesForLayer("elevation", { state: null, offers, today: T }).map((n) => [n.id, n.key, n.kind]), [["offer:glo30", "elevation", "catalog"]]);
  const fetched = nodesForLayer("elevation", { state: FETCHED_WORLD, offers, today: T });
  assert.equal(fetched.length, 1, "the fetched copy is the folder layer, listed once");
  assert.deepEqual([fetched[0].kind, fetched[0].label, fetched[0].offerId], ["folder", "Copernicus DEM GLO-30", "glo30"]);
  assert.deepEqual(nodesForLayer("rain", { state: null, offers, today: T }), [], "rain keeps its own years; the thumb does not pick a rain node");
  const added = [{ name: "dem-1990.asc", kind: "Height", variable: "elevation", era: 1990, short: "1990 (yours)", source: "s", license: "l", attested: true }];
  const withFile = nodesForLayer("elevation", { state: null, offers, added, today: T });
  assert.deepEqual(withFile.map((n) => [n.kind, n.from]), [["user", 1990], ["catalog", 2011]]);
  assert.deepEqual(nodesFor(wind, DUSTBOWL_WORLD, [], T).map((n) => n.id), windNodes.map((n) => n.id));
});

test("the nearest node: inside, between, before the first, after the last", () => {
  const glo = sourceNodes(byId("glo30"), null, T);
  assert.deepEqual(nearestNode(2012, glo), { node: glo[0], distance: 0, exact: true, picked: false });
  assert.equal(nearestNode(1950, glo)!.distance, 61);
  assert.equal(nearestNode(1977, windNodes)!.node.from, 2017);
  assert.equal(nearestNode(1900, windNodes)!.node.from, 1935, "before the first: the first");
  assert.equal(nearestNode(1900, windNodes)!.distance, 35);
  assert.equal(nearestNode(T, windNodes)!.node.from, 2017, "after the last: the last");
  assert.equal(nearestNode(1935, windNodes)!.exact, true);
  assert.equal(nearestNode(1950, []), null);
  assert.equal(nodeDistance(2020, { from: 2011, to: 2015 }), 5);
});

test("ties: the node at or before the year (the earlier); for the same years, the one in the folder", () => {
  assert.equal(nearestNode(1976, windNodes)!.node.from, 1935, "1935 and 2017 are both 41 years away");
  assert.equal(nearestNode(1976, [...windNodes].reverse())!.node.from, 1935, "order does not matter");
  assert.equal(nearestNode(2000, [pt("get", 1990, false), pt("held", 1990, true)])!.node.id, "held");
  assert.equal(nearestNode(2000, [pt("held", 2010, true), pt("get", 1990, false)])!.node.id, "get", "before wins over held after");
});

test("the words: nearest with its distance, none when exact, 'nothing' with no node", () => {
  const glo = sourceNodes(byId("glo30"), null, T);
  assert.deepEqual(nodeUseWords(nearestNode(1950, glo), 1950, T), { line: "Using the data for 2011–15 (nearest available)", distance: "61 years from 1950" });
  assert.deepEqual(nodeUseWords(nearestNode(2010, glo), 2010, T), { line: "Using the data for 2011–15 (nearest available)", distance: "1 year from 2010" });
  assert.equal(nodeUseWords(nearestNode(2013, glo), 2013, T), null);
  assert.deepEqual(nodeUseWords(null, 1950, T), { line: NODE_WORDS.none, distance: null });
  assert.equal(NODE_WORDS.nearest("1935"), "Using the data for 1935 (nearest available)");
  assert.equal(NODE_WORDS.distance(3, "1935"), "3 years from 1935");
  assert.equal(nodeYearText(1981, 2025), "1981–2025");
  assert.equal(nodeYearText(2011, 2015), "2011–15");
});

test("the user's stand-in choice overrides the nearest; clearing it, or a node that is gone, goes back to the nearest", () => {
  const sel = defaultSelection("eras", { state: DUSTBOWL_WORLD, offers: [], today: T });
  const picked = setStandIn(sel, "wind", "layer:wind@1935");
  assert.deepEqual(picked, { ...sel, standIns: { wind: "layer:wind@1935" } }, "only standIns changes");
  const u = nodeInUse("wind", 2017, windNodes, picked)!;
  assert.deepEqual([u.node.from, u.picked, u.distance, u.exact], [1935, true, 82, false]);
  assert.deepEqual(nodeUseWords(u, 2017, T), { line: "Using the data for 1935 (your choice)", distance: "82 years from 2017" });
  assert.deepEqual(nodeUseWords(nodeInUse("wind", 1935, windNodes, picked), 1935, T), { line: "Using the data for 1935 (your choice)", distance: null });
  assert.equal(nodeInUse("wind", 2017, windNodes, sel)!.node.from, 2017, "no choice: the nearest");
  const cleared = setStandIn(picked, "wind", null);
  assert.deepEqual(cleared.standIns, {});
  assert.equal(nodeInUse("wind", 2017, windNodes, cleared)!.picked, false);
  assert.equal(nodeInUse("wind", 2017, windNodes, setStandIn(sel, "wind", "layer:wind@1999"))!.picked, false, "a stale id is ignored");
  assert.equal(nodeInUse("relief", 2017, windNodes, picked)!.picked, false, "per key: wind's choice is not relief's");
});

test("stand-in choices travel to Build; none: the request has no standIns field", () => {
  const sel = defaultSelection("eras", { state: null, offers, today: T });
  assert.equal("standIns" in buildPlanFor({ view: "eras", selection: sel, offers }).request, false);
  const plan = buildPlanFor({ view: "eras", selection: setStandIn(sel, "elevation", "offer:glo30"), offers });
  assert.deepEqual(plan.request.standIns, { elevation: "offer:glo30" });
});
