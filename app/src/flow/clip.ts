// Copying blocks and notes of a concept chart and pasting them into any chart, of this model or
// another (Ctrl+C, Ctrl+X, Ctrl+V). The copy keeps the edges between the blocks copied and an
// agent type's rows; pasted, they are one batch of the chart's own edits, so one change that
// Undo takes back.

import type { ConceptEdit } from "./concept";
import type { NoteStyle } from "./text";
import { type ConceptEdgeKind, type Side, nextConceptId } from "./shapes";

interface B {
  id: string; kind: string; role?: string | null; name: string; owner?: string | null; detail?: string | null;
  description?: string | null; code?: string | null; parts?: string[]; slider?: boolean; conventions?: string[];
  style?: NoteStyle | null; container?: string | null; x: number; y: number;
}
interface E {
  from: string; to: string; kind: string; sign?: "+" | "-" | null; slider?: boolean | null; label?: string | null;
  fromSide?: Side | null; toSide?: Side | null;
}
export interface Chart { blocks: B[]; edges: E[] }

const CONCEPT_EDGES = new Set(["influences", "leadsTo", "yes", "no", "outcome"]);
const isConceptId = (id: string) => id.startsWith("concept:");

/** What was copied: the blocks, with the name of each one's agent type, and their edges. */
export interface Clip {
  /** The model and chart copied from. */
  model: string; chart: string | null;
  blocks: (B & { ownerName?: string })[];
  edges: E[];
}

/** The clipboard's type for a copy, beside the names as plain text. */
export const CLIP_TYPE = "application/x-logos-flow+json";

/** A copy of the chart's blocks `ids` (an agent type with its rows), or null when none of them
 * is a concept block. */
export function copyOf(c: Chart, ids: string[], model: string, chart: string | null): Clip | null {
  const want = new Set(ids.filter(isConceptId));
  for (const b of c.blocks) if (b.container && want.has(b.container) && isConceptId(b.id)) want.add(b.id);
  const blocks = c.blocks.filter((b) => want.has(b.id));
  if (!blocks.length) return null;
  const byId = new Map(c.blocks.map((b) => [b.id, b]));
  return {
    model, chart,
    blocks: blocks.map((b) => {
      const ownerName = b.owner && isConceptId(b.owner) ? byId.get(b.owner)?.name : undefined;
      return ownerName ? { ...b, ownerName } : { ...b };
    }),
    edges: c.edges.filter((e) => CONCEPT_EDGES.has(e.kind) && want.has(e.from) && want.has(e.to)).map((e) => ({ ...e })),
  };
}

/** The copy's names, one to a line, for pasting as text elsewhere. */
export const clipText = (clip: Clip) => clip.blocks.filter((b) => !b.container).map((b) => b.name).join("\n");

/** Reads a copy from the clipboard's text, or null when it isn't one. */
export function readClip(json: string | undefined | null): Clip | null {
  if (!json) return null;
  try {
    const c = JSON.parse(json) as Clip;
    return Array.isArray(c?.blocks) && Array.isArray(c?.edges) ? c : null;
  } catch {
    return null;
  }
}

/** The middle of the copy's blocks. */
export function clipMiddle(clip: Clip): { x: number; y: number } {
  const xs = clip.blocks.map((b) => b.x), ys = clip.blocks.map((b) => b.y);
  return { x: (Math.min(...xs) + Math.max(...xs)) / 2, y: (Math.min(...ys) + Math.max(...ys)) / 2 };
}

/** The edits that paste the copy into chart `c`, moved by `shift`, with new ids; and those ids.
 * Pasted into the model copied from, a block keeps the code it stands for unless the chart
 * already has a block standing for it; into another model, it is planned. An agent type left
 * out of the copy is the chart's agent type of the same name, if it has one. */
export function pasteEdits(clip: Clip, c: Chart, shift: { dx: number; dy: number }, sameModel: boolean): { edits: ConceptEdit[]; ids: string[] } {
  const used = c.blocks.map((b) => b.id);
  const ids = new Map<string, string>();
  for (const b of clip.blocks) {
    const id = nextConceptId([...used, ...ids.values()]);
    ids.set(b.id, id);
  }
  const agents = new Map(c.blocks.filter((b) => b.kind === "agent" && isConceptId(b.id)).map((b) => [b.name, b.id]));
  const codes = new Set(c.blocks.flatMap((b) => (b.code ? [b.code] : [])));
  const owner = (b: Clip["blocks"][number]) => {
    if (!b.owner) return null;
    if (ids.has(b.owner)) return ids.get(b.owner)!;
    if (!isConceptId(b.owner)) return b.owner;
    return (b.ownerName && agents.get(b.ownerName)) ?? null;
  };
  const edits: ConceptEdit[] = [];
  for (const b of clip.blocks) {
    const id = ids.get(b.id)!;
    const code = sameModel && b.code && !codes.has(b.code) ? b.code : null;
    edits.push({ op: "add", block: {
      id, kind: b.kind, role: b.role ?? null, name: b.name, owner: owner(b),
      x: b.x + shift.dx, y: b.y + shift.dy,
      ...(b.detail ? { detail: b.detail } : {}),
      ...(b.description ? { description: b.description } : {}),
      ...(code ? { code } : {}),
      ...(b.slider ? { slider: true } : {}),
      ...(b.conventions?.length ? { conventions: b.conventions } : {}),
      ...(b.style ? { style: b.style } : {}),
    } });
    if (sameModel && b.parts?.length) edits.push({ op: "parts", id, parts: b.parts });
  }
  for (const e of clip.edges) {
    const from = ids.get(e.from), to = ids.get(e.to);
    if (!from || !to) continue;
    edits.push({ op: "connect", from, to, kind: e.kind as ConceptEdgeKind, ...(e.sign ? { sign: e.sign } : {}), ...(e.label ? { label: e.label } : {}) });
    if (e.slider != null) edits.push({ op: "changeEdge", from, to, slider: e.slider });
    if (e.fromSide || e.toSide) edits.push({ op: "attach", from, to, ...(e.fromSide ? { fromSide: e.fromSide } : {}), ...(e.toSide ? { toSide: e.toSide } : {}) });
  }
  return { edits, ids: [...ids.values()] };
}
