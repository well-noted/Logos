import { type Route } from "../route";
import {
  type ChartSettings, type ConceptKind, type ConceptMark, type LegendMark, blockMark, conceptKindOf, conceptLegend, edgeSlider, edgeValue,
  isConcept, isConceptEdge,
} from "../shapes";
import { type Drawn, type Proposal } from "../proposals";
import { type Block, type Edge, type Diagram, KIND_LABEL, agentName } from "../types";

/** The tooltip of a proposed block or edge: who proposed what, and the old values. */
export function proposalTitle(pr: Drawn, items: Proposal[], by?: string): string {
  const what = items.filter((p) => pr.ids.includes(p.id)).map((p) => p.summary).join("; ");
  return `Proposed${by ? ` by ${by}` : ""}: ${what}${pr.was ? `\n${pr.was}` : ""}`;
}

/** Blocks renamed in the code since the last read: a saved block that went missing, and one
 * new block of the same kind (and, for a variable, the same agent) that took its place. */
export function renamed(before: Diagram | null, after: Diagram): [string, string][] {
  if (!before || after.missing.length === 0) return [];
  const old = new Map(before.blocks.map((b) => [b.id, b]));
  const now = new Set(after.blocks.map((b) => b.id));
  const out: [string, string][] = [];
  const sameKind = (a: Block, b: Block) => a.kind === b.kind && a.state === "bound" && b.state === "bound"
    && (a.kind !== "variable" || a.owner === b.owner);
  for (const id of after.missing) {
    const was = old.get(id);
    if (!was || now.has(id)) continue;
    const gone = before.blocks.filter((b) => !now.has(b.id) && sameKind(b, was));
    const came = after.blocks.filter((b) => !old.has(b.id) && sameKind(b, was));
    if (gone.length === 1 && came.length === 1) out.push([id, came[0].id]);
  }
  return out;
}

export function clip(s: string, n: number) {
  return s.length > n ? s.slice(0, n - 1) + "…" : s;
}

export function subtitle(b: Block, d: Diagram | null): string {
  if (b.entry) return b.entry;
  if ((b.kind === "process" || b.kind === "reporter") && b.owner) return `${b.kind === "reporter" ? "reporter, " : ""}${agentName(d, b.owner)}`;
  if (b.kind === "reporter") return "reporter";
  if (b.kind === "metric") return clip(b.detail?.replace(/^BehaviorSpace metric: .*/, "BehaviorSpace metric") ?? "output", 28);
  return clip(b.detail ?? KIND_LABEL[b.kind].toLowerCase(), 28);
}

/** A curve from the side of `a` facing `b` to the side of `b` facing `a`. Blocks in the same
 * column join on their right sides with a loop out. */
export function edgePath(a: { x: number; y: number; w: number; h: number }, b: { x: number; y: number; w: number; h: number }): string {
  const ay = a.y + a.h / 2, by = b.y + b.h / 2;
  if (b.x >= a.x + a.w) {
    const x1 = a.x + a.w, x2 = b.x, c = Math.max(30, (x2 - x1) / 2);
    return `M${x1} ${ay}C${x1 + c} ${ay} ${x2 - c} ${by} ${x2} ${by}`;
  }
  if (b.x + b.w <= a.x) {
    const x1 = a.x, x2 = b.x + b.w, c = Math.max(30, (x1 - x2) / 2);
    return `M${x1} ${ay}C${x1 - c} ${ay} ${x2 + c} ${by} ${x2} ${by}`;
  }
  const x1 = a.x + a.w, x2 = b.x + b.w, c = 40 + Math.min(80, Math.abs(by - ay) / 4);
  return `M${x1} ${ay}C${x1 + c} ${ay} ${x2 + c} ${by} ${x2} ${by}`;
}

export function edgeTitle(e: Edge, byId: Map<string, Block>, d: Diagram | null): string {
  const name = (id: string) => byId.get(id)?.name ?? id;
  const verb = {
    calls: "calls", runsAfter: "is followed by", reads: "reads", writes: "writes", creates: "creates", removes: "removes",
    leadsTo: "leads to", yes: "if yes, leads to", no: "if no, leads to", outcome: `if "${e.label ?? ""}", leads to`, influences: "influences",
  }[e.kind];
  const parts = [`${name(e.from)} ${verb} ${name(e.to)}`];
  if (e.sign) parts.push(e.sign === "+" ? "more means more" : "more means less");
  if (isConceptEdge(e.kind)) return parts.join(", ");
  if (e.context) parts.push(`as ${agentName(d, e.context)}`);
  if (e.count > 1) parts.push(`${e.count} places`);
  if (e.conditional) parts.push("only when a condition holds");
  if (e.planned) parts.push("planned, no code yet");
  return parts.join(", ");
}

/** The legend's entries, for what the page draws: the lines between the lanes, a concept
 * chart's shapes, edges and marks (all of them for a blank model, as a start), and the colors of
 * the code's blocks. */
export function legendMarks(blocks: Block[], edges: Edge[], routed: Route[], chart: ChartSettings, blank: boolean): { mark: LegendMark; label: string }[] {
  const marks: { mark: LegendMark; label: string }[] = [];
  // The lines between the lanes, by what they mean.
  if (routed.some((r) => r.write)) marks.push({ mark: { route: "write" }, label: "A step changes it" });
  if (routed.some((r) => !r.write)) marks.push({ mark: { route: "read" }, label: "Used by" });
  const kinds = new Set(blocks.map((b) => conceptKindOf(b)).filter((k): k is ConceptKind => !!k));
  if (kinds.size > 0 || blank) {
    const lines = new Set(edges.map((e) => e.kind).filter(isConceptEdge));
    const used = new Set(blocks.map(blockMark).filter((m): m is ConceptMark => !!m));
    const byId = new Map(blocks.map((b) => [b.id, b]));
    const kindOf = (id: string) => { const b = byId.get(id); return b ? conceptKindOf(b) : null; };
    if (edges.some((e) => edgeValue(kindOf, e) && edgeSlider(e, chart))) used.add("slider");
    marks.push(...conceptLegend(chart, kinds, lines, used));
  }
  const code: [string, string][] = [["agent", "Agent type"], ["parameter", "Parameter"], ["process", "Process"], ["reporter", "Reporter"], ["decision", "Decision rule"], ["metric", "Output"], ["data", "Data file"], ["analysis", "Analysis"]];
  for (const [k, l] of code) if (blocks.some((b) => !isConcept(b.id) && b.kind === k)) marks.push({ mark: { code: k }, label: l });
  if (edges.some((e) => !isConceptEdge(e.kind) && e.conditional)) marks.push({ mark: { dashed: true }, label: "only when a condition holds" });
  return marks;
}
