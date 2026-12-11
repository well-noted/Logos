// Tidying the interface and placing a new widget: overlap-free and idempotent over random layouts.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_SIZE, GAP, MARGIN, defaultPosition, groupOf, overlaps, tidy, type LayoutWidget } from "../src/interface/widgetlayout";

const KINDS = ["button", "switch", "slider", "chooser", "input", "monitor", "plot", "output", "note"];

/** A small seeded generator, so a failing layout can be rerun. */
function rng(seed: number) {
  let s = seed >>> 0;
  return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; };
}
const between = (r: () => number, lo: number, hi: number) => lo + Math.floor(r() * (hi - lo + 1));

function randomLayout(seed: number, withView = true): LayoutWidget[] {
  const r = rng(seed);
  const ws: LayoutWidget[] = [];
  if (withView && r() < 0.9) ws.push({ index: 0, kind: "view", x: between(r, 0, 300), y: between(r, 0, 80), width: between(r, 150, 500), height: between(r, 150, 500) });
  const n = between(r, 0, 40);
  for (let i = 0; i < n; i++) {
    const kind = KINDS[between(r, 0, KINDS.length - 1)];
    ws.push({ index: ws.length, kind, x: between(r, 0, 900), y: between(r, 0, 900), width: between(r, 20, 320), height: between(r, 15, 260) });
  }
  if (r() < 0.2) ws.push({ index: ws.length, kind: "view3d", x: between(r, 0, 600), y: between(r, 0, 600), width: 200, height: 200 });
  return ws;
}

function apply(ws: LayoutWidget[], moves: { index: number; x: number; y: number }[]): LayoutWidget[] {
  const m = new Map(moves.map((v) => [v.index, v]));
  return ws.map((w) => (m.has(w.index) ? { ...w, x: m.get(w.index)!.x, y: m.get(w.index)!.y } : w));
}

function pairs(ws: LayoutWidget[]): [LayoutWidget, LayoutWidget][] {
  return ws.flatMap((a, i) => ws.slice(i + 1).map((b) => [a, b] as [LayoutWidget, LayoutWidget]));
}

test("tidy leaves no two widgets overlapping, over 400 random layouts", () => {
  for (let seed = 1; seed <= 400; seed++) {
    const ws = randomLayout(seed);
    const out = apply(ws, tidy(ws));
    // The view and the kinds tidy doesn't know stay where they were; they may overlap each other, nothing else may.
    for (const [a, b] of pairs(out)) {
      if (groupOf(a.kind) === "fixed" && groupOf(b.kind) === "fixed") continue;
      assert.equal(overlaps(a, b), false, `seed ${seed}: ${a.kind}#${a.index} and ${b.kind}#${b.index} overlap`);
    }
  }
});

test("tidy twice is the same as tidy once", () => {
  for (let seed = 1; seed <= 400; seed++) {
    const ws = randomLayout(seed);
    const once = apply(ws, tidy(ws));
    assert.deepEqual(tidy(once), [], `seed ${seed}`);
  }
});

test("tidy never moves the view, resizes anything, or makes a negative or fractional position", () => {
  for (let seed = 1; seed <= 200; seed++) {
    const ws = randomLayout(seed);
    for (const m of tidy(ws)) {
      const w = ws.find((x) => x.index === m.index)!;
      assert.notEqual(w.kind, "view");
      assert.equal(groupOf(w.kind) === "fixed", false);
      assert.ok(Number.isInteger(m.x) && Number.isInteger(m.y) && m.x >= 0 && m.y >= 0);
      assert.deepEqual(Object.keys(m).sort(), ["index", "x", "y"]);
    }
  }
});

test("with a selection only the selected widgets move, and they land clear of the rest", () => {
  for (let seed = 1; seed <= 400; seed++) {
    const ws = randomLayout(seed);
    const r = rng(seed * 7);
    const sel = new Set(ws.filter(() => r() < 0.3).map((w) => w.index));
    if (!sel.size) continue; // an empty selection means "all"
    const moves = tidy(ws, sel);
    for (const m of moves) assert.ok(sel.has(m.index), `seed ${seed}: moved an unselected widget`);
    const out = apply(ws, moves);
    for (const [a, b] of pairs(out)) {
      const moved = (w: LayoutWidget) => sel.has(w.index) && groupOf(w.kind) !== "fixed";
      if (!moved(a) && !moved(b)) continue;
      assert.equal(overlaps(a, b), false, `seed ${seed}: ${a.kind}#${a.index} and ${b.kind}#${b.index} overlap`);
    }
    assert.deepEqual(tidy(out, sel), [], `seed ${seed}: not idempotent on a selection`);
  }
});

test("a selection of just the view, or nothing tidyable, moves nothing", () => {
  const ws = randomLayout(5);
  const view = ws.find((w) => w.kind === "view");
  if (view) assert.deepEqual(tidy(ws, new Set([view.index])), []);
  assert.deepEqual(tidy([], null), []);
});

test("a typical interface: controls in a column, monitors under it, plots right of the view, notes under the view", () => {
  const ws: LayoutWidget[] = [
    { index: 0, kind: "view", x: 220, y: 10, width: 300, height: 300 },
    { index: 1, kind: "slider", x: 600, y: 500, width: 170, height: 50 },
    { index: 2, kind: "button", x: 400, y: 400, width: 90, height: 40 },
    { index: 3, kind: "button", x: 5, y: 700, width: 90, height: 40 },
    { index: 4, kind: "switch", x: 50, y: 300, width: 150, height: 40 },
    { index: 5, kind: "monitor", x: 700, y: 20, width: 100, height: 60 },
    { index: 6, kind: "plot", x: 10, y: 900, width: 230, height: 160 },
    { index: 7, kind: "plot", x: 300, y: 900, width: 230, height: 160 },
    { index: 8, kind: "note", x: 0, y: 1200, width: 150, height: 40 },
  ];
  const out = apply(ws, tidy(ws));
  const at = (i: number) => out[i];
  // Buttons first (the one that was higher first), side by side; then the switch, then the slider.
  assert.deepEqual([at(2).x, at(2).y, at(3).x, at(3).y], [MARGIN, MARGIN, MARGIN + 90 + GAP, MARGIN]);
  assert.deepEqual([at(4).x, at(4).y], [MARGIN, MARGIN + 40 + GAP]);
  assert.deepEqual([at(1).x, at(1).y], [MARGIN, MARGIN + 40 + GAP + 40 + GAP]);
  // The monitor sits under the column; the plots right of the view, level with its top; the note under the view.
  assert.ok(at(5).y >= at(1).y + 50 + GAP && at(5).x === MARGIN);
  assert.deepEqual([at(6).x, at(6).y], [220 + 300 + GAP, 10]);
  assert.deepEqual([at(7).x, at(7).y], [220 + 300 + GAP + 230 + GAP, 10]);
  assert.deepEqual([at(8).x, at(8).y], [220, 10 + 300 + GAP]);
  assert.deepEqual([at(0).x, at(0).y], [220, 10]);
});

test("a new widget goes below the last widget of its group", () => {
  const ws: LayoutWidget[] = [
    { index: 0, kind: "view", x: 220, y: 10, width: 300, height: 300 },
    { index: 1, kind: "button", x: 10, y: 10, width: 90, height: 40 },
    { index: 2, kind: "slider", x: 10, y: 60, width: 170, height: 50 },
  ];
  assert.deepEqual(defaultPosition("slider", ws), { x: 10, y: 120 });
  assert.deepEqual(defaultPosition("plot", ws), { x: 530, y: 10 });
  assert.deepEqual(defaultPosition("monitor", ws), { x: 10, y: 120 });
  assert.deepEqual(defaultPosition("output", ws), { x: 220, y: 320 });
  assert.deepEqual(defaultPosition("button", []), { x: MARGIN, y: MARGIN });
});

test("a new widget stays in the visible area, going to a new column when the one below won't fit", () => {
  const ws: LayoutWidget[] = [
    { index: 0, kind: "view", x: 220, y: 10, width: 300, height: 300 },
    { index: 1, kind: "slider", x: 10, y: 10, width: 170, height: 50 },
    { index: 2, kind: "slider", x: 10, y: 70, width: 170, height: 50 },
  ];
  const visible = { x: 0, y: 0, width: 800, height: 170 };
  const p = defaultPosition("slider", ws, visible);
  assert.equal(p.y + DEFAULT_SIZE.slider.height <= 170, true);
  assert.equal(ws.some((w) => overlaps({ ...p, ...DEFAULT_SIZE.slider }, w)), false);
});

test("a new widget never overlaps, over 400 random layouts, visible area or not", () => {
  for (let seed = 1; seed <= 400; seed++) {
    const ws = randomLayout(seed);
    const kind = KINDS[seed % KINDS.length];
    const visible = seed % 2 ? { x: 0, y: 0, width: 900, height: 600 } : null;
    const p = defaultPosition(kind, ws, visible);
    assert.ok(p.x >= 0 && p.y >= 0);
    for (const w of ws) assert.equal(overlaps({ ...p, ...DEFAULT_SIZE[kind] }, w), false, `seed ${seed}: new ${kind} over ${w.kind}#${w.index}`);
  }
});

test("negative coordinates never produce negative positions", () => {
  for (let seed = 1; seed <= 300; seed++) {
    const ws = randomLayout(seed).map((w) => (w.kind === "view" ? w : { ...w, x: w.x - 400, y: w.y - 400 }));
    const r = rng(seed * 3);
    const sel = seed % 2 ? new Set(ws.filter(() => r() < 0.3).map((w) => w.index)) : null;
    for (const m of tidy(ws, sel)) assert.ok(m.x >= 0 && m.y >= 0, `seed ${seed}`);
  }
});

test("a single selected widget: idempotent and clear of the others", () => {
  for (let seed = 1; seed <= 400; seed++) {
    const ws = randomLayout(seed);
    const pick = ws.find((w) => groupOf(w.kind) !== "fixed");
    if (!pick) continue;
    const sel = new Set([pick.index]);
    const out = apply(ws, tidy(ws, sel));
    const p = out.find((w) => w.index === pick.index)!;
    for (const w of out) if (w !== p) assert.equal(overlaps(p, w), false, `seed ${seed}`);
    assert.deepEqual(tidy(out, sel), []);
  }
});

test("a plot left of the view does not drag the plot area left", () => {
  const ws: LayoutWidget[] = [
    { index: 0, kind: "view", x: 220, y: 10, width: 300, height: 300 },
    { index: 1, kind: "plot", x: 10, y: 10, width: 200, height: 150 },
    { index: 2, kind: "plot", x: 700, y: 600, width: 230, height: 160 },
  ];
  const [m] = tidy(ws, new Set([2]));
  assert.deepEqual([m.x, m.y], [530, 10]);
});

test("a far-away unselected control does not push monitors off-screen", () => {
  const ws: LayoutWidget[] = [
    { index: 0, kind: "slider", x: 900, y: 5000, width: 170, height: 50 },
    { index: 1, kind: "monitor", x: 300, y: 300, width: 100, height: 60 },
  ];
  const [m] = tidy(ws, new Set([1]));
  assert.ok(m.y < 200, `monitor at ${m.y}`);
});

test("the column drops below a tall view in one step", () => {
  const ws: LayoutWidget[] = [
    { index: 0, kind: "view", x: 60, y: 0, width: 140, height: 2000 },
    { index: 1, kind: "slider", x: 500, y: 500, width: 170, height: 50 },
  ];
  const [m] = tidy(ws);
  assert.deepEqual([m.x, m.y], [MARGIN, 2000 + GAP]);
});

test("a new widget lands in a scrolled visible area", () => {
  const ws: LayoutWidget[] = [{ index: 0, kind: "slider", x: 10, y: 10, width: 170, height: 50 }];
  const p = defaultPosition("note", ws, { x: 2000, y: 2000, width: 400, height: 300 });
  assert.ok(p.x >= 2000 && p.y >= 2000);
});

test("a new widget of an unknown kind, among fractional coordinates, gets whole numbers and no overlap", () => {
  const ws = randomLayout(11).map((w) => ({ ...w, x: w.x + 0.4, y: w.y + 0.6 }));
  const p = defaultPosition("view3d", ws, null, { width: 200, height: 200 });
  assert.ok(Number.isInteger(p.x) && Number.isInteger(p.y));
  for (const w of ws) assert.equal(overlaps({ ...p, width: 200, height: 200 }, w), false);
});
