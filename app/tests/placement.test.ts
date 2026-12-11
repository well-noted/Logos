// Where the walkthrough card goes (placement.ts): the rule on a grid of targets and windows, and
// specific layouts that stress placement. The rule: the card "never covers something it's trying to
// illustrate".
import { test } from "node:test";
import assert from "node:assert/strict";
import { capSizes, cardMaxHeight, inside, overlap, pad, placeCard, planMove, GLIDE_MS, MARGIN, type Rect } from "../src/walkthrough/placement";

const FULL = { w: 400, h: 300 }, COMPACT = { w: 340, h: 132 };
const sizes = { full: FULL, compact: COMPACT };
const VIEWPORTS: Record<string, Rect> = { wide: { x: 0, y: 34, w: 1440, h: 842 }, laptop: { x: 0, y: 34, w: 1024, h: 700 }, narrow: { x: 0, y: 34, w: 760, h: 842 } };
const KINDS: Record<string, { w: number; h: number }> = { button: { w: 120, h: 32 }, field: { w: 300, h: 60 }, panel: { w: 330, h: 520 }, wideChart: { w: 0.92, h: 330 }, full: { w: 1, h: 1 } };

function targetFor(v: Rect, kind: string, gx: number, gy: number): Rect {
  const k = KINDS[kind];
  const w = k.w <= 1 ? v.w * k.w : k.w, h = k.h <= 1 ? v.h * k.h : k.h;
  return { x: v.x + (v.w - w) * gx, y: v.y + (v.h - h) * gy, w, h };
}
const inner = (v: Rect) => ({ x: v.x + MARGIN, y: v.y + MARGIN, w: v.w - 2 * MARGIN, h: v.h - 2 * MARGIN });

// The grid: 3 windows x 5 kinds of target x 9 positions = 135 cases, each checked for the rules,
// without and then with neighbors around the target.
for (const [vn, v] of Object.entries(VIEWPORTS)) for (const kind of Object.keys(KINDS)) for (const gx of [0, 0.5, 1]) for (const gy of [0, 0.5, 1]) {
  test(`${vn} ${kind} at ${gx},${gy}`, () => {
    const t = targetFor(v, kind, gx, gy);
    const focus = kind === "wideChart" || kind === "full" ? { x: t.x + t.w * 0.45, y: t.y + t.h * 0.3, w: t.w * 0.12, h: t.h * 0.4 } : null;
    for (const withRoom of [false, true]) {
      const sz = withRoom ? { ...sizes, room: { h: 120 } } : sizes;
      const p = placeCard({ target: t, focus, viewport: v, sizes: sz });
      // Always on screen, so progress and controls stay reachable.
      assert.ok(inside(p, inner(v)) || p.mode === "sheet", `off screen: ${JSON.stringify(p)}`);
      // Never over what the step is about.
      if (focus) assert.equal(overlap(p, focus), 0, "covers the focus");
      // Never over the target, except inset (the target fills everything) or a sheet.
      if (p.mode === "beside" || p.mode === "dock" || p.mode === "room") assert.equal(overlap(p, pad(t, 8)) > 0 && p.mode !== "room", false, "covers the target");
      // Stable: asked again with its own result as prev, it stays put.
      assert.equal(placeCard({ target: t, focus, viewport: v, sizes: sz, prev: p }).slot, p.slot, "not stable");
    }
  });
}

test("a target at the bottom puts the card above it", () => {
  const p = placeCard({ target: { x: 300, y: 820, w: 800, h: 30 }, viewport: VIEWPORTS.wide, sizes });
  assert.equal(p.side, "above"); assert.equal(p.arrow!.side, "bottom");
});
test("a target at the right edge puts the card to its left", () => {
  assert.equal(placeCard({ target: { x: 1100, y: 140, w: 330, h: 700 }, viewport: VIEWPORTS.wide, sizes }).side, "left");
});
test("a wide chart with room below gets the card below", () => {
  assert.equal(placeCard({ target: { x: 20, y: 120, w: 1400, h: 330 }, viewport: VIEWPORTS.wide, sizes }).side, "below");
});
test("a chart that fills the window makes room: a strip below it, covering nothing", () => {
  const v = VIEWPORTS.wide;
  const p = placeCard({ target: { x: 10, y: 50, w: 1420, h: 810 }, viewport: v, sizes: { ...sizes, room: { h: 120 } } });
  assert.equal(p.mode, "room"); assert.equal(p.h, 120); assert.equal(p.w, v.w - 2 * MARGIN);
});
test("a small target whose focus fills the page makes room rather than cover the focus", () => {
  const v = VIEWPORTS.wide;
  const focus = { x: 300, y: 150, w: 1020, h: 560 };
  const p = placeCard({ target: { x: 300, y: 70, w: 100, h: 30 }, focus, viewport: v, sizes: { ...sizes, room: { h: 120 } } });
  assert.equal(overlap(p, focus) > 0 && p.mode !== "room", false, "covers the focus");
});
test("if the app can't make room, a compact card sits over the target's corner, away from the focus", () => {
  const focus = { x: 600, y: 300, w: 200, h: 300 };
  const p = placeCard({ target: { x: 10, y: 50, w: 1420, h: 810 }, focus, viewport: VIEWPORTS.wide, sizes: { ...sizes, room: { h: 120 } }, canMakeRoom: false });
  assert.equal(p.mode, "inset"); assert.ok(p.compact); assert.equal(overlap(p, focus), 0);
});
test("over the 3D view it goes inset to the free top-right corner when the rest is kept", () => {
  // The 3D view's own pieces (data-tour-keep): compass and key top-left, title top-center, the
  // player bar at the foot, the scale bottom-right.
  const v = VIEWPORTS.wide, t = { x: 0, y: 70, w: 1440, h: 806 };
  const keep = [{ x: 12, y: 80, w: 260, h: 300 }, { x: 520, y: 80, w: 400, h: 60 }, { x: 200, y: 800, w: 1040, h: 64 }, { x: 1300, y: 760, w: 130, h: 30 }];
  const p = placeCard({ target: t, avoid: keep, viewport: v, sizes: { ...sizes, room: { h: 120 } }, canMakeRoom: false });
  assert.equal(p.mode, "inset"); assert.equal(p.slot, "inset:top-right");
});
test("the card never lands under the pointer", () => {
  const v = VIEWPORTS.wide, t = { x: 600, y: 400, w: 120, h: 32 };
  const free = placeCard({ target: t, viewport: v, sizes });
  const pointer = { x: free.x + 40, y: free.y + 40 };
  const p = placeCard({ target: t, viewport: v, sizes, pointer });
  assert.ok(!(pointer.x >= p.x && pointer.x <= p.x + p.w && pointer.y >= p.y && pointer.y <= p.y + p.h));
});
test("it never covers the number badge or the app's own feedback", () => {
  const t = { x: 100, y: 200, w: 120, h: 32 }, badge = { x: 205, y: 188, w: 30, h: 30 }, msg = { x: 100, y: 246, w: 400, h: 60 };
  const p = placeCard({ target: t, viewport: VIEWPORTS.laptop, sizes, avoid: [badge, msg] });
  assert.equal(overlap(p, badge), 0); assert.equal(overlap(p, msg), 0);
});
test("it keeps its place for small gains, and moves when its place becomes forbidden", () => {
  const v = VIEWPORTS.wide, t = { x: 600, y: 300, w: 120, h: 32 };
  const p = placeCard({ target: t, viewport: v, sizes });
  assert.equal(placeCard({ target: { ...t, x: t.x + 6 }, viewport: v, sizes, prev: p }).slot, p.slot);
  const grown = { x: t.x, y: t.y, w: 120, h: 432 };
  assert.equal(overlap(placeCard({ target: grown, viewport: v, sizes, prev: p }), pad(grown, 8)), 0);
});
test("a tiny window falls back to something that doesn't cover the target", () => {
  const t = { x: 10, y: 250, w: 400, h: 60 };
  const p = placeCard({ target: t, viewport: { x: 0, y: 36, w: 420, h: 300 }, sizes });
  assert.equal(overlap(p, pad(t, 8)) > 0 && p.mode !== "inset" && p.mode !== "sheet", false);
});

// ---- layouts that stress card placement ---------------------------------------------

test("1. the card keeps off the step's neighbors: setup and go under New sweep…", () => {
  // The Interface: New sweep… in the Experiments panel, setup and go just below the panel's
  // button row, the view to the right.
  const v = VIEWPORTS.wide, t = { x: 70, y: 120, w: 110, h: 30 };
  const setupGo = { x: 340, y: 110, w: 180, h: 40 }, view = { x: 560, y: 110, w: 600, h: 600 }, sliders = { x: 340, y: 160, w: 200, h: 200 };
  const near = [setupGo, view, sliders];
  const p = placeCard({ target: t, near, viewport: v, sizes });
  for (const r of near) assert.equal(overlap(p, r), 0, `covers ${JSON.stringify(r)}: ${JSON.stringify(p)}`);
  assert.equal(p.covers, 0);
});
test("1. with no free spot for a full-page chart, the app makes room before covering a neighbor", () => {
  const v = VIEWPORTS.wide, t = { x: 12, y: 60, w: 1416, h: 600 }, table = { x: 12, y: 670, w: 1416, h: 190 };
  const p = placeCard({ target: t, near: [table], viewport: v, sizes: { ...sizes, room: { h: 120 } } });
  assert.equal(p.mode, "room");
});
test("1. a small target with no free spot covers as little of its neighbors as it can", () => {
  const v = VIEWPORTS.laptop, t = { x: 440, y: 300, w: 120, h: 32 };
  const left = { x: 12, y: 46, w: 400, h: 676 }, right = { x: 590, y: 46, w: 420, h: 676 };
  const p = placeCard({ target: t, near: [left, right], viewport: v, sizes });
  assert.equal(overlap(p, pad(t, 8)), 0);
  assert.ok(p.covers < 0.6 * FULL.w * FULL.h, `covers ${p.covers}`);
});
test("2. in a narrow window the card docks beside the target, not at the far top", () => {
  // 760 px: the results table in the lower half, its neighbors on both sides of the card's width.
  const v = VIEWPORTS.narrow, t = { x: 20, y: 520, w: 720, h: 200 };
  const chart = { x: 20, y: 120, w: 720, h: 260 };
  const p = placeCard({ target: t, near: [chart], viewport: v, sizes });
  assert.ok(p.y > v.y + v.h / 3, `docked far from the target: ${JSON.stringify(p)}`);
  assert.equal(overlap(p, pad(t, 8)), 0);
});
test("2. a narrow window with a target at the top keeps the card just below it", () => {
  const v = VIEWPORTS.narrow, t = { x: 20, y: 90, w: 720, h: 120 };
  const p = placeCard({ target: t, viewport: v, sizes });
  assert.ok(p.y - (t.y + t.h) < 60, JSON.stringify(p));
});
test("6. the card keeps a margin from the window's edges and the status bar", () => {
  // The viewport ends above the status bar; a dock at the bottom right stays MARGIN above it.
  const v = { x: 0, y: 34, w: 1440, h: 842 }, t = { x: 12, y: 46, w: 1000, h: 818 };
  const p = placeCard({ target: t, viewport: v, sizes, canMakeRoom: false });
  assert.ok(p.y + p.h <= v.y + v.h - MARGIN && p.x + p.w <= v.x + v.w - MARGIN, JSON.stringify(p));
});

test("4. one kind of move: it glides, the same every time, and fades only when the page changed", () => {
  const a = { x: 100, y: 100, w: 400, h: 300, slot: "below-start" };
  assert.equal(planMove(null, a).how, "appear");
  assert.equal(planMove(a, { ...a }).how, "stay");
  const near = planMove(a, { ...a, x: 300, slot: "right-start" }), far = planMove(a, { ...a, x: 1000, y: 600, slot: "dock:bottom-right" });
  assert.deepEqual(near, { how: "glide", ms: GLIDE_MS }); assert.deepEqual(far, near);
  assert.equal(planMove(a, { ...a, x: 1000, slot: "dock:bottom-right" }, { pageChanged: true }).how, "fade");
  assert.equal(planMove(a, { ...a, x: 300, slot: "right-start" }, { pointerInCard: true }).how, "hold");
  assert.equal(planMove(a, { ...a, x: 300, slot: "right-start" }, { typing: true }).how, "hold");
  assert.equal(planMove(a, { ...a, x: 300, slot: "right-start" }, { pointerInCard: true, prevForbidden: true }).how, "glide");
});

test("2. with neighbors all around the target, the card stays near it rather than docking far away", () => {
  // The Experiments button at the window's left edge, the Interface's widgets and view filling
  // the space beside it: the only free spot is the far top-right corner.
  const v = { x: 0, y: 34, w: 1280, h: 742 }, t = { x: 0, y: 160, w: 64, h: 56 };
  const near = [{ x: 70, y: 70, w: 230, h: 680 }, { x: 310, y: 70, w: 470, h: 470 }];
  const p = placeCard({ target: t, near, viewport: v, sizes });
  assert.ok(p.x < 640, `went far: ${JSON.stringify(p)}`);
  assert.equal(overlap(p, pad(t, 8)), 0);
});

test("3. the card never covers a control the step names, at any window size, even when that takes making room", () => {
  // The step "Press go to stop, move this slider, then press setup and go again" at a
  // laptop size: the slider is the target; setup and go sit just below it, the view to the right.
  for (const v of [VIEWPORTS.wide, VIEWPORTS.laptop, VIEWPORTS.narrow]) {
    const t = { x: 70, y: 100, w: 200, h: 50 }, setup = { x: 80, y: 200, w: 95, h: 40 }, go = { x: 180, y: 200, w: 95, h: 40 };
    const view = { x: 300, y: 100, w: v.w - 320, h: v.h - 130 }, sliders = { x: 70, y: 260, w: 220, h: 260 }, plot = { x: 70, y: 540, w: 220, h: 200 };
    const p = placeCard({ target: t, near: [setup, go, view, sliders, plot], must: [setup, go], viewport: v, sizes: { ...sizes, room: { h: 120 } } });
    for (const r of [setup, go]) assert.equal(overlap(p, pad(r, 4)), 0, `${JSON.stringify(v)} covers ${JSON.stringify(r)}: ${JSON.stringify(p)}`);
    assert.equal(overlap(p, pad(t, 8)), 0, "covers the target");
  }
});
test("3. with every spot covering a named control, a small target gets room made", () => {
  const v = VIEWPORTS.laptop, t = { x: 440, y: 300, w: 120, h: 32 };
  const left = { x: 12, y: 46, w: 400, h: 676 }, right = { x: 590, y: 46, w: 420, h: 676 };
  const p = placeCard({ target: t, near: [left, right], must: [left, right], viewport: v, sizes: { ...sizes, room: { h: 120 } } });
  assert.equal(p.mode, "room");
});

test("3. in a phone-width window the room strip is never taller than the window can spare", () => {
  const v = { x: 0, y: 34, w: 420, h: 740 }, t = { x: 12, y: 80, w: 396, h: 600 };
  const p = placeCard({ target: t, viewport: v, sizes: { full: { w: 396, h: 325 }, compact: { w: 340, h: 140 }, room: { h: 1100 } } });
  assert.notEqual(p.mode, "room");
  assert.ok(p.y >= v.y, `off the top: ${JSON.stringify(p)}`);
});

// Code checkpoints: a card as tall as the window must not start off screen or cover Apply.
test("a card is capped at 60% of the window, and a tall card stays on screen beside the editor without covering Apply", () => {
  assert.equal(cardMaxHeight(800), 480);
  assert.equal(cardMaxHeight(820), 492);
  assert.equal(cardMaxHeight(100), 160);
  for (const [name, v, apply, editor] of [
    ["1280x800", { x: 0, y: 34, w: 1280, h: 742 }, { x: 109, y: 120, w: 55, h: 30 }, { x: 202, y: 68, w: 700, h: 560 }],
    ["420x820", { x: 0, y: 34, w: 420, h: 762 }, { x: 20, y: 120, w: 55, h: 30 }, { x: 8, y: 160, w: 404, h: 420 }],
  ] as [string, Rect, Rect, Rect][]) {
    const tall = capSizes({ full: { w: Math.min(400, v.w - 24), h: 776 }, compact: { w: Math.min(340, v.w - 24), h: 748 } }, v.h + 58);
    assert.ok(tall.full.h <= cardMaxHeight(v.h + 58) && tall.compact.h <= cardMaxHeight(v.h + 58), `${name}: capped`);
    const p = placeCard({ target: editor, viewport: v, sizes: { ...tall, room: { h: 120 } }, must: [apply] });
    assert.ok(inside(p, inner(v)) || p.mode === "sheet", `${name}: off screen ${JSON.stringify(p)}`);
    assert.equal(overlap(p, pad(apply, 4)), 0, `${name}: covers Apply ${JSON.stringify(p)}`);
  }
});

test("the walkthrough card keeps its buttons in view: the nav sticks to the card's foot, and the strip card is capped", async () => {
  const { readFileSync } = await import("node:fs");
  const css = readFileSync(new URL("../src/walkthrough/walkthrough.css", import.meta.url), "utf8");
  assert.match(css, /\.wt-studio:not\(\.room\) \.wt-nav \{[^}]*position: sticky; bottom: 0/);
  assert.match(css, /\.wt-studio\.room \{ max-height: 45vh; overflow-y: auto/);
});
