// Reshaping a concept chart: merging steps into one concept, breaking a
// concept apart into the steps of the code it stands for, turning a step into a note beside the
// flow, and dropping a step from the chart. Each is one batch of the chart's own edits, so it
// is one change that Undo takes back; the flow is laid out again after it, and the code is
// never changed (a concept only stands for code; crates/logos-project/src/flow/draft.rs drafts
// the chart from it).

import type { ConceptEdit } from "./concept";
import { conceptKindOf, storedAs } from "./shapes";

interface B { id: string; kind: string; role?: string | null; name: string; owner?: string | null; code?: string | null; parts?: string[]; x: number; y: number }
interface E { from: string; to: string; kind: string; label?: string | null }
interface S { entry: string; steps: { block: string }[] }
export interface Chart { blocks: B[]; edges: E[]; schedules?: S[] }

const FLOW = new Set(["leadsTo", "yes", "no", "outcome"]);
const isStep = (b: B) => ["natural", "social", "decision"].includes(conceptKindOf(b) ?? "");

/** The steps of the chart's flow, in the order the flow reaches them (then top to bottom). */
export function flowOrder(c: Chart, ids: string[]): string[] {
  const want = new Set(ids);
  const flow = c.edges.filter((e) => FLOW.has(e.kind));
  const led = new Set(flow.map((e) => e.to));
  const starts = c.blocks.filter((b) => isStep(b) && !led.has(b.id)).sort((a, b) => a.y - b.y || a.x - b.x);
  const seen: string[] = [];
  const visit = (id: string) => {
    if (seen.includes(id)) return;
    seen.push(id);
    // The yes branch before the rest, as the layout places it.
    const next = flow.filter((e) => e.from === id).sort((a, b) => Number(b.kind === "yes") - Number(a.kind === "yes"));
    for (const e of next) visit(e.to);
  };
  for (const s of starts) visit(s.id);
  const pos = (id: string) => c.blocks.find((b) => b.id === id);
  const rest = ids.filter((id) => !seen.includes(id)).sort((a, b) => (pos(a)?.y ?? 0) - (pos(b)?.y ?? 0));
  return [...seen.filter((id) => want.has(id)), ...rest];
}

/** What a block stands for in the code: its parts, or its code. */
export const standsFor = (b: B): string[] => (b.parts?.length ? b.parts : b.code ? [b.code] : []);

/** A step's name, in the words it starts with: "Harvest and sell wheat" is harvest, and, sell, wheat. */
const words = (name: string) => name.replace(/[?.]$/, "").split(/[\s;,]+/).filter(Boolean);

const MONTH = /^(January|February|March|April|May|June|July|August|September|October|November|December)\?$/;

/** One name for several steps, sharing their words: "Erode topsoil" and "Restore topsoil" are
 * "Erode and restore topsoil"; a month's decision says when: "In July: harvest and sell wheat". */
export function mergedName(names: string[]): string {
  const months = names.map((n) => MONTH.exec(n)?.[1]).filter(Boolean);
  // A decision other than a month's says when the step after it runs: "Abandon land if debt
  // too high".
  const steps: string[] = [];
  for (let k = 0; k < names.length; k++) {
    const n = names[k];
    if (!/\?$/.test(n)) { steps.push(n); continue; }
    const next = names[k + 1];
    if (MONTH.test(n)) continue;
    if (next && !/\?$/.test(next)) {
      steps.push(`${next} if ${n.replace(/\?$/, "").charAt(0).toLowerCase()}${n.replace(/\?$/, "").slice(1)}`);
      k++;
    }
  }
  // Lower case inside the name; its first letter is a capital again at the end.
  const ws = steps.map((n) => words(n.charAt(0).toLowerCase() + n.slice(1)));
  const groups: string[] = [];
  let i = 0;
  const and = (xs: string[]) => (xs.length < 2 ? xs.join("") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`);
  while (i < ws.length) {
    const w = ws[i];
    let j = i + 1;
    while (j < ws.length && w.length > 1 && ws[j].length > 1 && ws[j][0].toLowerCase() === w[0].toLowerCase()) j++;
    if (j > i + 1) { groups.push(`${w[0]} ${and(ws.slice(i, j).map((s) => s.slice(1).join(" ")))}`); i = j; continue; }
    j = i + 1;
    const last = (s: string[]) => s[s.length - 1].toLowerCase();
    while (j < ws.length && w.length > 1 && ws[j].length > 1 && last(ws[j]) === last(w)) j++;
    if (j > i + 1) { groups.push(`${and(ws.slice(i, j).map((s) => s.slice(0, -1).join(" ")))} ${w[w.length - 1]}`); i = j; continue; }
    groups.push(w.join(" "));
    i++;
  }
  const body = groups.join("; ");
  const named = body || names.join("; ");
  return months.length ? `In ${and(months as string[])}: ${named}` : named.charAt(0).toUpperCase() + named.slice(1);
}

/** Lines from outside a group of blocks into it, and from it out, as lines to and from one block. */
function rewire(c: Chart, group: Set<string>, into: string | null, outOf: string | null): ConceptEdit[] {
  const edits: ConceptEdit[] = [];
  const done = new Set<string>();
  for (const e of c.edges.filter((e) => FLOW.has(e.kind))) {
    const a = group.has(e.from), b = group.has(e.to);
    if (a === b) continue;
    const from = a ? outOf : e.from, to = b ? into : e.to;
    if (!from || !to || from === to || done.has(`${from}>${to}`)) continue;
    done.add(`${from}>${to}`);
    // A line out of a merged decision's branch is the merged step leading on.
    const kind = a ? "leadsTo" : (e.kind as "leadsTo" | "yes" | "no" | "outcome");
    edits.push({ op: "connect", from, to, kind, ...(kind === "outcome" && e.label ? { label: e.label } : {}) });
  }
  return edits;
}

/** Merges steps into one concept at the first one's place, standing for all their code; lines
 * into and out of them go to it. */
export function mergeEdits(c: Chart, ids: string[], id: string): ConceptEdit[] {
  const order = flowOrder(c, ids);
  const blocks = order.map((i) => c.blocks.find((b) => b.id === i)!).filter(Boolean);
  if (blocks.length < 2) return [];
  const steps = blocks.filter((b) => conceptKindOf(b) !== "decision");
  // Natural or social as most of its steps are; a step of the homesteads is social.
  const social = steps.filter((b) => conceptKindOf(b) === "social").length;
  const kind = steps.length === 0 ? "decision" : social * 2 >= steps.length ? "social" : "natural";
  const s = storedAs(kind);
  const owners = [...new Set(blocks.map((b) => b.owner ?? ""))];
  const parts = [...new Set(blocks.flatMap(standsFor))];
  const first = blocks[0];
  const edits: ConceptEdit[] = [{
    op: "add",
    block: { id, kind: s.kind, role: s.role, name: mergedName(blocks.map((b) => b.name)), owner: owners.length === 1 && owners[0] ? owners[0] : null, x: first.x, y: first.y },
  }];
  if (parts.length > 1) edits.push({ op: "parts", id, parts });
  else if (parts.length === 1) edits.push({ op: "change", id, code: parts[0] });
  const group = new Set(order);
  edits.push(...rewire(c, group, id, id));
  edits.push({ op: "remove", ids: order }, { op: "layout" });
  return edits;
}

/** The steps of the code a block can break into: its parts, or the procedures its procedure
 * runs, in order. */
export function splitParts(c: Chart, b: B): string[] {
  if ((b.parts?.length ?? 0) > 1) return b.parts!;
  const s = b.code ? c.schedules?.find((x) => x.entry === b.code) : undefined;
  const steps = (s?.steps ?? []).map((x) => x.block).filter((x, i, all) => x.startsWith("proc:") && all.indexOf(x) === i);
  return steps.length > 1 ? steps : [];
}

/** A name of the code in plain words: `harvest-and-sell-wheat` is "Harvest and sell wheat". */
export const humanized = (name: string) => {
  const s = name.replace(/\?$/, "").split(/[-_]/).filter(Boolean).join(" ");
  return s.charAt(0).toUpperCase() + s.slice(1);
};

/** Breaks a block into one step per part, in a row where it was, joined in order; lines into
 * it go to the first, lines out of it leave the last. `ids` are free concept ids. */
export function splitEdits(c: Chart, id: string, ids: string[]): ConceptEdit[] {
  const b = c.blocks.find((x) => x.id === id);
  if (!b) return [];
  const parts = splitParts(c, b);
  if (parts.length < 2 || ids.length < parts.length) return [];
  const kind = conceptKindOf(b) === "decision" ? "social" : (conceptKindOf(b) as "natural" | "social");
  const s = storedAs(kind);
  const name = (code: string) => humanized(c.blocks.find((x) => x.id === code)?.name ?? code.replace(/^proc:/, "").toLowerCase());
  const edits: ConceptEdit[] = parts.flatMap((code, i): ConceptEdit[] => [
    { op: "add", block: { id: ids[i], kind: s.kind, role: s.role, name: name(code), owner: b.owner ?? null, x: b.x, y: b.y + i * 110 } },
    { op: "change", id: ids[i], code },
  ]);
  for (let i = 1; i < parts.length; i++) edits.push({ op: "connect", from: ids[i - 1], to: ids[i], kind: "leadsTo" });
  edits.push(...rewire(c, new Set([id]), ids[0], ids[parts.length - 1]));
  edits.push({ op: "remove", ids: [id] }, { op: "layout" });
  return edits;
}

/** Lines that went through the blocks go around them: each step before them leads on to each
 * step after them. */
function bridge(c: Chart, ids: Set<string>): ConceptEdit[] {
  const flow = c.edges.filter((e) => FLOW.has(e.kind));
  const before = (id: string): E[] => flow.filter((e) => e.to === id).flatMap((e) => (ids.has(e.from) ? before(e.from) : [e]));
  const after = (id: string): string[] => flow.filter((e) => e.from === id).flatMap((e) => (ids.has(e.to) ? after(e.to) : [e.to]));
  const edits: ConceptEdit[] = [];
  const done = new Set<string>();
  for (const id of ids) {
    for (const p of before(id)) {
      for (const n of after(id)) {
        if (ids.has(p.from) || p.from === n || done.has(`${p.from}>${n}`)) continue;
        done.add(`${p.from}>${n}`);
        edits.push({ op: "connect", from: p.from, to: n, kind: p.kind as "leadsTo" | "yes" | "no" | "outcome", ...(p.kind === "outcome" && p.label ? { label: p.label } : {}) });
      }
    }
  }
  return edits;
}

/** Turns steps into one note beside the flow, saying what they were; the flow goes around them. */
export function noteEdits(c: Chart, ids: string[], id: string): ConceptEdit[] {
  const order = flowOrder(c, ids);
  const blocks = order.map((i) => c.blocks.find((b) => b.id === i)!).filter(Boolean);
  if (!blocks.length) return [];
  const right = Math.max(...c.blocks.filter(isStep).map((b) => b.x)) + 260;
  const s = storedAs("note");
  const text = blocks.length === 1 ? blocks[0].name : `${mergedName(blocks.map((b) => b.name))}`;
  return [
    ...bridge(c, new Set(order)),
    { op: "add", block: { id, kind: s.kind, role: s.role, name: `Also each time step: ${text.charAt(0).toLowerCase()}${text.slice(1)}.`, x: right, y: blocks[0].y } },
    { op: "remove", ids: order },
    { op: "layout" },
  ];
}

/** Drops steps from the chart (not from the code); the flow goes around them. */
export function dropEdits(c: Chart, ids: string[]): ConceptEdit[] {
  const order = flowOrder(c, ids);
  if (!order.length) return [];
  return [...bridge(c, new Set(order)), { op: "remove", ids: order }, { op: "layout" }];
}
