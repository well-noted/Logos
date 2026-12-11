import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { parseHintDoc } from "../src/view3d/hintdoc";
import {
  buildNetwork, decodeAgentColumns, floorOrder, groupFloors, linkEnds, linkReporters, modelPositions, nodeRadius, nodeReporters, orderByKey,
  liftHeights, networkModes, partners, splitNetworkColumns, placeNodes, ringPositions, stackedFloors, topLinks, wordAt, type FloorFacts,
} from "../src/view3d/networklogic";

const facts = (totals: number[], keys?: (string | number)[], counts?: number[], groups?: (string | null)[]): FloorFacts[] =>
  totals.map((t, i) => ({ key: keys?.[i] ?? i, count: counts?.[i] ?? 1, total: t, group: groups?.[i] ?? null }));

test("floorOrder: the most weight at the bottom, the earliest value at the bottom, listed keeps the order", () => {
  assert.deepEqual(floorOrder(facts([10, 30, 20]), "weight"), [2, 0, 1]);
  assert.deepEqual(floorOrder(facts([0, 0, 0], [2001, 1998, 2000]), "value"), [2, 0, 1]);
  assert.deepEqual(floorOrder(facts([5, 6, 7]), "listed"), [0, 1, 2]);
  assert.deepEqual(floorOrder(facts([0, 0, 0], undefined, [4, 9, 4]), "links"), [1, 0, 2], "most links at the bottom; a tie keeps the listed order");
  assert.deepEqual(floorOrder(facts([5, 5, 5], ["b", "a", "c"]), "value"), [1, 0, 2], "words sort alphabetically");
  assert.deepEqual(floorOrder(facts([1, 1], [10, 9]), "value"), [1, 0], "numbers sort as numbers, not as words");
});

test("floorOrder by group keeps a group together, groups in the order their first floor was listed, floors with no group last", () => {
  const f = facts([0, 0, 0, 0, 0], undefined, undefined, ["marine", "land", "marine", null, "land"]);
  // listed 0 marine, 1 land, 2 marine, 3 none, 4 land: bottom to top is floors 0, 2, 1, 4, 3, so floor 1 is at position 2, and so on.
  assert.deepEqual(floorOrder(f, "group"), [0, 2, 1, 4, 3]);
});

test("nodeRadius follows 0.1 + 0.36 sqrt(v / max) and never gives NaN", () => {
  assert.equal(nodeRadius(25110, 25110), 0.46);
  assert.equal(nodeRadius(0, 25110), 0.1);
  assert.equal(nodeRadius(-3, 10), 0.1);
  assert.equal(nodeRadius(NaN, 10), 0.1);
  assert.equal(nodeRadius(5, 0), 0.1);
  assert.equal(nodeRadius(30, 10), 0.46, "a value above the maximum does not grow past it");
  assert.ok(Math.abs(nodeRadius(2500, 10000) - 0.28) < 1e-12);
});

test("topLinks keeps the heaviest, ties in model order, and does not change what it is given", () => {
  const w = [5, 9, 5, 1, 9, 5];
  const ids = [0, 1, 2, 3, 4, 5];
  assert.deepEqual(topLinks(w, ids, 4), [1, 4, 0, 2]);
  assert.deepEqual(ids, [0, 1, 2, 3, 4, 5]);
  assert.deepEqual(topLinks(w, [3, 5, 2], 2), [2, 5]);
  assert.deepEqual(topLinks([NaN, 2], [0, 1], 5), [1, 0], "a weight that is not a number counts as 0");
  assert.deepEqual(topLinks(w, ids, 0), []);
});

test("groupFloors lists floors as they first appear, after declared ones, and leaves out links with no floor", () => {
  const g = groupFloors(["b", "a", null, "b", "c"], ["z"]);
  assert.deepEqual(g.map((f) => f.key), ["z", "b", "a", "c"]);
  assert.deepEqual(g.map((f) => f.links), [[], [0, 3], [1], [4]]);
  assert.deepEqual(groupFloors([1998, 1999, 1998]).map((f) => f.links), [[0, 2], [1]]);
});

test("partners counts distinct neighbors over every layer, not links, and not a link to itself", () => {
  // 0-1 on two floors, 0-2, 1-1 (a loop).
  const p = partners([0, 0, 0, 1], [1, 1, 2, 1], 4);
  assert.deepEqual([...p], [2, 1, 1, 0]);
  assert.deepEqual([...partners([0, 0, 0, 1], [1, 1, 2, 1], 4, [2])], [1, 0, 1, 0], "only the links asked for");
  assert.deepEqual([...partners([0], [9], 2)], [0, 0], "an end that is not a node counts for nothing");
});

test("ringPositions puts nodes on a circle in the order given; modelPositions keeps the model's shape in one scale", () => {
  const r = ringPositions([2, 0, 1, 3], 4, 10);
  assert.ok(Math.abs(r.x[2] - 10) < 1e-12 && Math.abs(r.z[2]) < 1e-12, "the first is at angle 0");
  assert.ok(Math.abs(r.z[0] - 10) < 1e-12 && Math.abs(r.x[0]) < 1e-9, "a quarter round for the second");
  const m = modelPositions([0, 10, 5], [0, 5, 2.5], 10);
  assert.deepEqual([m.x[0], m.x[1], m.x[2]], [-10, 10, 0]);
  assert.deepEqual([m.z[0], m.z[1], m.z[2]], [5, -5, 0].map((v) => v + 0), "y of 5 over a span of 10 is a quarter of the box; north is away");
  const lone = modelPositions([NaN], [NaN], 10);
  assert.deepEqual([lone.x[0], lone.z[0]], [0, 0]);
});

test("orderByKey puts the largest first, ties in model order, a key that is not a number last", () => {
  assert.deepEqual(orderByKey([3, NaN, 7, 3]), [2, 0, 3, 1]);
});

// ------------------------------------------------------------------ the host's bytes (a fixture the Rust test writes too)

const HEX = readFileSync("tests/fixtures/agent-columns-links.hex", "utf8").replace(/\s+/g, "");
const bytes = () => {
  const b = new Uint8Array(HEX.length / 2);
  for (let i = 0; i < b.length; i++) b[i] = parseInt(HEX.slice(i * 2, i * 2 + 2), 16);
  return b.buffer;
};

test("the host's columns decode: ends, breed, directed, a number column with a gap, and a word column", () => {
  const c = decodeAgentColumns(bytes());
  assert.equal(c.kind, "links");
  assert.equal(c.count, 3);
  assert.equal(c.ticks, 4);
  assert.deepEqual([...c.end1], [0, 0, 1]);
  assert.deepEqual([...c.end2], [1, 2, 2]);
  assert.deepEqual([...c.breed], [1, 0, 2]);
  assert.deepEqual([...c.directed], [1, 0, 0]);
  const pounds = c.columns[0];
  assert.ok(pounds.kind === "num");
  if (pounds.kind === "num") { assert.equal(pounds.values[0], 10.5); assert.ok(Number.isNaN(pounds.values[1])); assert.equal(pounds.values[2], 7); }
  assert.deepEqual([wordAt(c.columns[1], 0), wordAt(c.columns[1], 1), wordAt(c.columns[1], 2)], ["a", "b", "a"]);
});

// ------------------------------------------------------------------ a small multiplex model, built from the hint lines

function multiplex(extraHints = "") {
  const doc = parseHintDoc(["; @view3d-network of=households floors=breed weight=pounds size=given order=group", '; @view3d-floor beluga-links "Beluga" #1b6fb0 marine', '; @view3d-floor help-links "Cash and equipment" help', extraHints].join("\n"));
  assert.ok(doc.network);
  const hint = doc.network!;
  // Four nodes with who 10..13, three beluga links (10→11 heavy, 11→12, 12→10) and two help links (10→13, 13→10), one link to a node not listed.
  const nodes = { kind: "turtles" as const, count: 4, ticks: 3, who: Float64Array.of(10, 11, 12, 13), end1: new Float64Array(0), end2: new Float64Array(0), breed: new Uint16Array(0), directed: new Uint8Array(0),
    columns: [
      { kind: "num" as const, values: Float64Array.of(0, 4, 4, 0), error: null }, { kind: "num" as const, values: Float64Array.of(0, 0, 4, 4), error: null }, { kind: "num" as const, values: Float64Array.of(100, 0, 25, NaN), error: null }] };
  const links = { kind: "links" as const, count: 6, ticks: 3, who: new Float64Array(0), end1: Float64Array.of(10, 11, 12, 10, 13, 10), end2: Float64Array.of(11, 12, 10, 13, 10, 99), breed: Uint16Array.of(1, 1, 1, 2, 2, 1), directed: Uint8Array.of(1, 1, 1, 0, 0, 1),
    columns: [{ kind: "num" as const, values: Float64Array.of(50, 10, 20, 5, 5, 1), error: null }] };
  return buildNetwork({ nodes, links, xcol: 0, ycol: 1, sizeCol: 2, weightCol: 0, floorCol: -1, breeds: ["beluga-links", "help-links"], hint, floorHints: doc.floors });
}

test("buildNetwork puts links on one floor per breed, with the hints' labels, heaviest first, and counts what it dropped", () => {
  const net = multiplex();
  assert.equal(net.count, 4);
  assert.equal(net.dropped, 1);
  assert.deepEqual(net.floors.map((f) => f.key), ["beluga-links", "help-links"]);
  assert.deepEqual(net.floors.map((f) => f.label), ["Beluga", "Cash and equipment"]);
  assert.deepEqual(net.floors.map((f) => f.links), [[0, 2, 1], [3, 4]]);
  assert.deepEqual(net.floors.map((f) => f.total), [80, 10]);
  assert.deepEqual(net.floors.map((f) => f.directed), [true, false], "the beluga links all run one way; the help links do not");
});

test("partners of the small model: 10 has 11, 12 and 13; 11 has 10 and 12; 12 has 11 and 10; 13 has 10", () => {
  const net = multiplex();
  assert.deepEqual([...net.partners], [3, 2, 2, 1]);
});

test("the nodes' sizes are the model's own numbers, and a node with no size (NaN) is kept as NaN", () => {
  const net = multiplex();
  assert.deepEqual([net.sizes![0], net.sizes![2]], [100, 25]);
  assert.ok(Number.isNaN(net.sizes![3]));
  assert.equal(nodeRadius(net.sizes![3], 100), 0.1);
});

test("floors stack by the hint's order and default to the listed order for breeds", () => {
  const net = multiplex();
  assert.deepEqual(stackedFloors(net, null), [0, 1]);
  assert.deepEqual(stackedFloors(net, "weight"), [0, 1], "beluga carries 80, help 10");
  assert.deepEqual(stackedFloors(net, "links"), [0, 1].reverse().reverse());
});

test("floors by a link variable: numbers are numbers, the earliest at the bottom, and the label is the value itself", () => {
  const doc = parseHintDoc("; @view3d-network floors=year weight=amount");
  const nodes = { kind: "turtles" as const, count: 3, ticks: 0, who: Float64Array.of(0, 1, 2), end1: new Float64Array(0), end2: new Float64Array(0), breed: new Uint16Array(0), directed: new Uint8Array(0),
    columns: [{ kind: "num" as const, values: Float64Array.of(0, 1, 2), error: null }, { kind: "num" as const, values: Float64Array.of(0, 0, 1), error: null }] };
  const links = { kind: "links" as const, count: 4, ticks: 0, who: new Float64Array(0), end1: Float64Array.of(0, 1, 2, 0), end2: Float64Array.of(1, 2, 0, 2), breed: Uint16Array.of(0, 0, 0, 0), directed: Uint8Array.of(0, 0, 0, 0),
    columns: [{ kind: "num" as const, values: Float64Array.of(1, 2, 3, 4), error: null }, { kind: "cat" as const, index: Uint32Array.of(0, 1, 0, 0xffffffff), words: ["2001", "1998"], error: null }] };
  const net = buildNetwork({ nodes, links, xcol: 0, ycol: 1, sizeCol: -1, weightCol: 0, floorCol: 1, breeds: [], hint: doc.network!, floorHints: [] });
  assert.deepEqual(net.floors.map((f) => f.key), [2001, 1998]);
  assert.deepEqual(net.floors.map((f) => f.label), ["2001", "1998"]);
  assert.equal(net.byVariable, true);
  assert.deepEqual(stackedFloors(net, null), [1, 0], "value order: 1998 below 2001");
  assert.equal(net.sizes, null);
  assert.deepEqual(net.floors[0].links, [2, 0], "heaviest first");
});

test("the columns asked of the host follow the hint, and links with no hint lie on one floor", () => {
  const doc = parseHintDoc("; @view3d-network floors=year weight=amount size=pounds");
  assert.deepEqual(nodeReporters(doc.network!), ["xcor", "ycor", "pounds"]);
  assert.deepEqual(linkReporters(doc.network!), [{ text: "amount", kind: "num" }, { text: "year", kind: "cat" }]);
  assert.deepEqual(linkReporters(parseHintDoc("; @view3d-network floors=breed").network!), []);
  const n = multiplex();
  assert.ok(placeNodes(n, "model", 10).x.length === 4);
  const ring = placeNodes(n, "partners", 10);
  assert.ok(Math.abs(ring.x[0] - 10) < 1e-12, "the node with most partners is first on the ring");
  assert.deepEqual([...linkEnds([5, 6], [6, 5, 7], [5, 6, 5]).a], [1, 0, -1]);
});

test("liftHeights: 16 sqrt(v / max); nothing above 0 stands on the ground, with no NaN", () => {
  assert.deepEqual([...liftHeights([0, 25, 100], 16)], [0, 8, 16]);
  assert.deepEqual([...liftHeights([0, 0, 0])], [0, 0, 0]);
  assert.deepEqual([...liftHeights([NaN, -3, 4])], [0, 0, 16]);
});

test("a height key gives the lifted view; with no floors key it opens first, with one the floors do", () => {
  assert.deepEqual(networkModes(parseHintDoc("; @view3d-network floors=breed").network!), ["floors"]);
  assert.deepEqual(networkModes(parseHintDoc("; @view3d-network height=pounds-given weight=pounds").network!), ["lifted", "floors"]);
  assert.deepEqual(networkModes(parseHintDoc("; @view3d-network floors=breed height=h").network!), ["floors", "lifted"]);
});

test("the height column is read after the size column, and is null when the hint gives none", () => {
  const doc = parseHintDoc("; @view3d-network size=s height=h");
  assert.deepEqual(nodeReporters(doc.network!), ["xcor", "ycor", "s", "h"]);
  const nodes = { kind: "turtles" as const, count: 2, ticks: 0, who: Float64Array.of(0, 1), end1: new Float64Array(0), end2: new Float64Array(0), breed: new Uint16Array(0), directed: new Uint8Array(0),
    columns: [0, 1, 2, 3].map((k) => ({ kind: "num" as const, values: Float64Array.of(k, k + 10), error: null })) };
  const links = { kind: "links" as const, count: 0, ticks: 0, who: new Float64Array(0), end1: new Float64Array(0), end2: new Float64Array(0), breed: new Uint16Array(0), directed: new Uint8Array(0), columns: [] };
  const net = buildNetwork({ nodes, links, xcol: 0, ycol: 1, sizeCol: 2, heightCol: 3, weightCol: -1, floorCol: -1, breeds: [], hint: doc.network!, floorHints: [] });
  assert.deepEqual([...net.heights!], [3, 13]);
  const plain = buildNetwork({ nodes, links, xcol: 0, ycol: 1, sizeCol: -1, weightCol: -1, floorCol: -1, breeds: [], hint: parseHintDoc("; @view3d-network").network!, floorHints: [] });
  assert.equal(plain.heights, null);
});

test("a network read comes in three parts, the link breeds' names, the nodes' bytes and the links' bytes, and a length that does not fit is refused", () => {
  const names = new TextEncoder().encode('["a","b"]  ');
  const buf = new ArrayBuffer(16 + names.length + 5 + 3);
  const dv = new DataView(buf);
  dv.setBigUint64(0, 5n, true);
  dv.setBigUint64(8, BigInt(names.length), true);
  new Uint8Array(buf).set(names, 16);
  new Uint8Array(buf).set([1, 2, 3, 4, 5, 9, 9, 9], 16 + names.length);
  const { nodes, links, breeds } = splitNetworkColumns(buf);
  assert.deepEqual(breeds, ["a", "b"]);
  assert.deepEqual([...new Uint8Array(nodes)], [1, 2, 3, 4, 5]);
  assert.deepEqual([...new Uint8Array(links)], [9, 9, 9]);
  dv.setBigUint64(0, 99n, true);
  assert.throws(() => splitNetworkColumns(buf));
});

// The Alaska Mixed Economies model's own hint lines and link breeds (src/code.nls, src/alaska-layers.nls): 66 floors.
function alaska(extraBreeds: string[] = [], linksPerBreed = 1) {
  const doc = parseHintDoc(readFileSync("tests/fixtures/alaska-floor-hints.txt", "utf8"));
  const breeds = [...readFileSync("tests/fixtures/alaska-link-breeds.txt", "utf8").split(/\r?\n/).filter(Boolean), ...extraBreeds];
  const n = breeds.length * linksPerBreed;
  const nodes = { kind: "turtles" as const, count: 2, ticks: 1, who: Float64Array.of(0, 1), end1: new Float64Array(0), end2: new Float64Array(0), breed: new Uint16Array(0), directed: new Uint8Array(0),
    columns: [0, 1].map((k) => ({ kind: "num" as const, values: Float64Array.of(k, k), error: null })) };
  const links = { kind: "links" as const, count: n, ticks: 1, who: new Float64Array(0), end1: new Float64Array(n).fill(0), end2: new Float64Array(n).fill(1),
    breed: Uint16Array.from({ length: n }, (_, i) => 1 + (i % breeds.length)), directed: new Uint8Array(n).fill(1), columns: [{ kind: "num" as const, values: new Float64Array(n).fill(5), error: null }] };
  return { doc, breeds, net: buildNetwork({ nodes, links, xcol: 0, ycol: 1, sizeCol: -1, weightCol: 0, floorCol: -1, breeds, hint: doc.network!, floorHints: doc.floors }) };
}

test("the Alaska model's 66 floors all fit: the hint lines read whole, none is left out, and order=group keeps the groups together", () => {
  const { doc, net } = alaska();
  assert.equal(doc.network!.order, "group");
  assert.equal(doc.leftover.length, 0);
  assert.equal(doc.floors.length, 66);
  assert.equal(net.floors.length, 66);
  assert.equal(net.floorsCut, 0);
  const groups = stackedFloors(net, doc.network!.order).map((fi) => net.floors[fi].group);
  const runs = groups.filter((g, i) => i === 0 || g !== groups[i - 1]);
  assert.equal(new Set(runs).size, runs.length, "each group is one run of floors");
  assert.ok(net.floors.every((f) => f.label !== f.key), "every floor has the hint's label");
});

test("over the cap, the floors with the fewest links are left out and named, not the last ones listed", () => {
  const extra = Array.from({ length: 32 }, (_, i) => `extra-${i}`);
  const { net } = alaska(extra);
  assert.equal(net.floors.length, 96);
  assert.equal(net.floorsCut, 2);
  assert.deepEqual(net.floorsCutNames.length, 2);
  // Every floor has one link, so the tie goes to the later-listed ones: the last two extras, not Alaska's own last two.
  assert.deepEqual(net.floorsCutNames, ["extra-30", "extra-31"]);
  assert.ok(net.floors.some((f) => f.key === "smelt-trading"));
});
