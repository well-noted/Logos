// Canals for the public view: found from the model's patch variables, drawn as ribbons that follow the water.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DRY_CANAL, arrowShapes, rippleShapes, streakShapes, unitHash, canalNameSpot, intakeStubs, intakes, nearestRiver, tails, buildRibbons, canalColor, canalPaths, halfWidth, smoothCanal } from "../src/landscape/water";

test("canals are found from the canal number and the place along it, head gate first", () => {
  // A 5 by 3 world. Canal 1 runs along the top row from the right (place 0) to the left; canal 2 has two patches in the bottom row.
  const w = 5;
  const canal = Float32Array.from([1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 2, 2, 0, 0, 0]);
  const order = Float32Array.from([4, 3, 2, 1, 0, -1, -1, -1, -1, -1, 0, 1, -1, -1, -1]);
  const flow = Float32Array.from([1, 1.5, 2, 2.5, 3, 0, 0, 0, 0, 0, 0.5, 0, 0, 0, 0]);
  const c = canalPaths(canal, order, flow, w);
  assert.equal(c.length, 2);
  assert.deepEqual(c[0].pts, [[4, 0], [3, 0], [2, 0], [1, 0], [0, 0]], "from the head gate");
  assert.deepEqual(c[0].flow, [3, 2.5, 2, 1.5, 1]);
  assert.deepEqual(c[1].pts, [[0, 2], [1, 2]]);
  assert.deepEqual(c[1].flow, [0.5, 0]);
});

test("a patch off a canal's path, a one-patch canal and a model with no flow are handled", () => {
  const canal = Float32Array.from([1, 1, 3, 0]);
  const order = Float32Array.from([0, -1, 0, -1]);
  assert.equal(canalPaths(canal, order, null, 4).length, 0, "single patches are no canal");
  const c = canalPaths(Float32Array.from([1, 1, 0, 0]), Float32Array.from([0, 1, -1, -1]), null, 4);
  assert.deepEqual(c[0].flow, [1, 1], "without flow, every canal carries water");
  const dry = canalPaths(Float32Array.from([1, 1]), Float32Array.from([0, 1]), Float32Array.from([-9999, -3]), 2);
  assert.deepEqual(dry[0].flow, [0, 0], "no data or a negative flow is dry");
});

test("rounding the corners keeps the ends, the direction and the water", () => {
  const c = smoothCanal({ id: 1, pts: [[0, 0], [4, 0], [4, 4]], flow: [3, 2, 1] }, 2);
  assert.deepEqual(c.pts[0], [0, 0]);
  assert.deepEqual(c.pts[c.pts.length - 1], [4, 4]);
  assert.equal(c.pts.length, c.flow.length);
  assert.equal(c.flow[0], 3);
  assert.equal(c.flow[c.flow.length - 1], 1);
  for (let i = 1; i < c.flow.length; i++) assert.ok(c.flow[i] <= c.flow[i - 1] + 1e-9, "the water only decreases along this canal");
  assert.ok(c.pts.length > 3);
  // The corner at (4, 0) is cut: no point sits on it.
  assert.ok(!c.pts.some(([x, y]) => x === 4 && y === 0));
});

test("more water is a wider, deeper blue ribbon; no water is a thin brown ditch", () => {
  assert.ok(halfWidth(1, 4) < halfWidth(4, 4));
  assert.ok(halfWidth(0, 4) < halfWidth(0.01, 4));
  assert.deepEqual(canalColor(0, 4), DRY_CANAL);
  const pale = canalColor(0.1, 4), deep = canalColor(4, 4);
  assert.ok(deep[0] < pale[0] && deep[2] > deep[0], `${pale} to ${deep}`);
});

test("the ribbons have two vertices a point, a strip of triangles, a width from the water and the canal's direction in u", () => {
  const canals = [{ id: 1, pts: [[0, 0], [2, 0], [4, 0]] as [number, number][], flow: [4, 2, 1] }];
  const r = buildRibbons(canals, 2, 4);
  assert.equal(r.xz.length, 3 * 2 * 2);
  assert.equal(r.indices.length, 2 * 6);
  // Along x, so the two sides differ in z by twice the half-width; the first point has the most water, so the widest.
  const w0 = Math.abs(r.xz[1] - r.xz[3]), w2 = Math.abs(r.xz[9] - r.xz[11]);
  assert.ok(Math.abs(w0 - 2 * halfWidth(4, 4)) < 1e-6);
  assert.ok(w2 < w0);
  // u grows along the canal: 0, 1, 2 patterns of 2 patches over 4 patches.
  assert.deepEqual([r.uv[0], r.uv[4], r.uv[8]], [0, 1, 2]);
  assert.deepEqual([r.uv[1], r.uv[3]], [0, 1], "v across the ribbon");
  assert.deepEqual(Array.from(r.wet), [1, 1, 1, 1, 1, 1]);
  assert.ok(r.indices.every((i) => i < 6));
});

test("a dry stretch shows no arrows and has the ditch color", () => {
  const r = buildRibbons([{ id: 1, pts: [[0, 0], [1, 0]], flow: [2, 0] }], 3, 2);
  assert.deepEqual(Array.from(r.wet), [1, 1, 0, 0]);
  const dry = canalColor(0, 2).map((q) => q / 255);
  assert.ok(Math.abs(r.rgb[6] - dry[0]) < 1e-6);
  assert.equal(buildRibbons([]).indices.length, 0);
});

test("arrowheads sit along the canal's centerline, point the way the water runs, and turn with the canal", () => {
  // A canal from the east end (the head) to the west, with a bend: the arrowheads on the first leg point west, on the second leg south.
  const c = { id: 1, pts: [[20, 2], [10, 2], [10, 12]] as [number, number][], flow: [2, 2, 2] };
  const a = arrowShapes([c], 4, 1.2, 0);
  const arrows = a.fill.length / 12;
  assert.ok(arrows >= 4 && arrows <= 8, "one about every 4 patches along 20 patches");
  assert.equal(a.outline.length, a.fill.length, "an outline under each");
  for (let k = 0; k < arrows; k++) {
    const v = Array.from(a.fill.slice(k * 12, k * 12 + 12));
    const tip = [v[0], v[1]], notch = [v[4], v[5]];
    const dx = tip[0] - notch[0], dy = tip[1] - notch[1];
    const onFirst = notch[0] > 12; // the first leg runs along y = 2
    if (onFirst) { assert.ok(dx < 0 && Math.abs(dy) < 0.2, "west on the first leg"); assert.ok(Math.abs(v[3] - 2) < 0.7 && Math.abs(v[11] - 2) < 0.7, "wings either side of the line"); }
    if (notch[1] > 5) assert.ok(dy > 0 && Math.abs(dx) < 0.2, "south on the second leg");
  }
  const o = a.outline;
  const span = (xy: Float32Array) => Math.max(...Array.from(xy.slice(0, 12)).filter((_, i) => i % 2 === 1)) - Math.min(...Array.from(xy.slice(0, 12)).filter((_, i) => i % 2 === 1));
  assert.ok(span(o) > span(a.fill), "the outline is a little larger");
  // Sliding by a phase moves them along (downstream).
  const b = arrowShapes([c], 4, 1.2, 0.25);
  assert.ok(b.fill[0] < a.fill[0] - 0.5, "a quarter spacing on, the first arrowhead is a patch further west");
});

test("no arrowheads where the canal is dry, on intake stubs, or where there is nothing to draw", () => {
  const c = { id: 1, pts: [[20, 2], [10, 2], [0, 2]] as [number, number][], flow: [2, 1, 0] };
  const a = arrowShapes([c], 2, 1, 0);
  assert.ok(a.fill.length > 0);
  for (let i = 0; i < a.fill.length; i += 2) assert.ok(a.fill[i] > 8,  "none on the dry last stretch");
  assert.equal(arrowShapes([{ ...c, stub: true }], 2, 1, 0).fill.length, 0);
  assert.equal(arrowShapes([{ ...c, flow: [0, 0, 0] }], 2, 1, 0).fill.length, 0);
  assert.equal(arrowShapes([], 2, 1, 0).fill.length, 0);
});

test("a canal that carries water to its end says the water has spread into the fields; one that has run dry says where", () => {
  const wet = { id: 1, pts: [[30, 5], [20, 5], [10, 5]] as [number, number][], flow: [3, 2, 1] };
  const dry = { id: 2, pts: [[30, 20], [20, 20], [10, 20], [0, 20]] as [number, number][], flow: [3, 2, 0, 0] };
  const none = { id: 3, pts: [[5, 30], [1, 30]] as [number, number][], flow: [0, 0] };
  const t = tails([wet, dry, none]);
  assert.equal(t.length, 2, "a canal with no water has no mark");
  assert.equal(t[0].text, "Canal ends: water has spread into the fields");
  assert.deepEqual([t[0].px, t[0].py], [10, 5], "at its last patch");
  assert.equal(t[1].text, "Water runs out here: the canal beyond is dry");
  assert.deepEqual([t[1].px, t[1].py], [20, 20], "where the water stops");
  const two = tails([wet, { ...wet, id: 9, pts: [[30, 8], [20, 8], [12, 8]] as [number, number][] }]);
  assert.equal(two.length, 1);
  assert.equal(two[0].text, "Canal ends: water has spread into the fields (2 canals)");
});

test("the arrows run from the head gate to the end of the canal, whichever way that lies", () => {
  // The model's order starts at the head gate: here the head is the east end (the larger easting), as for a river that runs west.
  const w = 6;
  const canal = Float32Array.from([1, 1, 1, 1, 1, 1]);
  const order = Float32Array.from([5, 4, 3, 2, 1, 0]); // place 0 is the right-hand (east) patch
  const flow = Float32Array.from([1, 1.2, 1.4, 1.6, 1.8, 2]);
  const [c] = canalPaths(canal, order, flow, w);
  assert.deepEqual(c.pts[0], [5, 0], "the path starts at the east end, the head");
  const r = buildRibbons([smoothCanal(c, 2)], 2);
  const n = r.uv.length / 4;
  // The strip runs from east to west: x falls along it and u rises along it, so the chevron (which points along +u) points west.
  const xs = Array.from({ length: n }, (_, i) => r.xz[i * 4]);
  const us = Array.from({ length: n }, (_, i) => r.uv[i * 4]);
  for (let i = 1; i < n; i++) {
    assert.ok(xs[i] <= xs[i - 1] + 1e-6, "x falls from head to tail");
    assert.ok(us[i] >= us[i - 1] - 1e-9, "u rises from head to tail");
  }
  // And the other way round when the model puts the head at the west.
  const [d] = canalPaths(canal, Float32Array.from([0, 1, 2, 3, 4, 5]), flow, w);
  const r2 = buildRibbons([smoothCanal(d, 2)], 2);
  assert.ok(r2.xz[(r2.uv.length / 4 - 1) * 4] > r2.xz[0], "x rises from a west head to an east tail");
  // The water is greatest at the head and falls to the tail only if the model says so: the flow stays what it was given.
  assert.equal(c.flow[0], 2);
  assert.equal(c.flow[5], 1);
});

test("an intake at the edge of the view says so and which way the river lies; a head inside is a head gate", () => {
  const w = 20, h = 20;
  const canals = [
    { id: 1, pts: [[19, 5], [10, 5]] as [number, number][], flow: [2, 1] }, // the head at the east edge
    { id: 2, pts: [[10, 10], [5, 12]] as [number, number][], flow: [2, 1] }, // inside
    { id: 3, pts: [[0, 8], [8, 9]] as [number, number][], flow: [2, 1] }, // the west edge
  ];
  const [a, b, c] = intakes(canals, w, h, "Salt River");
  assert.equal(a.atEdge, true);
  assert.equal(a.text, "Water enters here (from the Salt River, upstream to the east of this view)");
  assert.equal(b.atEdge, false);
  assert.equal(b.text, "Water enters here (from the Salt River)");
  assert.match(c.text, /upstream to the west of this view/);
  assert.equal(intakes([canals[1]], w, h, null)[0].text, "Water enters here (from the river)");
  assert.equal(intakes([canals[0]], w, h, "the Gila")[0].text, "Water enters here (from the Gila, upstream to the east of this view)", "no doubled article");
  assert.deepEqual([a.px, a.py], [19, 5], "at the head");
});

test("heads close together share one intake label, and far ones keep their own", () => {
  const w = 40, h = 40;
  const near = (x: number, y: number) => ({ id: 0, pts: [[x, y], [x - 5, y]] as [number, number][], flow: [2, 1] });
  const canals = [{ ...near(30, 10), id: 1 }, { ...near(30, 15), id: 2 }, { ...near(10, 30), id: 3 }];
  const out = intakes(canals, w, h, "Salt River");
  assert.equal(out.length, 2, "two heads 5 patches apart are one intake");
  assert.equal(out[0].text, "Water enters here (from the Salt River; 2 canals)");
  assert.deepEqual([out[0].px, out[0].py], [30, 12.5], "at the middle of the group");
  assert.equal(out[1].text, "Water enters here (from the Salt River)");
});

test("an intake is joined to the nearest river cell the model has, with dashes, and not to a faint thread or a far river", () => {
  const w = 20, h = 10;
  const river = new Float32Array(w * h);
  for (let y = 0; y < h; y++) river[y * w + 2] = 1; // a river down column 2
  river[5 * w + 14] = 0.3; // a faint thread, not river
  const near = nearestRiver(river, w, 8, 5)!;
  assert.deepEqual([near.x, near.y], [2, 5], "the strong river, not the thread beside the head");
  assert.equal(near.d, 6);
  assert.equal(nearestRiver(new Float32Array(w * h).fill(0.3), w, 1, 1), null, "no river cell: nothing");
  const canal = { id: 1, pts: [[8, 5], [10, 5]] as [number, number][], flow: [2, 1] };
  const stubs = intakeStubs([canal], river, w, 10, 500);
  const dashes = stubs.filter((s) => s.stub), guides = stubs.filter((s) => s.guide);
  assert.ok(dashes.length >= 2 && dashes.every((s) => s.pts.length === 2));
  assert.deepEqual(dashes[0].pts[0], [8, 5], "the first dash starts at the head");
  const lastEnd = dashes[dashes.length - 1].pts[1];
  assert.ok(lastEnd[0] > 2 && lastEnd[0] < 4, "and the last ends by the river");
  assert.equal(guides.length, 1, "one guide for the arrowheads");
  assert.deepEqual(guides[0].pts, [[2, 5], [8, 5]], "from the river to the head gate");
  assert.equal(intakeStubs([canal], river, w, 100, 500).length, 0, "6 patches of 100 m is 600 m: too far for a stub");
  assert.equal(intakeStubs([{ ...canal, pts: [[2, 5], [4, 5]] }], river, w, 10, 500).length, 0, "a head on the river needs none");
  const r = buildRibbons([...stubs, canal]);
  assert.ok(r.wet.slice(0, dashes.length * 4).every((x) => x === 0), "no arrows on the dashes");
  assert.equal(r.xz.length / 4, dashes.length * 2 + 2, "the guide is not drawn as a ribbon");
});

test("a head far from any river the model has says the course is not in the data", () => {
  const w = 40, h = 40;
  const canals = [{ id: 1, pts: [[20, 20], [15, 20]] as [number, number][], flow: [2, 1] }];
  const far = intakes(canals, w, h, "Salt River", 3, 8, () => 900);
  assert.equal(far[0].text, "Water enters here (from the Salt River)");
  assert.equal(far[0].note, "Intake: river's course here is uncertain");
  const near = intakes(canals, w, h, "Salt River", 3, 8, () => 120);
  assert.equal(near[0].text, "Water enters here (from the Salt River)");
  assert.equal(near[0].note, null, "a near river needs no note");
  const edge = intakes([{ id: 2, pts: [[39, 20], [30, 20]] as [number, number][], flow: [2, 1] }], w, h, "Salt River", 3, 8, () => Infinity);
  assert.equal(edge[0].text, "Water enters here (from the Salt River, upstream to the east of this view)");
  assert.equal(edge[0].note, "Intake: river's course here is uncertain");
});

test("arrowheads farther along the view are larger and wider apart, so they look alike on screen", () => {
  const c = { id: 1, pts: [[100, 5], [0, 5]] as [number, number][], flow: [1, 1] };
  const even = arrowShapes([c], 4, 1, 0);
  const far = arrowShapes([c], 4, 1, 0, (x) => (x < 50 ? 2 : 1)); // the western half is twice as far
  const heads = (a: { fill: Float32Array }) => a.fill.length / 12;
  assert.ok(heads(far) < heads(even), "wider apart in the distance, so fewer in all");
  const widthAt = (a: { fill: Float32Array }, west: boolean) => {
    let best = 0;
    for (let k = 0; k < heads(a); k++) {
      const v = Array.from(a.fill.slice(k * 12, k * 12 + 12));
      const x = v[4];
      if ((x < 50) !== west) continue;
      best = Math.max(best, Math.abs(v[3] - v[11]));
    }
    return best;
  };
  assert.ok(widthAt(far, true) > widthAt(far, false) * 1.8, "twice the size in the distance");
  assert.ok(Math.abs(widthAt(even, true) - widthAt(even, false)) < 1e-6, "even with no scale");
});

test("a short canal still gets a few arrowheads, so no canal looks unmarked", () => {
  const short = { id: 1, pts: [[10, 5], [0, 5]] as [number, number][], flow: [1, 1] };
  const a = arrowShapes([short], 100, 1, 0);
  assert.ok(a.fill.length / 12 >= 3, "at least three on a canal 10 patches long, though the spacing is 100");
  assert.equal(arrowShapes([short], 100, 1, 0, undefined, 1).fill.length / 12 >= 1, true);
  const dry = { ...short, flow: [0, 0] };
  assert.equal(arrowShapes([dry], 100, 1, 0).fill.length, 0, "none on a dry canal");
});

test("a canal's name sits beside it, a few patches off the line, on the north side", () => {
  const east = { id: 1, pts: [[30, 10], [20, 10], [10, 10]] as [number, number][], flow: [1, 1, 1] };
  const a = canalNameSpot(east);
  assert.ok(Math.abs(a.px - 20) < 1.5 && a.py < 10 - 2.5, "above the middle of an east-west canal");
  const west = { ...east, pts: [[10, 10], [20, 10], [30, 10]] as [number, number][] };
  assert.ok(canalNameSpot(west).py < 10 - 2.5, "north whichever way the canal runs");
  const south = { id: 2, pts: [[10, 0], [10, 10], [10, 20]] as [number, number][], flow: [1, 1, 1] };
  const b = canalNameSpot(south);
  assert.ok(b.px < 10 - 2.5 && Math.abs(b.py - 10) < 1.5, "west of a north-south canal");
});

test("an intake group gets the note when any one of its heads is far from the river", () => {
  const w = 60, h = 60;
  const canals = [
    { id: 1, pts: [[30, 30], [20, 30]] as [number, number][], flow: [2, 1] },
    { id: 2, pts: [[30, 38], [20, 38]] as [number, number][], flow: [2, 1] },
    { id: 3, pts: [[33, 34], [20, 34]] as [number, number][], flow: [2, 1] },
  ];
  const out = intakes(canals, w, h, "Salt River", 3, 20, (_x, y) => (y > 37 ? 900 : 50));
  assert.equal(out.length, 1, "three heads within 20 patches are one intake");
  assert.equal(out[0].text, "Water enters here (from the Salt River; 3 canals)");
  assert.equal(out[0].note, "Intake: river's course here is uncertain", "one head is far");
});

test("a canal always looks like water: the ribbon is at least half a patch each side and never pale", () => {
  assert.ok(halfWidth(0.01, 4) >= 0.55);
  assert.ok(canalColor(0.01, 4)[2] > 195 && canalColor(0.01, 4)[0] < 110, "a clear blue even with little water");
  assert.ok(halfWidth(4, 4) <= 2.2);
});

test("the water is seen to come in from the river: arrowheads slide along the intake from the river to the head gate", () => {
  const w = 20, h = 10;
  const river = new Float32Array(w * h);
  for (let y = 0; y < h; y++) river[y * w + 2] = 1;
  const canal = { id: 1, pts: [[12, 5], [20, 5]] as [number, number][], flow: [2, 2] };
  const stubs = intakeStubs([canal], river, w, 10, 500);
  const a = arrowShapes(stubs, 100, 1, 0);
  const heads = a.fill.length / 12;
  assert.ok(heads >= 2, "the guide gets arrowheads");
  // The guide runs from the river (x = 2) toward the canal's head (x = 12): the arrowheads point east, away from the river.
  for (let k = 0; k < heads; k++) {
    const v = Array.from(a.fill.slice(k * 12, k * 12 + 12));
    assert.ok(v[0] - v[4] > 0 && v[4] > 1.5 && v[4] < 12, "pointing from the river toward the head, between them");
  }
  assert.equal(arrowShapes(stubs.filter((s) => s.stub), 100, 1, 0).fill.length, 0, "the dashes alone have none");
});

test("water drawn as light streaks that drift downstream, more and brighter where the water is strong, none where it is dry", () => {
  const canal = { id: 3, pts: [[100, 5], [50, 5], [0, 5]] as [number, number][], flow: [4, 2, 0] };
  const a = streakShapes([canal], 0, 0.1);
  const heads = a.xy.length / 12; // six vertices a streak
  assert.ok(heads > 10, "a canal 100 patches long has streaks");
  for (let i = 0; i < a.xy.length; i += 2) assert.ok(a.xy[i] > 46, "none on the dry half (x < 50 has no flow)");
  assert.equal(a.alpha.length, a.xy.length / 2);
  assert.equal(a.indices.length, heads * 12, "four triangles a streak");
  // Stronger water: more streaks and brighter ones than the thinning half.
  const upstream: number[] = [], downstream: number[] = [];
  for (let k = 0; k < a.xy.length / 12; k++) {
    const x = a.xy[k * 12 + 2];
    const peak = Math.max(a.alpha[k * 6 + 2], a.alpha[k * 6 + 3]);
    (x > 75 ? upstream : downstream).push(peak);
  }
  assert.ok(upstream.length > downstream.length, "more streaks where there is more water");
  const mean = (v: number[]) => v.reduce((n, x) => n + x, 0) / Math.max(1, v.length);
  assert.ok(mean(upstream) > mean(downstream), "and brighter ones");
  // They drift: a later time is a different picture.
  assert.notDeepEqual(Array.from(streakShapes([canal], 2, 0.1).xy), Array.from(a.xy));
  // The same picture every time: no random numbers, only a fixed hash.
  assert.deepEqual(Array.from(streakShapes([canal], 1.5, 0.1).xy), Array.from(streakShapes([canal], 1.5, 0.1).xy));
  assert.equal(streakShapes([{ ...canal, flow: [0, 0, 0] }], 0, 0.1).xy.length, 0, "a dry canal has none");
  assert.equal(streakShapes([{ ...canal, stub: true }], 0, 0.1).xy.length, 0, "and the dashes of a stub have none");
  const guide = streakShapes([{ id: -9, pts: [[2, 5], [12, 5]] as [number, number][], flow: [1, 1], guide: true }], 0, 0.1, 2);
  assert.ok(guide.xy.length > 0, "the intake's guide carries streaks from the river into the canal");
});

test("a streak is a line a pixel or two thick at any zoom, and the hash is steady", () => {
  const canal = { id: 1, pts: [[0, 5], [40, 5]] as [number, number][], flow: [3, 3] };
  const thick = (unit: number) => { const s = streakShapes([canal], 0, unit); return Math.abs(s.xy[1] - s.xy[3]); };
  assert.ok(thick(0.02) < thick(0.4), "wider in patches when zoomed out, so the same on the screen");
  assert.equal(unitHash(1, 2, 3), unitHash(1, 2, 3));
  assert.notEqual(unitHash(1, 2, 3), unitHash(1, 2, 4));
  for (let i = 0; i < 50; i++) { const h = unitHash(i, i * 3, 7); assert.ok(h >= 0 && h < 1); }
});

test("the river gets gentler ripples that drift the way it runs and stay on the river", () => {
  const w = 30, h = 6;
  const river = new Float32Array(w * h);
  for (let y = 1; y < 5; y++) for (let x = 0; x < w; x++) river[y * w + x] = 1;
  const r = rippleShapes(river, w, [-1, 0], 0, 0.1);
  assert.ok(r.xy.length / 12 >= 10 && r.xy.length / 12 <= 40, "a scatter of ripples");
  assert.ok(Math.max(...Array.from(r.alpha)) <= 0.4 && Math.max(...Array.from(r.alpha)) < 0.85 * 0.9, "gentler than a canal's streaks");
  for (let i = 1; i < r.xy.length; i += 2) assert.ok(r.xy[i] > -1 && r.xy[i] < h + 1, "along the river, not across the land");
  assert.equal(rippleShapes(new Float32Array(w * h), w, [-1, 0], 0, 0.1).xy.length, 0, "no river, no ripples");
  assert.equal(rippleShapes(river, w, [-1, 0], 3, 0.1).xy.length > 0, true);
});
