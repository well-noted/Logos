import { type Lane, type Route, type RouteIn, feedbackRoutes, outcomeEdges, routeEdges, shownEdges } from "../route";
import { endQuestions, loopPaths, tickLoop } from "../loop";
import { type EdgeGeometry, type Rect, conceptEdge, sidedEdge, conceptKindOf, isBranch, isConcept } from "../shapes";
import { edgeKey } from "../proposals";
import { type Edge } from "../types";
import { type S2 } from "./context";

/** Where the lines go: the edges drawn, their routes between the lanes, the time step's loop, and the lane headings. */
export function chartGeometry(c: Pick<S2,
  "view" | "d" | "show" | "conceptStates" | "chart" | "byId" | "conceptView" | "top" | "visible" | "pos" | "hasConcepts" | "isFlowStep" |
  "rect" | "near" | "isRunningEdge">) {
  const {
    view, d, show, conceptStates, chart, byId, conceptView, top, visible, pos, hasConcepts, isFlowStep, rect, near, isRunningEdge
  } = c;
  const drawn = shownEdges(d).filter((e) => {
    // The step-by-step view draws the sequence, and one step's influence on another.
    const stepInView = (id: string) => { const b = byId.get(id); return !!b && visible.has(id) && isFlowStep(b); };
    if (conceptView && !(e.kind === "leadsTo" || isBranch(e.kind) || (e.kind === "influences" && ((stepInView(e.from) && stepInView(e.to)) || conceptStates)))) return false;
    if (show[e.kind] === "selected" && !(near && (near.ids.has(e.from) || near.ids.has(e.to))) && !isRunningEdge(e)) return false;
    return rect(e.from) && rect(e.to);
  });
  // A decision's outcomes, spread around its diamond (route.ts); other chart edges as
  // conceptEdge draws them.
  const outcomeGeo = new Map<string, EdgeGeometry | null>();
  for (const from of new Set(drawn.filter((e) => e.kind === "outcome").map((e) => e.from))) {
    const outs = drawn.filter((e) => e.kind === "outcome" && e.from === from);
    for (const [k, g] of outcomeEdges(rect(from)!, outs.map((e) => ({ key: edgeKey(e.from, e.to), to: rect(e.to)! })), chart.direction)) outcomeGeo.set(k, g);
  }
  const sided = (e: Edge) => !!(e.fromSide || e.toSide);
  const chartEdge = (e: Edge, a: Rect, b: Rect): EdgeGeometry =>
    sided(e) ? sidedEdge(a, b, e.fromSide, e.toSide)
      : (e.kind === "outcome" && outcomeGeo.get(edgeKey(e.from, e.to))) || conceptEdge(a, b, chart.direction, isBranch(e.kind));

  // The time step as a loop: go into the chart's first steps, and from where the sequence ends
  // back to go for the next one (loop.ts).
  const loop = (() => {
    const t = d && hasConcepts ? tickLoop(d) : null;
    const go = t && rect(t.entry);
    if (!t || !go) return null;
    type R = NonNullable<ReturnType<typeof rect>>;
    const rects = (ids: string[]) => ids.map(rect).filter((r): r is R => !!r);
    const first = rects(t.first);
    const last = t.last.flatMap((l) => { const r = rect(l.id); return r ? [{ r, side: !!l.branch, branch: l.branch }] : []; });
    const steps = rects(top.filter((b) => ["natural", "social", "decision"].includes(conceptKindOf(b) ?? "")).map((b) => b.id));
    if (!first.length) return null;
    const ends = d?.ends ?? [];
    const asks = endQuestions(ends, view?.tickUnit ?? chart.timeUnit, chart.timeUnit);
    return { ...loopPaths(go, first, last, steps, chart.direction === "right", asks.questions.length), last, ends, asks };
  })();

  // Lines between the lanes, at right angles through the channel (route.ts): a step
  // changing a state, a state a step uses, a row an output shows, an input a step reads.
  // A reporter no procedure calls feeds the outputs, and sits with them (`flow::swimlanes`).
  const called = new Set((d?.edges ?? []).filter((e) => e.kind === "calls" && e.from.startsWith("proc:")).map((e) => e.to));
  const laneOf = (id: string): Lane | null => {
    const b = byId.get(id);
    if (!b) return null;
    if (b.container || b.kind === "agent") return "state";
    if (b.kind === "reporter" && !isConcept(b.id) && !called.has(b.id)) return "output";
    if (b.kind === "process" || b.kind === "reporter" || b.kind === "decision") return "step";
    if (b.kind === "parameter") return "input";
    if (b.kind === "metric" || b.kind === "data" || b.kind === "analysis") return "output";
    return null;
  };
  // A header over each lane: above the lanes down the page, at the start
  // of each lane across it.
  const laneHeads = (() => {
    const across = d?.chart?.direction === "right";
    const LABEL: Record<Lane, string> = { input: "Inputs", step: "Sequence", state: "State", output: "Outputs" };
    const boxes = new Map<Lane, { x: number; y: number }[]>();
    for (const b of top) {
      const l = laneOf(b.id);
      if (l) boxes.set(l, [...(boxes.get(l) ?? []), pos(b)]);
    }
    if (!boxes.has("step") || boxes.size < 2) return [];
    const all = [...boxes.values()].flat();
    const minX = Math.min(...all.map((p) => p.x)), minY = Math.min(...all.map((p) => p.y));
    return (["input", "step", "state", "output"] as Lane[]).filter((l) => boxes.has(l)).map((l) => {
      const ps = boxes.get(l)!;
      return across
        ? { label: LABEL[l], x: minX, y: Math.min(...ps.map((p) => p.y)) - 12 }
        : { label: LABEL[l], x: Math.min(...ps.map((p) => p.x)), y: minY - 24 };
    });
  })();
  const routes = (() => {
    const across = d?.chart?.direction === "right";
    const ins: RouteIn[] = [];
    drawn.forEach((e, i) => {
      if (!(e.kind === "influences" || e.kind === "reads" || e.kind === "writes" || e.kind === "creates" || e.kind === "removes")) return;
      // A line joined at the sides the user chose is drawn as they chose.
      if (sided(e)) return;
      // What the value comes from: a read's arrow points at what reads.
      const [src, dst] = e.kind === "reads" ? [e.to, e.from] : [e.from, e.to];
      const fromLane = laneOf(src), toLane = laneOf(dst);
      if (!fromLane || !toLane) return;
      const step = fromLane === "step" ? src : toLane === "step" ? dst : undefined;
      ins.push({ key: String(i), from: rect(src)!, to: rect(dst)!, fromLane, toLane, step });
    });
    const steps = top.filter((b) => laneOf(b.id) === "step").map((b) => rect(b.id)!).filter(Boolean);
    const states = top.filter((b) => b.kind === "agent").map((b) => rect(b.id)!).filter(Boolean);
    const far = (r: { x: number; y: number; w: number; h: number }) => (across ? r.y + r.h : r.x + r.w);
    const near = (r: { x: number; y: number; w: number; h: number }) => (across ? r.y : r.x);
    if (steps.length === 0) return new Map<string, Route>();
    const from = Math.max(...steps.map(far));
    const to = states.length ? Math.min(...states.map(near)) : from + 180;
    return routeEdges(ins, across, { from, to: Math.max(from + 24, to) });
  })();
  // In the step-by-step view, a step's influence on an earlier one runs back beside the flow.
  const feedback = conceptView
    ? feedbackRoutes(drawn.flatMap((e, i) => (e.kind === "influences" && !sided(e) ? [{ key: String(i), from: rect(e.from)!, to: rect(e.to)! }] : [])),
      top.map((b) => rect(b.id)).filter((r): r is NonNullable<typeof r> => !!r), d?.chart?.direction === "right")
    : new Map<string, Route>();
  return { drawn, chartEdge, loop, laneHeads, routes, feedback };
}
