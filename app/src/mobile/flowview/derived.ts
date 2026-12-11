import { useMemo } from "preact/hooks";
import { type Block, type Edge } from "../../flow/types";
import { endQuestions, loopPaths, tickLoop, type RunEnd } from "../../flow/loop";
import { type Drawn, type Proposal, edgeKey, mergeProposed } from "../../flow/proposals";
import { type Lane, type Route, type RouteIn, routeEdges, shownEdges } from "../../flow/route";
import { chartFrom, conceptKindOf, isConcept } from "../../flow/shapes";
import { sizeNotes } from "../../flow/textui";
import { type Value, AGENT_HEADER, ROW_HEIGHT, type Rect } from "./support";
import { type S2 } from "./context";

/** What the chart is made of for the drawing: the blocks in view, the lines between them, the loop, and what is running. */
export function useFlowDerived(c: Pick<S2, "data" | "selected" | "choice" | "running" | "values" | "moved">) {
  const { data, selected, choice, running, values, moved } = c;
  const merged = useMemo(() => (data?.proposals && data.proposed ? mergeProposed(data.diagram, data.proposed, data.proposals.items) : null), [data]);

  const d = useMemo(() => {
    const d0 = merged?.diagram ?? data?.diagram ?? null;
    if (!d0) return null;
    const placed = Object.keys(moved).length ? { ...d0, blocks: d0.blocks.map((b) => (moved[b.id] ? { ...b, ...moved[b.id] } : b)) } : d0;
    return sizeNotes(placed);
  }, [merged, data, moved]);

  const items: Proposal[] = data?.proposals?.items ?? [];

  const proposedBlock = (bid: string): Drawn | undefined => merged?.blocks.get(bid);

  const proposedEdge = (e: { from: string; to: string }): Drawn | undefined => merged?.edges.get(edgeKey(e.from, e.to));

  const chart = chartFrom(d?.chart);

  const byId = useMemo(() => new Map((d?.blocks ?? []).map((b) => [b.id, b])), [d]);

  const standsFor = useMemo(() => new Set((d?.blocks ?? []).filter((b) => isConcept(b.id) && b.code).map((b) => b.code!)), [d]);

  const vars = useMemo(() => {
    const out = new Map<string, Block[]>();
    for (const b of d?.blocks ?? []) if (b.container) out.set(b.container, [...(out.get(b.container) ?? []), b]);
    for (const rows of out.values()) rows.sort((a, b) => a.y - b.y);
    return out;
  }, [d]);

  const anyConcept = (d?.blocks ?? []).some((b) => isConcept(b.id));

  const conceptView = anyConcept && (choice ?? "concept") === "concept";

  const entryId = byId.has("proc:GO") ? "proc:GO" : d?.blocks.find((b) => !isConcept(b.id) && b.entry?.includes("forever"))?.id;

  const inConceptView = (b: Block) => b.id === entryId || ["natural", "social", "decision", "note"].includes(conceptKindOf(b) ?? "");

  const top = (d?.blocks ?? []).filter((b) => b.kind !== "variable" && !b.container && !b.hidden && !standsFor.has(b.id)
    && (!conceptView || inConceptView(b)));

  const visible = new Set(top.map((b) => b.id));

  const rect = (bid: string): Rect | null => {
    const b = byId.get(bid);
    if (!b) return null;
    if (b.container) {
      const o = byId.get(b.container);
      if (!o || !visible.has(o.id)) return null;
      const i = (vars.get(o.id) ?? []).findIndex((v) => v.id === bid);
      return { x: o.x, y: o.y + AGENT_HEADER + ROW_HEIGHT * i, w: o.width, h: ROW_HEIGHT };
    }
    if (!visible.has(bid)) return null;
    return { x: b.x, y: b.y, w: b.width, h: b.kind === "agent" ? AGENT_HEADER : b.height };
  };

  // The selected block and everything joined to it; the rest is dimmed (not on a concept chart).
  const near = useMemo(() => {
    if (!selected || !d || isConcept(selected)) return null;
    const ids = new Set([selected, ...(vars.get(selected) ?? []).map((v) => v.id)]);
    const out = new Set(ids);
    for (const e of d.edges) {
      if (ids.has(e.from)) out.add(e.to);
      if (ids.has(e.to)) out.add(e.from);
    }
    for (const x of [...out]) { const b = byId.get(x); if (b?.owner && b.kind === "variable") out.add(b.owner); }
    return { ids, out };
  }, [selected, d]);

  // While watching: the entry procedure running, and the steps it is running now.
  const runningIds = useMemo(() => {
    if (!running || !d) return new Set<string>();
    const steps = d.schedules.find((s) => s.entry === running.entry)?.steps ?? [];
    return new Set([running.entry, ...running.steps.map((i) => steps[i]?.block).filter((b): b is string => !!b)]);
  }, [running, d]);

  const isRunningEdge = (e: Edge) => !!running && (
    (e.kind === "calls" && e.from === running.entry && runningIds.has(e.to))
    || ((e.kind === "reads" || e.kind === "writes" || e.kind === "creates" || e.kind === "removes") && e.from !== running.entry && runningIds.has(e.from)));

  const conceptRunning = (b: Block) => !!b.code && (runningIds.has(b.code)
    || (d?.edges ?? []).some((e) => e.kind === "calls" && e.to === b.code && runningIds.has(e.from)));

  const valueOf = useMemo(() => new Map((data?.reporters ?? []).map((r) => [r.block, r.reporter])), [data]);

  const shownValue = (bid: string): Value | undefined => { const r = valueOf.get(bid); return r ? values[r] : undefined; };

  const drawn = shownEdges(d).filter((e) => {
    if (conceptView && !(e.kind === "leadsTo" || e.kind === "yes" || e.kind === "no")) return false;
    if (e.kind === "runsAfter" && !(near && (near.ids.has(e.from) || near.ids.has(e.to))) && !isRunningEdge(e)) return false;
    return rect(e.from) && rect(e.to);
  });

  // The time step as a loop (flowloop.ts).
  const loop = (() => {
    const t = d && anyConcept ? tickLoop(d) : null;
    const go = t && rect(t.entry);
    if (!t || !go) return null;
    const rects = (ids: string[]) => ids.map(rect).filter((r): r is Rect => !!r);
    const first = rects(t.first);
    const last = t.last.flatMap((l) => { const r = rect(l.id); return r ? [{ r, side: !!l.branch, branch: l.branch }] : []; });
    const steps = rects(top.filter((b) => ["natural", "social", "decision"].includes(conceptKindOf(b) ?? "")).map((b) => b.id));
    if (!first.length) return null;
    const ends: RunEnd[] = d?.ends ?? [];
    const asks = endQuestions(ends, data?.tickUnit ?? chart.timeUnit, chart.timeUnit);
    return { ...loopPaths(go, first, last, steps, chart.direction === "right", asks.questions.length), last, asks };
  })();

  // Lines between the lanes, at right angles through the channel (flowroute.ts).
  const called = new Set((d?.edges ?? []).filter((e) => e.kind === "calls" && e.from.startsWith("proc:")).map((e) => e.to));

  const laneOf = (bid: string): Lane | null => {
    const b = byId.get(bid);
    if (!b) return null;
    if (b.container || b.kind === "agent") return "state";
    if (b.kind === "reporter" && !isConcept(b.id) && !called.has(b.id)) return "output";
    if (b.kind === "process" || b.kind === "reporter" || b.kind === "decision") return "step";
    if (b.kind === "parameter") return "input";
    if (b.kind === "metric" || b.kind === "data" || b.kind === "analysis") return "output";
    return null;
  };

  const across = d?.chart?.direction === "right";

  const laneHeads = (() => {
    const LABEL: Record<Lane, string> = { input: "Inputs", step: "Sequence", state: "State", output: "Outputs" };
    const boxes = new Map<Lane, { x: number; y: number }[]>();
    for (const b of top) { const l = laneOf(b.id); if (l) boxes.set(l, [...(boxes.get(l) ?? []), b]); }
    if (!boxes.has("step") || boxes.size < 2) return [];
    const all = [...boxes.values()].flat();
    const minX = Math.min(...all.map((p) => p.x)), minY = Math.min(...all.map((p) => p.y));
    return (["input", "step", "state", "output"] as Lane[]).filter((l) => boxes.has(l)).map((l) => {
      const ps = boxes.get(l)!;
      return across ? { label: LABEL[l], x: minX, y: Math.min(...ps.map((p) => p.y)) - 12 } : { label: LABEL[l], x: Math.min(...ps.map((p) => p.x)), y: minY - 24 };
    });
  })();

  const routes = (() => {
    const ins: RouteIn[] = [];
    drawn.forEach((e, i) => {
      if (!(e.kind === "influences" || e.kind === "reads" || e.kind === "writes" || e.kind === "creates" || e.kind === "removes")) return;
      const [src, dst] = e.kind === "reads" ? [e.to, e.from] : [e.from, e.to];
      const fromLane = laneOf(src), toLane = laneOf(dst);
      if (!fromLane || !toLane) return;
      const step = fromLane === "step" ? src : toLane === "step" ? dst : undefined;
      ins.push({ key: String(i), from: rect(src)!, to: rect(dst)!, fromLane, toLane, step });
    });
    const steps = top.filter((b) => laneOf(b.id) === "step").map((b) => rect(b.id)!).filter(Boolean);
    const states = top.filter((b) => b.kind === "agent").map((b) => rect(b.id)!).filter(Boolean);
    const far = (r: Rect) => (across ? r.y + r.h : r.x + r.w);
    const nearSide = (r: Rect) => (across ? r.y : r.x);
    if (steps.length === 0) return new Map<string, Route>();
    const from = Math.max(...steps.map(far));
    const to = states.length ? Math.min(...states.map(nearSide)) : from + 180;
    return routeEdges(ins, across, { from, to: Math.max(from + 24, to) });
  })();
  return { d, items, proposedBlock, proposedEdge, chart, byId, vars, anyConcept, conceptView, entryId, top, rect, near, runningIds, isRunningEdge, conceptRunning, shownValue, drawn, loop, laneHeads, routes };
}
