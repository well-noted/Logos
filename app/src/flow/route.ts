// Right-angle routing of the lines between the Flowchart's lanes. The diagram is laid out in lanes beside the
// sequence of steps (`logos_project::flow::swimlanes`): inputs, steps, a channel, the blocks that
// hold the state with their rows, outputs. A line between a step and a state leaves the step's
// side, runs along that step's own track in the channel, and turns into the row's port; a step's
// changes and its uses have tracks of their own. A line from a row to an output, or from an
// input to a step, is a right-angle hop across the gap; a state acting on another loops beside
// the state blocks. A chart that runs left to right gets the same routes turned a quarter.

import type { Diagram, Edge } from "./types";
import { type Direction, type EdgeGeometry, type Rect, isConcept, isConceptEdge } from "./shapes";

/** A decision's outcomes, spread around its diamond so their lines and labels don't overlap:
 * each outcome to a block further along the sequence leaves from its own point on the far half
 * of the diamond (the lower half when the chart runs down, the right half when it runs right),
 * in the order of the blocks across the page, and curves into the block. `null` for an outcome
 * going back up the sequence, which the caller draws as any other edge. */
export function outcomeEdges(a: Rect, targets: { key: string; to: Rect }[], dir: Direction): Map<string, EdgeGeometry | null> {
  const down = dir === "down";
  const ahead = (b: Rect) => (down ? b.y >= a.y + a.h - 1 : b.x >= a.x + a.w - 1);
  const across = (b: Rect) => (down ? b.x + b.w / 2 : b.y + b.h / 2);
  const out = new Map<string, EdgeGeometry | null>();
  const fwd = targets.filter((t) => ahead(t.to)).sort((p, q) => across(p.to) - across(q.to));
  for (const t of targets) if (!ahead(t.to)) out.set(t.key, null);
  const acx = a.x + a.w / 2, acy = a.y + a.h / 2;
  // Along the far half of the diamond: from one side vertex, through the far vertex, to the
  // other, at evenly spaced points that leave out the side vertices themselves.
  const at = (f: number) => {
    const u = f * 2;
    if (down) {
      return u <= 1
        ? { x: a.x + (acx - a.x) * u, y: acy + (a.y + a.h - acy) * u }
        : { x: acx + (a.x + a.w - acx) * (u - 1), y: a.y + a.h - (a.y + a.h - acy) * (u - 1) };
    }
    return u <= 1
      ? { x: acx + (a.x + a.w - acx) * u, y: a.y + (acy - a.y) * u }
      : { x: a.x + a.w - (a.x + a.w - acx) * (u - 1), y: acy + (a.y + a.h - acy) * (u - 1) };
  };
  const r = (n: number) => Math.round(n * 10) / 10;
  fwd.forEach((t, i) => {
    const s = at((i + 1) / (fwd.length + 1));
    const b = t.to;
    // Out of the diamond away from its middle, then into the near side of the block.
    const dx = s.x - acx, dy = s.y - acy, len = Math.hypot(dx, dy) || 1;
    const p1 = { x: s.x + (dx / len) * 30, y: s.y + (dy / len) * 30 };
    const end = down ? { x: b.x + b.w / 2, y: b.y } : { x: b.x, y: b.y + b.h / 2 };
    const p2 = down ? { x: end.x, y: end.y - 36 } : { x: end.x - 36, y: end.y };
    out.set(t.key, {
      d: `M${r(s.x)} ${r(s.y)}C${r(p1.x)} ${r(p1.y)} ${r(p2.x)} ${r(p2.y)} ${r(end.x)} ${r(end.y)}`,
      // The label goes a little way out along the line, clear of the diamond.
      start: { x: s.x + (dx / len) * 16, y: s.y + (dy / len) * 16 },
      end,
    });
  });
  return out;
}

/** The diagram's lines as the canvas draws them: a line
 * to or from a block of the code that a concept block was built into (a step, a state) goes to
 * that concept block, which is what the canvas shows, so `go` calling a built step, a slider a
 * built step reads and a monitor of a built state are drawn. A line between two blocks the chart
 * stands for is left out: the chart's own lines say it. */
export function shownEdges(d: Diagram | null): Edge[] {
  if (!d) return [];
  const conceptFor = new Map(d.blocks.filter((b) => isConcept(b.id) && b.code).map((b) => [b.code!, b.id]));
  return d.edges.flatMap((e) => {
    if (isConceptEdge(e.kind)) return [e];
    const from = conceptFor.get(e.from) ?? e.from, to = conceptFor.get(e.to) ?? e.to;
    if (from === e.from && to === e.to) return [e];
    if ((isConcept(from) && isConcept(to)) || from === to) return [];
    return [{ ...e, from, to }];
  });
}

export interface Box { x: number; y: number; w: number; h: number }
export type Lane = "input" | "step" | "state" | "output";

/** One line to route, from what the value comes from to what it goes to (a step that changes a
 * state is the source; a state a step uses is the source), with their lanes. `step` names the
 * step whose tracks the line uses. */
export interface RouteIn {
  key: string;
  from: Box; to: Box;
  fromLane: Lane; toLane: Lane;
  step?: string;
}

export interface Route {
  d: string;
  /** Where the line ends, at its arrow. */
  end: { x: number; y: number };
  /** A step changing a state (drawn solid), rather than a value being used (dashed). */
  write: boolean;
  /** Where an influence's sign goes on the line, when not just before its end. */
  mark?: { x: number; y: number };
}

/** A point across the sequence and along it. */
type P = [number, number];

/** Routes the lines that join the lanes; others (the sequence's own lines) are left to the
 * caller. `channel` is where the tracks run, across the sequence: from the steps' far side to
 * the state blocks' near side. */
export function routeEdges(edges: RouteIn[], across: boolean, channel: { from: number; to: number }): Map<string, Route> {
  // Across the sequence and along it: x and y down the page, y and x across it.
  const c0 = (b: Box) => (across ? b.y : b.x), c1 = (b: Box) => (across ? b.y + b.h : b.x + b.w);
  const m0 = (b: Box) => (across ? b.x : b.y), m1 = (b: Box) => (across ? b.x + b.w : b.y + b.h);
  const cm = (b: Box) => (c0(b) + c1(b)) / 2, mm = (b: Box) => (m0(b) + m1(b)) / 2;
  const xy = ([c, m]: P): [number, number] => (across ? [m, c] : [c, m]);
  const path = (ps: P[]) => ps.map(xy).map(([x, y], i) => `${i ? "L" : "M"}${Math.round(x * 10) / 10} ${Math.round(y * 10) / 10}`).join("");

  const isStepLine = (e: RouteIn) => (e.fromLane === "step" && e.toLane === "state") || (e.fromLane === "state" && e.toLane === "step");
  // A track for each step's changes and one for its uses, in the order of the steps.
  const trunkOf = (e: RouteIn) => `${e.step ?? e.key}\u0000${e.fromLane === "step" ? "w" : "r"}`;
  const at = new Map<string, number>();
  for (const e of edges.filter(isStepLine)) at.set(trunkOf(e), mm(e.fromLane === "step" ? e.from : e.to));
  const order = [...at.entries()].sort((a, b) => a[1] - b[1] || (a[0] < b[0] ? -1 : 1)).map(([k]) => k);
  const room = Math.max(0, channel.to - channel.from - 24);
  const gap = order.length > 1 ? Math.min(10, room / (order.length - 1)) : 0;
  const track = new Map(order.map((k, i) => [k, channel.from + 12 + i * gap]));

  const out = new Map<string, Route>();
  for (const e of edges) {
    const a = e.from, b = e.to;
    let ps: P[] | null = null;
    let write = false;
    if (isStepLine(e)) {
      write = e.fromLane === "step";
      const step = write ? a : b, state = write ? b : a;
      const t = track.get(trunkOf(e))!;
      // Changes leave a little before the step's middle, uses arrive a little after it.
      const sm = mm(step) + (write ? -5 : 5);
      ps = [[c1(step), sm], [t, sm]];
      if (!across) ps.push([t, mm(state)], [c0(state), mm(state)]);
      // Across the page a block's rows stand one under another, so the line comes along beside
      // the block and turns into the row.
      else ps.push([t, m0(state) - 8], [cm(state), m0(state) - 8], [cm(state), m0(state)]);
      if (!write) ps.reverse();
    } else if ((e.fromLane === "state" && e.toLane === "output") || (e.fromLane === "input" && e.toLane === "step")) {
      if (across && e.fromLane === "state") {
        // Out of the row's end, beside the block, then across to the output.
        const g = c0(b) - 12;
        ps = [[cm(a), m1(a)], [cm(a), m1(a) + 8], [g, m1(a) + 8], [g, mm(b)], [c0(b), mm(b)]];
      } else {
        const half = (c1(a) + c0(b)) / 2;
        ps = [[c1(a), mm(a)], [half, mm(a)], [half, mm(b)], [c0(b), mm(b)]];
      }
    } else if (e.fromLane === "state" && e.toLane === "state") {
      if (across) {
        const far = Math.max(c1(a), c1(b)) + 14;
        ps = [[cm(a), m1(a)], [cm(a), m1(a) + 8], [far, m1(a) + 8], [far, m1(b) + 8], [cm(b), m1(b) + 8], [cm(b), m1(b)]];
      } else {
        const far = Math.max(c1(a), c1(b)) + 14;
        ps = [[c1(a), mm(a)], [far, mm(a)], [far, mm(b)], [c1(b), mm(b)]];
      }
    }
    if (!ps) continue;
    const [x, y] = xy(ps[ps.length - 1]);
    out.set(e.key, { d: path(ps), end: { x, y }, write });
  }
  return out;
}

/** One step's influence on another drawn in the step-by-step view, with the blocks it must keep
 * clear of. */
export interface FeedbackIn { key: string; from: Box; to: Box }

/** How far apart the lines back up the flow run, so each can be followed and its sign read. */
const TRACK_GAP = 16, DROP = 12, DROP_GAP = 10, ENTRY_GAP = 12, SIGN_GAP = 22;

/** Lines from a step back to one earlier in the flow (a choice changing the erosion the next
 * steps bring): each leaves its step's far end, runs back on its own track beside the flow (on
 * its left down the page, above it across), and comes into the earlier step's side. The lowest step's
 * line runs outermost and comes in highest, so the lines don't cross one another. A line on
 * down the flow isn't routed here. */
export function feedbackRoutes(edges: FeedbackIn[], blocks: Box[], across: boolean): Map<string, Route> {
  const c0 = (b: Box) => (across ? b.y : b.x);
  const m0 = (b: Box) => (across ? b.x : b.y), m1 = (b: Box) => (across ? b.x + b.w : b.y + b.h);
  const cm = (b: Box) => (across ? b.y + b.h / 2 : b.x + b.w / 2), mm = (b: Box) => (m0(b) + m1(b)) / 2;
  const xy = ([c, m]: P): [number, number] => (across ? [m, c] : [c, m]);
  const path = (ps: P[]) => ps.map(xy).map(([x, y], i) => `${i ? "L" : "M"}${Math.round(x * 10) / 10} ${Math.round(y * 10) / 10}`).join("");
  const back = edges.filter((e) => mm(e.to) < m0(e.from)).sort((a, b) => m1(a.from) - m1(b.from) || cm(a.from) - cm(b.from));
  const out = new Map<string, Route>();
  if (!back.length) return out;
  const lo = Math.min(...back.map((e) => mm(e.to))), hi = Math.max(...back.map((e) => m1(e.from))) + DROP + back.length * DROP_GAP;
  const beside = blocks.filter((b) => m1(b) >= lo - 8 && m0(b) <= hi);
  const edge = Math.min(...beside.map(c0), ...back.map((e) => c0(e.to)));
  // The lines into one step, by where it is (each line has its own copy of the step's box).
  const at0 = (b: Box) => `${b.x},${b.y},${b.w},${b.h}`;
  const into = new Map<string, FeedbackIn[]>();
  for (const e of back) into.set(at0(e.to), [...(into.get(at0(e.to)) ?? []), e]);
  back.forEach((e, k) => {
    const peers = into.get(at0(e.to))!, j = peers.indexOf(e);
    const depth = m1(e.from) + DROP + k * DROP_GAP;
    const track = edge - 20 - k * TRACK_GAP;
    // Into the step's side as far apart as its height allows, up to ENTRY_GAP.
    const gap = peers.length > 1 ? Math.min(ENTRY_GAP, (0.7 * (m1(e.to) - m0(e.to))) / (peers.length - 1)) : 0;
    const at = mm(e.to) + ((peers.length - 1) / 2 - j) * gap;
    const ps: P[] = [[cm(e.from), m1(e.from)], [cm(e.from), depth], [track, depth], [track, at], [c0(e.to), at]];
    const [x, y] = xy(ps[ps.length - 1]);
    // The signs of lines into one step stand one under another on their tracks, clear of each
    // other where the lines come in close together.
    const [mx, my] = xy([track, m1(e.to) + 16 + j * SIGN_GAP]);
    out.set(e.key, { d: path(ps), end: { x, y }, write: false, mark: { x: mx, y: my } });
  });
  return out;
}
