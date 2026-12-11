// A concept chart as a list of lines of text, to paste or import into the Flowchart in one
// step, and a chart back as such a list. The form is described in
// `docs/flowchart-text.md`:
//
//   social: Evidence base                      a block: its kind, a colon and its name
//   state: Debt @ Households | what it is      a state of an agent type (or "globals", "patches");
//                                              after the bar, its description
//   Evidence base -> Rebate design             a line from one block to another, or a chain
//   Eligible? -yes-> Pay -- Eligible? -no-> Stop    (one line each when there are several)
//   Rainfall -+-> Debt                         an influence with a sign; -minus-> is the other
//   Choose -expand-> Grow                      one answer of a decision with more than two
//
// A line that starts with # is a comment. A name a line of arrows uses that no block line
// declared is the chart's block of that name, or else a new social process. This file is free of
// the page so it can be tested (`app/tests/flowoutline.test.ts`).

import type { ConceptEdit } from "./concept";
import { type ConceptEdgeKind, type ConceptKind, type Sign, nextConceptId, storedAs } from "./shapes";

/** What the import reads of a block already in the chart. */
export interface ChartBlock { id: string; kind: string; role?: string | null; name: string; owner?: string | null; container?: string | null; x: number; y: number; height?: number; width?: number }
/** What it reads of a line already in the chart. */
export interface ChartLine { from: string; to: string; kind: string; sign?: Sign | null; label?: string | null }

export interface OutlineProblem { line: number; text: string; message: string }

export interface OutlineResult {
  edits: ConceptEdit[];
  /** The blocks the text declares and the lines it adds. */
  blocks: number;
  lines: number;
  /** Blocks only an arrow named, made as social processes. */
  implied: number;
  problems: OutlineProblem[];
}

const KIND_WORDS: Record<string, ConceptKind> = {
  natural: "natural", nature: "natural", "natural process": "natural",
  social: "social", process: "social", step: "social", "social process": "social",
  decision: "decision", choice: "decision", question: "decision",
  state: "state", variable: "state", stock: "state",
  agent: "agent", "agent type": "agent", agents: "agent", "agent-type": "agent",
  note: "note", text: "note",
};

/** The word the text form uses for a kind. */
export const KIND_WORD: Record<ConceptKind, string> = {
  natural: "natural", social: "social", decision: "decision", state: "state", agent: "agent", note: "note",
};

const FIXED: Record<string, string> = { globals: "agent:OBSERVER", global: "agent:OBSERVER", observer: "agent:OBSERVER", world: "agent:OBSERVER", patches: "agent:PATCHES", patch: "agent:PATCHES" };

const BLOCK_LINE = /^([A-Za-z][A-Za-z -]*?)\s*:\s*(.+)$/;
// An arrow has a space before it and after it, so a hyphen in a name is only a hyphen.
const ARROW = /\s+-{1,2}(?:([^\s>-](?:[^>]*?[^\s>-])?)-{1,2})?>\s+/g;

/** A line of arrows split into its names and what is written on each arrow. */
function splitArrows(line: string): { names: string[]; labels: string[] } | null {
  const names: string[] = [], labels: string[] = [];
  let last = 0;
  for (const m of line.matchAll(ARROW)) {
    names.push(line.slice(last, m.index).trim());
    labels.push((m[1] ?? "").trim());
    last = m.index! + m[0].length;
  }
  if (!names.length) return null;
  names.push(line.slice(last).trim());
  return { names, labels };
}

/** Whether `text` looks like a list in this form (one line of arrows or one block line), as opposed
 * to a sentence to paste as a note. */
export function looksLikeOutline(text: string): boolean {
  return text.split(/\r?\n/).some((raw) => {
    const l = raw.trim();
    if (!l || l.startsWith("#")) return false;
    const b = BLOCK_LINE.exec(l);
    if (b && KIND_WORDS[b[1].trim().toLowerCase()]) return true;
    const a = splitArrows(l);
    return !!a && a.names.every((n) => n.length > 0);
  });
}

/** The edits that add what `text` says to a chart that has `blocks` and `lines`: new blocks are
 * placed in rows below the chart's own (or, in an empty chart, by the chart's own layout). */
export function parseOutline(text: string, blocks: ChartBlock[], lines: ChartLine[]): OutlineResult {
  const problems: OutlineProblem[] = [];
  const edits: ConceptEdit[] = [];
  const used = blocks.map((b) => b.id);
  const key = (n: string) => n.trim().toLowerCase().replace(/\s+/g, " ");
  const concept = blocks.filter((b) => b.id.startsWith("concept:"));
  const byName = new Map<string, { id: string; kind: ConceptKind | null }>();
  const kindOf = (b: ChartBlock): ConceptKind | null => {
    if (b.kind === "process") return b.role === "natural" ? "natural" : "social";
    return ["state", "decision", "agent", "note"].includes(b.kind) ? (b.kind as ConceptKind) : null;
  };
  for (const b of concept) byName.set(key(b.name), { id: b.id, kind: kindOf(b) });
  const declared: { line: number; text: string; kind: ConceptKind; name: string; owner?: string; description?: string; id: string }[] = [];
  const arrows: { line: number; text: string; names: string[]; labels: string[] }[] = [];

  const rows = text.split(/\r?\n/);
  rows.forEach((raw, i) => {
    const line = raw.trim();
    if (!line || line.startsWith("#")) return;
    const at = i + 1;
    const arrow = splitArrows(line);
    if (arrow) {
      if (arrow.names.some((n) => !n)) { problems.push({ line: at, text: line, message: "a line of arrows needs a name on each side" }); return; }
      arrows.push({ line: at, text: line, ...arrow });
      return;
    }
    const m = BLOCK_LINE.exec(line);
    const kind = m && KIND_WORDS[m[1].trim().toLowerCase()];
    if (!m || !kind) {
      problems.push({ line: at, text: line, message: m ? `"${m[1].trim()}" is not a kind of block (natural, social, decision, state, agent, note)` : "not a block line (kind: name) or a line of arrows (a -> b)" });
      return;
    }
    let rest = m[2].trim(), description: string | undefined;
    const bar = rest.indexOf("|");
    if (bar >= 0) { description = rest.slice(bar + 1).trim() || undefined; rest = rest.slice(0, bar).trim(); }
    let owner: string | undefined;
    const at2 = rest.lastIndexOf(" @ ");
    if (at2 >= 0) { owner = rest.slice(at2 + 3).trim(); rest = rest.slice(0, at2).trim(); }
    if (!rest) { problems.push({ line: at, text: line, message: "a block needs a name" }); return; }
    if (owner && kind !== "state") { problems.push({ line: at, text: line, message: "only a state can belong to an agent type (state: name @ agent type)" }); return; }
    if (byName.has(key(rest)) && kind !== "note") { problems.push({ line: at, text: line, message: `a block named "${rest}" is already in the chart` }); return; }
    const id = nextConceptId([...used, ...declared.map((d) => d.id)]);
    declared.push({ line: at, text: line, kind, name: rest, owner, description, id });
    if (kind !== "note") byName.set(key(rest), { id, kind });
  });

  // Names a line of arrows uses that nothing declared become social processes.
  const implied: { id: string; name: string }[] = [];
  const find = (name: string): { id: string; kind: ConceptKind | null } => {
    const k = key(name);
    let hit = byName.get(k);
    if (!hit) {
      const id = nextConceptId([...used, ...declared.map((d) => d.id), ...implied.map((d) => d.id)]);
      implied.push({ id, name });
      hit = { id, kind: "social" };
      byName.set(k, hit);
    }
    return hit;
  };

  type Pending = { line: number; text: string; from: string; to: string; kind?: ConceptEdgeKind; sign?: Sign; label?: string };
  const joins: Pending[] = [];
  for (const a of arrows) {
    for (let n = 0; n + 1 < a.names.length; n++) {
      const from = find(a.names[n]), to = find(a.names[n + 1]);
      const word = a.labels[n].toLowerCase();
      const p: Pending = { line: a.line, text: a.text, from: from.id, to: to.id };
      if (word === "yes" || word === "no") {
        if (from.kind !== "decision") { problems.push({ line: a.line, text: a.text, message: `"${a.names[n]}" is not a decision, so it has no ${word} branch` }); continue; }
        p.kind = word;
      } else if (word === "+" || word === "plus") { p.sign = "+"; p.kind = "influences"; }
      else if (word === "minus" || word === "neg" || word === "−") { p.sign = "-"; p.kind = "influences"; }
      else if (word === "influences") p.kind = "influences";
      else if (word === "leads" || word === "leads to") p.kind = "leadsTo";
      else if (word) {
        if (from.kind !== "decision") { problems.push({ line: a.line, text: a.text, message: `only a decision's answers are labeled: "${a.names[n]}" is not a decision (use yes, no, +, minus, influences or leads)` }); continue; }
        p.kind = "outcome"; p.label = a.labels[n];
      }
      joins.push(p);
    }
  }

  // Placement: an empty chart is laid out by the chart; otherwise new blocks go in rows below it.
  const fresh = [...declared.map((d) => ({ id: d.id, kind: d.kind, name: d.name })), ...implied.map((d) => ({ id: d.id, kind: "social" as ConceptKind, name: d.name }))];
  const top = concept.filter((b) => !b.container);
  const baseY = top.length ? Math.max(...top.map((b) => b.y + (b.height ?? 56))) + 80 : 0;
  const baseX = top.length ? Math.min(...top.map((b) => b.x)) : 0;
  const perRow = 4;
  const place = (n: number) => ({ x: baseX + (n % perRow) * 240, y: baseY + Math.floor(n / perRow) * 120 });
  const ownerId = (name: string): string | null => {
    const k = key(name);
    if (FIXED[k]) return FIXED[k];
    const hit = byName.get(k);
    return hit && hit.kind === "agent" ? hit.id : null;
  };
  const added: ConceptEdit[] = [];
  let n = 0;
  for (const f of fresh) {
    const d = declared.find((x) => x.id === f.id);
    let owner: string | null = null;
    if (d?.owner) {
      owner = ownerId(d.owner);
      if (!owner) { problems.push({ line: d.line, text: d.text, message: `"${d.owner}" is not an agent type of the chart (or globals, patches)` }); continue; }
    }
    const s = storedAs(f.kind);
    added.push({ op: "add", block: { id: f.id, kind: s.kind, role: s.role, name: f.name, ...(owner ? { owner } : {}), ...place(n++), ...(d?.description ? { description: d.description } : {}) } });
  }
  const added_ids = new Set(added.flatMap((e) => (e.op === "add" ? [e.block.id] : [])));
  const seen = new Set(lines.map((l) => `${l.from}>${l.to}`));
  let lineCount = 0;
  const connects: ConceptEdit[] = [];
  for (const j of joins) {
    const id = `${j.from}>${j.to}`;
    if (seen.has(id)) { problems.push({ line: j.line, text: j.text, message: "these two blocks are already joined" }); continue; }
    if (![j.from, j.to].every((x) => added_ids.has(x) || blocks.some((b) => b.id === x))) continue;
    seen.add(id);
    lineCount++;
    connects.push({ op: "connect", from: j.from, to: j.to, ...(j.kind ? { kind: j.kind } : {}), ...(j.sign ? { sign: j.sign } : {}), ...(j.label ? { label: j.label } : {}) });
  }
  edits.push(...added, ...connects);
  if (added.length && !top.length) edits.push({ op: "layout" });
  return { edits, blocks: added.length, lines: lineCount, implied: implied.length, problems };
}

/** A chart as the text form lists it: the blocks, then the lines. */
export function outlineOf(blocks: ChartBlock[], lines: ChartLine[]): string {
  const concept = blocks.filter((b) => b.id.startsWith("concept:"));
  const name = new Map(concept.map((b) => [b.id, b.name]));
  const kindWord = (b: ChartBlock): string => {
    if (b.kind === "process") return b.role === "natural" ? "natural" : "social";
    return b.kind;
  };
  const out: string[] = [];
  const order = (b: ChartBlock) => (b.kind === "agent" ? 0 : 1);
  for (const b of [...concept].sort((a, c) => order(a) - order(c))) {
    let l = `${kindWord(b)}: ${b.name}`;
    const owner = b.kind === "state" ? b.owner : null;
    if (owner) l += ` @ ${owner === "agent:OBSERVER" ? "globals" : owner === "agent:PATCHES" ? "patches" : name.get(owner) ?? owner}`;
    out.push(l);
  }
  if (out.length) out.push("");
  for (const e of lines) {
    if (!name.has(e.from) || !name.has(e.to)) continue;
    if (!["leadsTo", "yes", "no", "outcome", "influences"].includes(e.kind)) continue;
    const word = e.kind === "yes" || e.kind === "no" ? e.kind : e.kind === "outcome" ? e.label ?? "" : e.sign === "+" ? "+" : e.sign === "-" ? "minus" : "";
    out.push(`${name.get(e.from)} ${word ? `-${word}->` : "->"} ${name.get(e.to)}`);
  }
  return out.join("\n");
}
