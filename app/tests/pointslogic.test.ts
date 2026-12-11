import { test } from "node:test";
import assert from "node:assert/strict";
import { parseHintDoc } from "../src/view3d/hintdoc";
import {
  decodeLists, fitBounds, groupCenters, groupOrder, groupPalette, hasSpace, measurePhrase, measureText, pointsAsks, shownTurns, timeHeight, turnLine, type ListsReply,
} from "../src/view3d/pointslogic";

const doc = parseHintDoc([
  "; @view3d-points x=view3d-x y=view3d-y z=view3d-z group=view3d-group label=view3d-label keep=40",
  '; @view3d-marker "topic" topic-x topic-y',
  '; @view3d-measure view3d-gap "gap to the turn before (measured)"',
].join("\n"));

test("the reporters asked for follow the hint, in a fixed order", () => {
  const a = pointsAsks(doc.points!, doc.markers, doc.measure!.reporter);
  assert.deepEqual(a.asks.map((x) => `${x.kind}:${x.text}`), ["nums:view3d-x", "nums:view3d-y", "nums:view3d-z", "words:view3d-group", "words:view3d-label", "nums:view3d-gap", "one:topic-x", "one:topic-y"]);
  assert.deepEqual(a.at.markers, [{ x: 6, y: 7, z: -1 }]);
  const bare = pointsAsks(parseHintDoc("; @view3d-points x=a y=b").points!, [], null);
  assert.deepEqual(bare.asks.map((x) => x.text), ["a", "b"]);
  assert.equal(bare.at.group, -1);
});

const reply = (extra: Partial<ListsReply> = {}): ListsReply => ({
  ticks: 3,
  columns: [
    { kind: "nums", values: [0.1, 0.5, null] }, { kind: "nums", values: [1, 2, 3] }, { kind: "nums", values: [0, 0, 0] },
    { kind: "words", values: ["A", "B", "A"] }, { kind: "words", values: ["A, turn 1", "B, turn 2", "A, turn 3"] },
    { kind: "nums", values: [0, 0.615, 0.2] }, { kind: "one", value: 1.5 }, { kind: "one", value: -2 },
  ],
  ...extra,
});

test("the model's lists become turns with the model's own numbers; a missing number is NaN and a lone marker is read", () => {
  const a = pointsAsks(doc.points!, doc.markers, doc.measure!.reporter);
  const d = decodeLists(reply(), a);
  assert.equal(d.problems.length, 0);
  const t = d.turns!;
  assert.equal(t.count, 3);
  assert.equal(t.x[1], 0.5);
  assert.ok(Number.isNaN(t.x[2]));
  assert.equal(t.measure![1], 0.615, "stored as the model gave it");
  assert.deepEqual(t.group, ["A", "B", "A"]);
  assert.deepEqual(d.markers, [{ x: 1.5, y: -2, z: 0 }]);
  assert.equal(hasSpace(t), false, "a third axis that never moves says nothing");
});

test("lists of different lengths are cut to the shortest and said so; a failed x leaves no turns", () => {
  const a = pointsAsks(doc.points!, doc.markers, doc.measure!.reporter);
  const r = reply();
  r.columns[3] = { kind: "words", values: ["A", "B"] };
  const d = decodeLists(r, a);
  assert.equal(d.turns!.count, 2);
  assert.match(d.problems[0], /not all the same length/);
  const bad = reply();
  bad.columns[0] = { error: "Nothing named VIEW3D-X" };
  const e = decodeLists(bad, a);
  assert.equal(e.turns, null);
  assert.match(e.problems[0], /Nothing named/);
});

test("a third axis that moves is offered as Meaning space", () => {
  const a = pointsAsks(doc.points!, doc.markers, doc.measure!.reporter);
  const r = reply();
  r.columns[2] = { kind: "nums", values: [0.2, -0.4, 0.9] };
  assert.equal(hasSpace(decodeLists(r, a).turns), true);
  assert.equal(hasSpace(null), false);
});

test("which turns are shown, and how high each stands (spec 5.2)", () => {
  assert.deepEqual(shownTurns(100, 40), { first: 61, last: 100 });
  assert.deepEqual(shownTurns(10, 40), { first: 1, last: 10 });
  assert.deepEqual(shownTurns(10, 0), { first: 1, last: 10 });
  assert.deepEqual(shownTurns(0, 40), { first: 1, last: 0 });
  assert.equal(timeHeight(61, 100, 40), 0);
  assert.equal(timeHeight(100, 100, 40), 26);
  assert.equal(timeHeight(10, 10, 0), 13);
  assert.equal(timeHeight(40, 40, 0), 26, "with all kept and 40 turns the span is 40");
});

test("measured numbers show two decimals and a tie goes away from zero, while the stored number is untouched", () => {
  assert.equal(measureText(0.615), "0.62");
  assert.equal(measureText(0.614999), "0.61");
  assert.equal(measureText(-0.615), "-0.62");
  assert.equal(measureText(0), "0.00");
  assert.equal(measureText(1), "1.00");
  assert.equal(measureText(NaN), "no value");
  assert.equal(measureText(1234.5678), "1234.57");
});

test("a group's center is the mean of its last 5 shown turns, and speakers keep their order", () => {
  const a = pointsAsks(parseHintDoc("; @view3d-points x=a y=b group=g").points!, [], null);
  const n = 12;
  const r: ListsReply = { ticks: n, columns: [
    { kind: "nums", values: Array.from({ length: n }, (_, i) => i) }, { kind: "nums", values: Array.from({ length: n }, (_, i) => 2 * i) },
    { kind: "words", values: Array.from({ length: n }, (_, i) => (i % 2 ? "B" : "A")) },
  ] };
  const t = decodeLists(r, a).turns!;
  assert.deepEqual(groupOrder(t), ["A", "B"]);
  const c = groupCenters(t, 1, 12);
  const A = c.find((x) => x.group === "A")!;
  assert.deepEqual(A.turns, [3, 5, 7, 9, 11], "the last five turns of A, counted from 1");
  assert.equal(A.x, (2 + 4 + 6 + 8 + 10) / 5);
  assert.equal(A.y, 2 * A.x);
  const early = groupCenters(t, 1, 4).find((x) => x.group === "B")!;
  assert.deepEqual(early.turns, [2, 4]);
  assert.deepEqual(groupCenters({ ...t, group: null }, 1, 4), []);
});

test("the fit keeps one scale on every axis, centers the shown turns, and copes with one point", () => {
  const a = pointsAsks(parseHintDoc("; @view3d-points x=a y=b").points!, [], null);
  const t = decodeLists({ ticks: 3, columns: [{ kind: "nums", values: [0, 10, 5] }, { kind: "nums", values: [0, 2, 1] }] }, a).turns!;
  const f = fitBounds(t, 1, 3, false, 10);
  assert.equal(f.cx, 5);
  assert.equal(f.cy, 1);
  assert.equal(f.scale, (2 * 10 * 0.9) / 10);
  const one = fitBounds(t, 2, 2, false, 10);
  assert.equal(one.cx, 10);
  assert.ok(one.scale > 0 && Number.isFinite(one.scale));
});

test("the live line says who spoke, the model's own text, and the measured number once", () => {
  const a = pointsAsks(doc.points!, doc.markers, doc.measure!.reporter);
  const t = decodeLists(reply(), a).turns!;
  assert.equal(turnLine(t, 1, "gap to the turn before (measured)"), "B, turn 2, gap to the turn before 0.62 (measured)");
  assert.equal(turnLine(t, 1, "gap"), "B, turn 2, gap 0.62");
  assert.equal(turnLine(t, 0, "gap"), "A, turn 1", "the first turn has no turn before it");
  const withNumber = { ...t, label: ["", "B, turn 2, gap 0.62", ""] };
  assert.equal(turnLine(withNumber, 1, "gap"), "B, turn 2, gap 0.62");
  assert.equal(measurePhrase(null, 0.615), "measure 0.62");
  const plain = decodeLists({ ticks: 2, columns: [{ kind: "nums", values: [1, 2] }, { kind: "nums", values: [1, 2] }] }, pointsAsks(parseHintDoc("; @view3d-points x=a y=b").points!, [], null)).turns!;
  assert.equal(turnLine(plain, 1, null), "turn 2");
});

test("each speaker gets a color of their own, six apart before any repeats", () => {
  for (const dark of [true, false]) {
    const p = groupPalette(dark);
    assert.equal(new Set(p).size, 6);
    assert.ok(p.every((c) => /^#[0-9a-f]{6}$/.test(c)));
  }
});
