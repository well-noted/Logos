import { useMemo } from "preact/hooks";
import { CHART_SETUP, rowStartedBy, startOf } from "../setup";
import { live, reportersOf, values } from "../live";
import { conceptKindOf, isConcept } from "../shapes";
import { userChart } from "../concept";
import { inConceptView, stateOwners } from "../view";
import { type Block, type Edge, AGENT_HEADER, ROW_HEIGHT, type KindShow, FIXED_OWNERS } from "../types";
import { type S1 } from "./context";

/** What the chart draws: the blocks in view, where each is, what is running, and the values being watched. */
export function useChartScene(c: Pick<S1, "moved" | "d" | "kinds" | "showHidden" | "conceptStates" | "viewChoice" | "selected">) {
  const { moved, d, kinds, showHidden, conceptStates, viewChoice, selected } = c;
  // A concept chart's own settings, or the user's defaults until it has some.
  const chart = d?.chart ?? userChart();
  const byId = useMemo(() => new Map((d?.blocks ?? []).map((b) => [b.id, b])), [d]);
  const kindOfId = (id: string) => { const b = byId.get(id); return b ? conceptKindOf(b) : null; };
  // Blocks of the code that a built concept block stands for; the concept block shows them.
  const standsFor = useMemo(() => new Set((d?.blocks ?? []).filter((b) => isConcept(b.id) && b.code).map((b) => b.code!)), [d]);
  // The rows of each container: its variables and the chart's states it owns, in the order
  // the diagram gives them (`logos_project::flow::contain`).
  const vars = useMemo(() => {
    const out = new Map<string, Block[]>();
    for (const b of d?.blocks ?? []) {
      if (b.container) out.set(b.container, [...(out.get(b.container) ?? []), b]);
    }
    for (const rows of out.values()) rows.sort((a, b) => a.y - b.y);
    return out;
  }, [d]);

  const shownKind = (b: Block) => {
    if (b.kind in kinds && !kinds[b.kind as keyof KindShow]) return false;
    if (b.hidden && !showHidden) return false;
    return true;
  };
  const anyConcept = (d?.blocks ?? []).some((b) => isConcept(b.id));
  const conceptView = anyConcept && (viewChoice ?? "concept") === "concept";
  // In the concept view: the time step's processes and decisions, its notes, and go, which runs them.
  const entryId = byId.has("proc:GO") ? "proc:GO" : d?.blocks.find((b) => !isConcept(b.id) && b.entry?.includes("forever"))?.id;
  const owners = useMemo(() => stateOwners(d?.blocks ?? []), [d]);
  const inConcept = (b: Block) => inConceptView(b, entryId, owners, conceptStates);
  const top = (d?.blocks ?? []).filter((b) => b.kind !== "variable" && !b.container && shownKind(b) && !standsFor.has(b.id)
    && (!conceptView || inConcept(b)));
  const visible = new Set(top.map((b) => b.id));
  const pos = (b: Block) => moved[b.id] ?? { x: b.x, y: b.y };

  const hasCode = (d?.blocks ?? []).some((b) => b.state === "bound" && !FIXED_OWNERS.has(b.id));
  const hasConcepts = (d?.blocks ?? []).some((b) => isConcept(b.id));
  /** A step of the chart's flow: a process or a decision. */
  const isFlowStep = (b: Block) => ["natural", "social", "decision"].includes(conceptKindOf(b) ?? "");
  // The concept chart's Setup block, above globals, while the code has no setup (setup.tsx).
  const globalsBlock = byId.get("agent:OBSERVER");
  const setupBox = globalsBlock && !conceptView && (hasConcepts || !hasCode) && !byId.has("proc:SETUP")
    ? { x: pos(globalsBlock).x, y: pos(globalsBlock).y - 64, w: 180, h: 36 } : null;

  /** The rectangle an edge attaches to: a block, or a variable's row in its agent block. */
  const rect = (id: string): { x: number; y: number; w: number; h: number } | null => {
    if (id === CHART_SETUP) return setupBox;
    const b = byId.get(id);
    if (!b) return null;
    if (b.container) {
      const o = byId.get(b.container);
      if (!o || !visible.has(o.id)) return null;
      const p = pos(o);
      const i = (vars.get(o.id) ?? []).findIndex((v) => v.id === id);
      return { x: p.x, y: p.y + AGENT_HEADER + ROW_HEIGHT * i, w: o.width, h: ROW_HEIGHT };
    }
    if (!visible.has(id)) return null;
    const p = pos(b);
    return { x: p.x, y: p.y, w: b.width, h: b.kind === "agent" ? AGENT_HEADER : b.height };
  };

  // The selected block and everything joined to it; a selected agent includes its variables.
  // A concept chart isn't dimmed around its selected block, so it can be drawn on.
  const near = useMemo(() => {
    if (!selected || !d || isConcept(selected)) return null;
    const ids = new Set([selected, ...(vars.get(selected) ?? []).map((v) => v.id)]);
    const out = new Set(ids);
    for (const e of d.edges) {
      if (ids.has(e.from)) out.add(e.to);
      if (ids.has(e.to)) out.add(e.from);
    }
    for (const id of [...out]) { const b = byId.get(id); if (b?.owner && b.kind === "variable") out.add(b.owner); }
    return { ids, out };
  }, [selected, d]);

  // While watching: the entry procedure running, and the steps it is running now.
  const lv = live.value;
  const runningIds = useMemo(() => {
    if (!lv || !d) return new Set<string>();
    const steps = d.schedules.find((s) => s.entry === lv.entry)?.steps ?? [];
    return new Set([lv.entry, ...lv.steps.map((i) => steps[i]?.block).filter((b): b is string => !!b)]);
  }, [lv, d]);
  const isRunningEdge = (e: Edge) => !!lv && (
    (e.kind === "calls" && e.from === lv.entry && runningIds.has(e.to))
    || ((e.kind === "reads" || e.kind === "writes" || e.kind === "creates" || e.kind === "removes") && e.from !== lv.entry && runningIds.has(e.from)));
  // The value each block shows while watching.
  const valueOf = useMemo(() => new Map((d ? reportersOf(d) : []).map((r) => [r.block, r.reporter])), [d]);
  const shownValue = (id: string) => { const r = valueOf.get(id); return r ? values.value[r] : undefined; };

  /** What gives a row its starting value: a
   * slider (the chart marks it, or a slider `initial-<name>` exists) or `setup` (it sets it, or
   * the chart's description says what it starts at). */
  const setBy = (v: Block) => (d ? startOf(d, v) : null);
  const startsRow = (p: Block) => (d ? rowStartedBy(d, p) : null);
  // A built concept block runs when its code runs, or when the procedure that calls it does.
  const conceptRunning = (b: Block) => !!b.code && (runningIds.has(b.code)
    || (d?.edges ?? []).some((e) => e.kind === "calls" && e.to === b.code && runningIds.has(e.from)));
  return { chart, byId, kindOfId, vars, anyConcept, conceptView, entryId, top, visible, pos, hasCode, hasConcepts, isFlowStep, setupBox, rect, near, lv, runningIds, isRunningEdge, shownValue, setBy, startsRow, conceptRunning };
}
