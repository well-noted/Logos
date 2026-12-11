// Where the walkthrough card goes: it jumps to whatever part of the screen is most appropriate, so it
// never covers something it is trying to illustrate. A pure function over rectangles, with no DOM, so
// tests/placement.test.ts can check it on a grid of cases. Rectangles are {x, y, w, h} in window
// pixels. docs/walkthroughs.md says what a step can name.
//
//   placeCard({ target, focus, avoid, near, soft, viewport, sizes, prev, pointer, context })
//
// target    the spotlit control (required)
// focus     the part the step is about, if smaller (the 100-sheep column of a chart)
// avoid     rectangles the card never covers: the step's number badge, the app's own feedback,
//           anything marked data-tour-keep
// near      the step's neighbors: the controls and content around the target the step talks
//           about or the user is likely to read next (setup and go, the view, the table). The
//           card keeps off them while it can; only when no free spot exists does the app make
//           room, or, failing that, does the card cover a neighbor (as soft context)
// must      the controls the step's text tells the user to use (its other numbered rings, and the
//           buttons and sliders it names in bold): never covered, at any size of window. When no
//           spot is free of them the app makes room, whatever the target's size, before anything
//           covers one
// soft      rectangles the card would rather not cover, at a cost by area
// viewport  the usable area: the window less the title and status bars
// sizes     the card at full size, at compact size, and as the room strip ({ h })
// canMakeRoom  false when the target is a picture the card may sit over (the 3D view keeps its
//           top-right corner free for it); true by default
// prev      the last placement, for stability
// pointer   the mouse, which the card never lands under
// context   the panel the target sits in, so the card may sit beside the panel instead
//
// The result's mode: "beside" (next to the target, with an arrow), "dock" (at the window's edge,
// beside the target where it can be, else a corner), "room" (the target fills the page: the app
// shrinks its content and the card is a strip in the room it freed, covering nothing), "inset"
// (over the target's emptiest corner, never over the focus) or "sheet" (a tiny window).

export type Rect = { x: number; y: number; w: number; h: number };
export type Size = { w: number; h: number };
export type Mode = "beside" | "dock" | "room" | "inset" | "sheet";
export type Side = "below" | "right" | "above" | "left";

export interface PlaceInput {
  target: Rect;
  focus?: Rect | null;
  avoid?: Rect[];
  near?: Rect[];
  soft?: Rect[];
  must?: Rect[];
  viewport: Rect;
  sizes: { full: Size; compact: Size; room?: { h: number } };
  canMakeRoom?: boolean;
  prev?: Placement | null;
  pointer?: { x: number; y: number } | null;
  context?: Rect | null;
}

export interface Placement extends Rect {
  slot: string;
  mode: Mode;
  side: Side | null;
  compact: boolean;
  arrow?: { side: "top" | "bottom" | "left" | "right"; at: number };
  /** The area of soft context and neighbors covered, in px². */
  covers: number;
}

/** Card to target, card to window edge, the target's keep-out and the focus's, the pointer's. */
export const GAP = 14, MARGIN = 12, PAD_TARGET = 8, PAD_FOCUS = 6, POINTER = 18;
/** How far from the target a free spot may be: farther, and covering a neighbor a little is better. */
export const REACH = 240;

const area = (r: Rect) => Math.max(0, r.w) * Math.max(0, r.h);
export function overlap(a: Rect, b: Rect): number {
  const w = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x), h = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
  return w > 0 && h > 0 ? w * h : 0;
}
export const pad = (r: Rect, p: number): Rect => ({ x: r.x - p, y: r.y - p, w: r.w + 2 * p, h: r.h + 2 * p });
export const inside = (r: Rect, v: Rect) => r.x >= v.x - 0.5 && r.y >= v.y - 0.5 && r.x + r.w <= v.x + v.w + 0.5 && r.y + r.h <= v.y + v.h + 0.5;
const clamp = (n: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, n));
const cx = (r: Rect) => r.x + r.w / 2, cy = (r: Rect) => r.y + r.h / 2;

type Cand = Rect & { slot: string; mode: Mode; side: Side | null; compact?: boolean; score?: number };

/** Beside the target: below, right, above, left; each aligned to its start, center or end. */
function besideCandidates(t: Rect, v: Rect, s: Size, prefix = ""): Cand[] {
  const out: Cand[] = [];
  const xs = [t.x, cx(t) - s.w / 2, t.x + t.w - s.w], ys = [t.y, cy(t) - s.h / 2, t.y + t.h - s.h];
  const at: Record<Side, (a: number) => { x: number; y: number }> = {
    below: (a) => ({ x: clamp(xs[a], v.x, v.x + v.w - s.w), y: t.y + t.h + GAP }),
    right: (a) => ({ x: t.x + t.w + GAP, y: clamp(ys[a], v.y, v.y + v.h - s.h) }),
    above: (a) => ({ x: clamp(xs[a], v.x, v.x + v.w - s.w), y: t.y - GAP - s.h }),
    left: (a) => ({ x: t.x - GAP - s.w, y: clamp(ys[a], v.y, v.y + v.h - s.h) }),
  };
  for (const side of ["below", "right", "above", "left"] as Side[]) for (let a = 0; a < 3; a++) {
    out.push({ ...at[side](a), w: s.w, h: s.h, mode: "beside", side, slot: `${prefix}${side}-${["start", "center", "end"][a]}` });
  }
  return out;
}

/** Docked at the window's edges: first level with the target on each edge (so in a narrow
 * window the card docks beside the target, not at the far top), then the corners and the
 * edges' centers. */
function dockCandidates(v: Rect, s: Size, t: Rect | null, mode: "dock" | "inset" = "dock"): Cand[] {
  const L = v.x, R = v.x + v.w - s.w, C = v.x + (v.w - s.w) / 2, T = v.y, B = v.y + v.h - s.h, M = v.y + (v.h - s.h) / 2;
  const spots: [string, number, number][] = [];
  if (t && mode === "dock") {
    const ax = clamp(cx(t) - s.w / 2, L, R), ay = clamp(cy(t) - s.h / 2, T, B);
    // Just below or just above the target, along the full width; at its height on either side.
    spots.push(["by-below", ax, clamp(t.y + t.h + GAP, T, B)], ["by-above", ax, clamp(t.y - GAP - s.h, T, B)], ["by-right", R, ay], ["by-left", L, ay]);
  }
  spots.push(["bottom-center", C, B], ["bottom-right", R, B], ["bottom-left", L, B], ["top-right", R, T], ["top-left", L, T], ["top-center", C, T], ["middle-right", R, M], ["middle-left", L, M]);
  return spots.map(([slot, x, y]) => ({ x, y, w: s.w, h: s.h, mode, side: null, slot: `${mode}:${slot}` }));
}

const SIDE_COST: Record<Side, number> = { below: 0, right: 6, above: 12, left: 18 };

function distance(c: Rect, t: Rect): number {
  const dx = Math.max(0, t.x - (c.x + c.w), c.x - (t.x + t.w)), dy = Math.max(0, t.y - (c.y + c.h), c.y - (t.y + t.h));
  return Math.hypot(dx, dy);
}

function score(c: Cand, o: PlaceInput, t: Rect, softAll: Rect[]): number {
  // Near the target is good, and docking far from it is worse than docking near it; the reading
  // order (below, right) slightly better; docking, an inset and the compact size cost something;
  // covering soft context costs by area; moving costs too.
  const d = distance(c, t);
  let s = (c.mode === "dock" ? 1.6 : 1) * d + (c.side ? SIDE_COST[c.side] : 0);
  if (c.mode === "dock") s += 90;
  if (c.mode === "inset") s += 160;
  if (c.compact) s += 120;
  // A neighbor is what the user reads or uses next: covering it costs three times the panel around.
  s += (o.soft ?? []).reduce((a, r) => a + overlap(c, r), 0) / 250 + (o.near ?? []).reduce((a, r) => a + overlap(c, r), 0) / 80;
  if (o.prev && o.prev.slot !== c.slot) s += 40;
  return s;
}

export function placeCard(o: PlaceInput): Placement {
  const v = { x: o.viewport.x + MARGIN, y: o.viewport.y + MARGIN, w: o.viewport.w - 2 * MARGIN, h: o.viewport.h - 2 * MARGIN };
  const t = o.target;
  const ptr = o.pointer ? [{ x: o.pointer.x - POINTER, y: o.pointer.y - POINTER, w: 2 * POINTER, h: 2 * POINTER }] : [];
  const avoid = o.avoid ?? [], near = o.near ?? [], soft = o.soft ?? [];
  const focus = o.focus ? [pad(o.focus, PAD_FOCUS)] : [];
  const must = (o.must ?? []).map((r) => pad(r, 4));
  const hardAll = [pad(t, PAD_TARGET), ...focus, ...avoid, ...ptr, ...must];
  const hardNear = [...hardAll, ...near];
  // Over the target, the middle of it stands in for the focus when the step names none.
  const hardInset = [...(focus.length ? focus : [{ x: cx(t) - t.w * 0.2, y: cy(t) - t.h * 0.2, w: t.w * 0.4, h: t.h * 0.4 }]), ...avoid, ...ptr, ...must];
  const softAll = [...soft, ...near];
  const ok = (c: Rect, hard: Rect[]) => inside(c, v) && !hard.some((h) => overlap(c, h) > 0);
  const finish = (c: Cand): Placement => {
    const res: Placement = {
      x: Math.round(c.x), y: Math.round(c.y), w: c.w, h: c.h, slot: c.slot, mode: c.mode, side: c.side, compact: !!c.compact,
      covers: Math.round(softAll.reduce((a, r) => a + overlap(c, r), 0)),
    };
    if (c.mode === "beside" && c.side) {
      const along = c.side === "below" || c.side === "above" ? clamp(cx(t) - c.x, 18, c.w - 18) : clamp(cy(t) - c.y, 18, c.h - 18);
      res.arrow = { side: ({ below: "top", above: "bottom", right: "left", left: "right" } as const)[c.side], at: Math.round(along) };
    }
    return res;
  };
  const around = (s: Size) => [...besideCandidates(t, v, s), ...(o.context ? besideCandidates(o.context, v, s, "ctx-") : []), ...dockCandidates(v, s, t)];
  type Tier = { size: Size; compact: boolean; gen: (s: Size) => Cand[]; hard: Rect[]; inset?: boolean; reach?: number } | "room" | "room-for-must";
  const tiers: Tier[] = [
    // 1 and 2. A free spot near the target: off it, its focus, its badge and its neighbors.
    { size: o.sizes.full, compact: false, gen: around, hard: hardNear, reach: near.length ? REACH : undefined },
    { size: o.sizes.compact, compact: true, gen: around, hard: hardNear, reach: near.length ? REACH : undefined },
    // 3. No free spot, and the target (with its focus) fills much of the page: the app makes room.
    "room",
    // 4 and 5. A spot that covers a neighbor, as little of it as it can.
    { size: o.sizes.full, compact: false, gen: around, hard: hardAll },
    { size: o.sizes.compact, compact: true, gen: around, hard: hardAll },
    // 5b. Every spot would cover a control the step names: make room for the card instead.
    "room-for-must",
    // 6. Nothing outside the target is free and the app can't make room: over the target, in the
    //    corner farthest from what the step is about. Never over the focus.
    { size: o.sizes.compact, compact: true, gen: (s) => dockCandidates(v, s, null, "inset"), hard: hardInset, inset: true },
  ];
  for (const tier of tiers) {
    if (tier === "room" || tier === "room-for-must") {
      const big = area(t) + (o.focus ? area(o.focus) : 0) > 0.3 * area(v);
      // A strip taller than 40% of the window (a phone-width window wraps the text into a tall one) would
      // leave the page no room: not a strip then.
      const fits = !!o.sizes.room && o.sizes.room.h <= 0.4 * v.h;
      if (o.canMakeRoom !== false && fits && (tier === "room" ? big : must.length > 0)) {
        const h = o.sizes.room!.h;
        return finish({ x: v.x, y: v.y + v.h - h, w: v.w, h, mode: "room", side: null, slot: "room:bottom", compact: false });
      }
      continue;
    }
    const cands = tier.gen(tier.size).map((c) => ({ ...c, compact: tier.compact })).filter((c) => ok(c, tier.hard) && (tier.reach === undefined || distance(c, t) <= tier.reach));
    if (!cands.length) continue;
    for (const c of cands) c.score = score(c, o, t, softAll) + (tier.inset ? overlap(c, t) / 300 : 0);
    cands.sort((a, b) => a.score! - b.score!);
    const best = cands[0];
    // Stay where it is if that is still allowed and nearly as good: no jumping for small gains.
    if (o.prev) {
      const keep = cands.find((c) => c.slot === o.prev!.slot && c.compact === !!o.prev!.compact);
      if (keep && keep.score! <= best.score! * 1.25 + 20) return finish(keep);
    }
    return finish(best);
  }
  // 7. Last resort (a tiny window): a compact strip along the edge farther from the target.
  const s = { w: v.w, h: o.sizes.compact.h };
  const top: Cand = { x: v.x, y: v.y, ...s, mode: "sheet", side: null, slot: "sheet:top", compact: true };
  const bottom: Cand = { x: v.x, y: v.y + v.h - s.h, ...s, mode: "sheet", side: null, slot: "sheet:bottom", compact: true };
  return finish(cy(t) > v.y + v.h / 2 ? top : bottom);
}

export type Move = { how: "appear" | "stay" | "glide" | "fade"; ms: number } | { how: "hold"; retryAfterIdleMs: number };

/** The one glide: the same duration and easing for every move, so it is learnable. */
export const GLIDE_MS = 260, FADE_MS = 340, HOLD_MS = 700;

/**
 * How the card gets from one placement to the next. One kind of move: it glides. It fades out
 * and in only when the page itself changed under it (another tab or document, a full-page
 * chart that took the room), since a glide across a page that has just been redrawn has nothing
 * to follow. It holds still while the user reads it (the pointer is over it) or types in the
 * step's target, unless where it is has become forbidden.
 */
export function planMove(prev: Rect & { slot: string } | null, next: Rect & { slot: string }, ctx: { pointerInCard?: boolean; typing?: boolean; prevForbidden?: boolean; pageChanged?: boolean } = {}): Move {
  if (!prev) return { how: "appear", ms: 200 };
  const same = prev.slot === next.slot && Math.abs(prev.x - next.x) < 2 && Math.abs(prev.y - next.y) < 2 && prev.w === next.w && prev.h === next.h;
  if (same) return { how: "stay", ms: 0 };
  if ((ctx.pointerInCard || ctx.typing) && !ctx.prevForbidden) return { how: "hold", retryAfterIdleMs: HOLD_MS };
  if (ctx.pageChanged) return { how: "fade", ms: FADE_MS };
  return { how: "glide", ms: GLIDE_MS };
}

/** The tallest a card may be: 60% of the usable window (never the whole of it), so a long code block scrolls inside the card and the card can sit beside what the step is about. Mirrors `.wt-studio:not(.room)` in walkthrough.css. */
export const CARD_MAX_SHARE = 0.6;
export const cardMaxHeight = (viewportH: number): number => Math.max(160, Math.floor(viewportH * CARD_MAX_SHARE));

/** Sizes as placement should see them: the full and compact cards no taller than `cardMaxHeight`. */
export function capSizes<S extends { full: Size; compact: Size }>(s: S, viewportH: number): S {
  const cap = cardMaxHeight(viewportH);
  return { ...s, full: { ...s.full, h: Math.min(s.full.h, cap) }, compact: { ...s.compact, h: Math.min(s.compact.h, cap) } };
}
