// Chart edits the assistant proposed, as the Flowchart draws them:
// a new block or edge where it would go, a changed one with the change and its old values in
// its tooltip, and a block or edge that goes away with a dashed outline, all slightly
// translucent with approve and dismiss buttons. The pure parts are here; the canvas is in
// tab.tsx. Nothing reaches `<model>.flow.json` until the user approves.

import type { Block, Diagram, Edge } from "./types";
import { CONCEPT_LABEL, conceptKindOf } from "./shapes";

/** The kinds of change the approval setting covers (`logos_project::flow::proposal::ChangeKind`). */
export type ChangeKind = "add" | "change" | "remove" | "chart" | "build" | "fill";

export const CHANGE_KINDS: ChangeKind[] = ["add", "change", "remove", "chart", "build", "fill"];

export const CHANGE_LABEL: Record<ChangeKind, string> = {
  add: "Adding blocks and edges",
  change: "Changing names, kinds, owners, descriptions, signs, kinds of edge and marks",
  remove: "Removing blocks and edges",
  chart: "Chart settings and Lay out again",
  build: "Build code (changes the model's code)",
  fill: "Fill in (changes the marked lines of the code)",
};

/** One proposed chart edit (`logos_project::flow::proposal::Proposal`). */
export interface Proposal {
  id: number;
  edit: { op: string; [k: string]: unknown };
  kind: ChangeKind;
  summary: string;
  /** The blocks it adds, changes or removes. */
  blocks: string[];
  /** The edges it adds, changes or removes, as [from, to]. */
  edges: [string, string][];
  /** Earlier proposals it needs. */
  needs: number[];
}

export interface ProposalsView { by: string; items: Proposal[] }

/** `ids` and every proposal they need, in the order they wait: approving an edge to a
 * proposed block approves the block too. */
export function withNeeds(items: Proposal[], ids: number[]): number[] {
  const take = new Set(ids);
  for (let grew = true; grew;) {
    grew = false;
    for (const p of items) {
      if (!take.has(p.id)) continue;
      for (const n of p.needs) if (!take.has(n)) { take.add(n); grew = true; }
    }
  }
  return items.map((p) => p.id).filter((i) => take.has(i));
}

/** `ids` and every proposal that needs one of them: dismissing a block dismisses the proposed
 * edges that need it. */
export function withDependents(items: Proposal[], ids: number[]): number[] {
  const take = new Set(ids);
  for (let grew = true; grew;) {
    grew = false;
    for (const p of items) {
      if (!take.has(p.id) && p.needs.some((n) => take.has(n))) { take.add(p.id); grew = true; }
    }
  }
  return items.map((p) => p.id).filter((i) => take.has(i));
}

/** How a block or edge is drawn while a proposal waits. */
export interface Drawn {
  status: "added" | "changed" | "removed";
  /** The proposals that touch it, in the order they wait. */
  ids: number[];
  /** For a changed one, its old values, for the tooltip. */
  was?: string;
}

export const edgeKey = (from: string, to: string) => `${from}>${to}`;

const quote = (s: string) => `"${s}"`;

/** What a block was before a change, in words: only what differs. */
export function blockWas(old: Block, now: Block, names: (id?: string | null) => string): string | undefined {
  const parts: string[] = [];
  if (old.name !== now.name) parts.push(`name ${quote(old.name)}`);
  const ok = conceptKindOf(old), nk = conceptKindOf(now);
  if (ok && ok !== nk) parts.push(`kind ${CONCEPT_LABEL[ok].toLowerCase()}`);
  if ((old.owner ?? "") !== (now.owner ?? "")) parts.push(old.owner ? `owner ${names(old.owner)}` : "no owner");
  if ((old.description ?? "") !== (now.description ?? "")) parts.push(old.description ? `description ${quote(old.description)}` : "no description");
  if ((old.detail ?? "") !== (now.detail ?? "")) parts.push(old.detail ? `one of them ${quote(old.detail)}` : "no name for one of them");
  if (!!old.slider !== !!now.slider) parts.push(old.slider ? "a slider" : "set in setup");
  if ((old.conventions ?? []).join() !== (now.conventions ?? []).join()) parts.push(old.conventions?.length ? "varies at random" : "no random variation");
  return parts.length ? `Was: ${parts.join("; ")}` : undefined;
}

/** What an edge was before a change, in words. */
export function edgeWas(old: Edge, now: Edge): string | undefined {
  const parts: string[] = [];
  if (old.kind !== now.kind) parts.push(`kind ${old.kind === "leadsTo" ? "leads to" : old.kind}`);
  if ((old.sign ?? "") !== (now.sign ?? "")) parts.push(old.sign ? `sign ${old.sign === "+" ? "+" : "−"}` : "no sign");
  if ((old.slider ?? null) !== (now.slider ?? null)) parts.push(old.slider == null ? "the chart's default value" : old.slider ? "its value a slider" : "its value set in setup");
  return parts.length ? `Was: ${parts.join("; ")}` : undefined;
}

/** The diagram the canvas draws while proposals wait: the diagram with them made (`proposed`,
 * from the host), plus the blocks and edges they remove, and how each touched block and edge
 * is drawn. Chart settings and Lay out again are left to the bar above the canvas. */
export function mergeProposed(current: Diagram, proposed: Diagram, items: Proposal[]): {
  diagram: Diagram; blocks: Map<string, Drawn>; edges: Map<string, Drawn>; chart: Proposal[];
} {
  const now = new Map(proposed.blocks.map((b) => [b.id, b]));
  const old = new Map(current.blocks.map((b) => [b.id, b]));
  const conceptEdges = (d: Diagram) => new Map(d.edges.filter((e) => ["leadsTo", "yes", "no", "outcome", "influences"].includes(e.kind)).map((e) => [edgeKey(e.from, e.to), e]));
  const nowEdges = conceptEdges(proposed), oldEdges = conceptEdges(current);
  const names = (id?: string | null) => {
    if (!id) return "";
    if (id === "agent:OBSERVER") return "the world";
    if (id === "agent:PATCHES") return "patches";
    const b = now.get(id) ?? old.get(id);
    return b ? quote(b.name) : id;
  };
  const blocks = new Map<string, Drawn>();
  const edges = new Map<string, Drawn>();
  const mark = (map: Map<string, Drawn>, key: string, status: Drawn["status"], id: number, was?: string) => {
    const d = map.get(key);
    if (!d) { map.set(key, { status, ids: [id], was }); return; }
    if (!d.ids.includes(id)) d.ids.push(id);
    // Added, then changed by a later proposal, is still added; anything removed goes away.
    if (status === "removed" || d.status === "changed" && status === "added") d.status = status;
    if (was && d.status === "changed") d.was = was;
  };
  const chart: Proposal[] = [];
  for (const p of items) {
    if (p.kind === "chart") { chart.push(p); continue; }
    for (const id of p.blocks) {
      const o = old.get(id), n = now.get(id);
      if (!o && n) mark(blocks, id, "added", p.id);
      else if (o && !n) {
        mark(blocks, id, "removed", p.id);
        // Its edges go with it.
        for (const [k, e] of oldEdges) if (e.from === id || e.to === id) mark(edges, k, "removed", p.id);
      } else if (o && n) mark(blocks, id, "changed", p.id, blockWas(o, n, names));
    }
    for (const [from, to] of p.edges) {
      const k = edgeKey(from, to), o = oldEdges.get(k), n = nowEdges.get(k);
      if (!o && n) mark(edges, k, "added", p.id);
      else if (o && !n) mark(edges, k, "removed", p.id);
      else if (o && n) mark(edges, k, "changed", p.id, edgeWas(o, n));
    }
  }
  const removedBlocks = current.blocks.filter((b) => !now.has(b.id) && blocks.get(b.id)?.status === "removed");
  const removedEdges = current.edges.filter((e) => !nowEdges.has(edgeKey(e.from, e.to)) && edges.get(edgeKey(e.from, e.to))?.status === "removed");
  return {
    diagram: { ...proposed, blocks: [...proposed.blocks, ...removedBlocks], edges: [...proposed.edges, ...removedEdges] },
    blocks, edges, chart,
  };
}

/** The proposal ids a turn's `flow.concept` cards made, from their results. */
export function turnProposals(tools: { capability: string; ok: boolean; resultText: string }[]): number[] {
  const out: number[] = [];
  for (const t of tools) {
    if (t.capability !== "flow.concept" || !t.ok) continue;
    try {
      const r = JSON.parse(t.resultText) as { waiting?: { id: number }[] };
      for (const w of r.waiting ?? []) out.push(w.id);
    } catch { /* not a result */ }
  }
  return out;
}
