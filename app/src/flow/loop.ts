// The time step as a loop on the concept chart: go leads
// to the first step of the chart's sequence, the steps lead to one another as the chart says,
// and where the sequence ends it leads back to go for the next time step. The lines are the
// view's: the chart file keeps only the steps' own edges.

import { conceptKindOf, isConcept } from "./shapes";

interface B { id: string; kind: string; role?: string | null; code?: string | null; entry?: string | null }
interface E { from: string; to: string; kind: string }

export interface TickLoop {
  /** The procedure the forever button runs: `go`. */
  entry: string;
  /** The steps go runs first, which no other step leads to. */
  first: string[];
  /** Where the sequence ends, back to go: a step that leads nowhere, or a decision's missing branch. */
  last: { id: string; branch?: "yes" | "no" }[];
}

const CHAIN = new Set(["leadsTo", "yes", "no", "outcome"]);

/** The loop of a chart whose steps go runs; null when there is none (no go, or nothing built). */
export function tickLoop(d: { blocks: B[]; edges: E[] }): TickLoop | null {
  const byId = new Map(d.blocks.map((b) => [b.id, b]));
  const entry = byId.has("proc:GO") ? "proc:GO" : d.blocks.find((b) => !isConcept(b.id) && b.entry?.includes("forever"))?.id;
  if (!entry) return null;
  const steps = d.blocks.filter((b) => {
    const k = conceptKindOf(b);
    return k === "natural" || k === "social" || k === "decision";
  });
  const runs = new Set(d.edges.filter((e) => e.kind === "calls" && e.from === entry).map((e) => e.to));
  const chain = d.edges.filter((e) => CHAIN.has(e.kind) && isConcept(e.from) && isConcept(e.to));
  const led = new Set(chain.map((e) => e.to));
  const first = steps.filter((b) => b.code && runs.has(b.code) && !led.has(b.id)).map((b) => b.id);
  if (!first.length) return null;
  // The steps the sequence reaches from its start.
  const reached = new Set(first);
  for (let grew = true; grew;) {
    grew = false;
    for (const e of chain) if (reached.has(e.from) && !reached.has(e.to)) { reached.add(e.to); grew = true; }
  }
  const last: TickLoop["last"] = [];
  for (const id of reached) {
    const out = chain.filter((e) => e.from === id);
    // A decision with outcomes has no missing branch: an answer none of them names goes on.
    if (conceptKindOf(byId.get(id)!) === "decision" && !out.some((e) => e.kind === "outcome")) {
      const yes = out.some((e) => e.kind === "yes"), no = out.some((e) => e.kind === "no");
      if (!yes && !no && !out.length) last.push({ id });
      else if (!no) last.push({ id, branch: "no" });
      else if (!yes) last.push({ id, branch: "yes" });
    } else if (!out.length) last.push({ id });
  }
  return { entry, first, last };
}

interface Rect { x: number; y: number; w: number; h: number }
type Pt = [number, number];

const path = (ps: Pt[]) => ps.map(([x, y], i) => `${i ? "L" : "M"}${x} ${y}`).join("");

/** A diamond that asks a question of the run's end, on the loop's way back to go. */
export const END_W = 140, END_H = 56;
/** Between one question's diamond and the next. */
const END_GAP = 40;

/** Right-angle lines for the loop, down the page or across it: go into the first steps, and
 * from the ends along a track past the sequence back into go. `steps` are all the sequence's
 * boxes, so the track passes them all. With `questions` (the parts of the end condition),
 * the way back passes a diamond for each, one below another under go: each "no" leads back
 * into go for the next time step, each "yes" to the next question, and the last to the end. */
export function loopPaths(go: Rect, first: Rect[], last: { r: Rect; side: boolean }[], steps: Rect[], across: boolean, questions = 0) {
  // Worked out down the page; across it, x and y swap.
  const sw = (r: Rect): Rect => (across ? { x: r.y, y: r.x, w: r.h, h: r.w } : r);
  const pt = ([a, b]: Pt): Pt => (across ? [b, a] : [a, b]);
  const line = (ps: Pt[]) => path(ps.map(pt));
  const g = sw(go);
  const gcx = g.x + g.w / 2, gcy = g.y + g.h / 2;
  const into = first.map(sw).map((f) => {
    const fcy = f.y + f.h / 2;
    const mid = (g.x + g.w + f.x) / 2;
    const ps: Pt[] = f.x > g.x + g.w ? [[g.x + g.w, gcy], [mid, gcy], [mid, fcy], [f.x, fcy]] : [[gcx, g.y + g.h], [gcx, f.y - 20], [f.x + f.w / 2, f.y - 20], [f.x + f.w / 2, f.y]];
    return { d: line(ps), end: pt(ps[ps.length - 1]) };
  });
  const track = Math.max(...steps.map(sw).map((s) => s.y + s.h), g.y + g.h) + 28;
  if (!questions) {
    const back = last.map(({ r, side }) => {
      const l = sw(r);
      // A decision's missing branch leaves from its side; an end of the sequence from below.
      const ps: Pt[] = side
        ? [[l.x, l.y + l.h / 2], [gcx, l.y + l.h / 2], [gcx, g.y + g.h]]
        : [[l.x + l.w / 2, l.y + l.h], [l.x + l.w / 2, track], [gcx, track], [gcx, g.y + g.h]];
      return { d: line(ps), start: pt(ps[0]), end: pt(ps[ps.length - 1]) };
    });
    return { into, back, label: pt([gcx + 6, Math.max(g.y + g.h + 16, track - 8)]), end: null };
  }
  // Every way back meets at the first diamond's far point, along the track.
  const half = END_W / 2;
  const cy0 = track + END_H / 2, right = gcx + half;
  const back = last.map(({ r, side }) => {
    const l = sw(r);
    const ps: Pt[] = side
      ? [[l.x, l.y + l.h / 2], [right + 24, l.y + l.h / 2], [right + 24, cy0], [right, cy0]]
      : [[l.x + l.w / 2, l.y + l.h], [l.x + l.w / 2, cy0], [right, cy0]];
    return { d: line(ps), start: pt(ps[0]), end: pt(ps[ps.length - 1]) };
  });
  const top0 = cy0 - END_H / 2;
  // The "no" of a later question goes out of its near side and up beside the diamonds.
  const outside = gcx - half - 24;
  const diamonds = Array.from({ length: questions }, (_, i) => {
    const cy = cy0 + i * (END_H + END_GAP);
    const top = cy - END_H / 2, bottom = cy + END_H / 2;
    const shape: Pt[] = [[gcx, top], [right, cy], [gcx, bottom], [gcx - half, cy]];
    const no: Pt[] = i === 0
      ? [[gcx, top], [gcx, g.y + g.h]]
      : [[gcx - half, cy], [outside, cy], [outside, top0 - 16], [gcx, top0 - 16]];
    return {
      shape: shape.map(pt).map(([x, y]) => `${x},${y}`).join(" "),
      center: pt([gcx, cy]),
      no: line(no),
      noLabel: pt(i === 0 ? [gcx + 6, top - 6] : [gcx - half - 22, cy - 6]),
      yes: line([[gcx, bottom], [gcx, bottom + (i === questions - 1 ? 36 : END_GAP)]]),
      yesLabel: pt([gcx + 6, bottom + 14]),
    };
  });
  const lastBottom = cy0 + (questions - 1) * (END_H + END_GAP) + END_H / 2;
  return {
    into,
    back,
    label: pt([gcx + 6, Math.max(g.y + g.h + 16, top0 - 40)]),
    end: {
      diamonds,
      finish: pt([gcx, lastBottom + 36]),
      // Beside the end, toward the outside of the chart: what else ends a run.
      note: pt([outside - 10, lastBottom + 48]),
    },
  };
}

/** One way a run ends (crates/logos-project/src/flow/ends.rs). */
export interface RunEnd { by: string; condition?: string | null; after?: number | null }

/** The parts of a condition joined by `and` at its top level, which must all hold. */
export function conjuncts(condition: string): string[] {
  const out: string[] = [];
  let depth = 0, quoted = false, start = 0;
  for (let i = 0; i < condition.length; i++) {
    const c = condition[i];
    if (c === '"') quoted = !quoted;
    else if (!quoted && (c === "(" || c === "[")) depth++;
    else if (!quoted && (c === ")" || c === "]")) depth--;
    else if (!quoted && depth === 0 && /\s/.test(c) && /^\s+and\s+/i.test(condition.slice(i))) {
      out.push(condition.slice(start, i).trim());
      i += /^\s+and\s+/i.exec(condition.slice(i))![0].length - 1;
      start = i + 1;
    }
  }
  out.push(condition.slice(start).trim());
  return out.filter(Boolean);
}

/** How many of one unit make another, for the units a chart's step is commonly counted in. */
const PER: Record<string, Record<string, number>> = {
  year: { month: 12, week: 52, day: 365 },
  month: {},
  week: { day: 7 },
  day: { hour: 24 },
  hour: { minute: 60 },
};

/** `n` ticks of `unit`, counted in the chart's own unit `shown` when they make a whole number of
 * it: 120 months on a chart whose step is a year are "10 years"; otherwise "120 months". */
export function ticksIn(n: number, unit: string, shown = unit): string {
  const one = (u: string) => u.trim().toLowerCase().replace(/s$/, "");
  const per = PER[one(shown)]?.[one(unit)];
  const [count, u] = per && n % per === 0 ? [n / per, one(shown)] : [n, unit];
  return `${count} ${count === 1 ? u : `${u}s`}`;
}

/** One part of an end condition as the question its diamond asks: `ticks >= 120` is "≥ 120 months?",
 * or "≥ 10 years?" on a chart whose step is a year. */
export function endQuestion(part: string, unit: string, shown = unit): string {
  const m = /^ticks\s*(>=|>|=)\s*(\d+)$/i.exec(part.trim());
  if (m) return `${m[1] === ">=" ? "≥" : m[1]} ${ticksIn(Number(m[2]), unit, shown)}?`;
  return part.trim().endsWith("?") ? part.trim() : `${part.trim()}?`;
}

/** The questions the loop asks before a run ends, from go's own end; and the ends only an
 * experiment has, as notes. Without an end in go, an experiment's end is asked instead. The
 * ticks are counted in `unit`, and shown in the chart's own unit `shown` where they can be. */
export function endQuestions(ends: RunEnd[], unit: string, shown = unit): { questions: string[]; notes: string[] } {
  const own = ends.find((e) => e.by === "go" && e.condition);
  const others = ends.filter((e) => e !== own && e.by !== "go");
  const asked = own ?? others[0];
  if (!asked) return { questions: [], notes: [] };
  // The parts of go's condition must all hold, one question after another. An experiment ends
  // at its time limit or its condition, whichever comes first: one question.
  const limit = asked.after ? endQuestion(`ticks >= ${asked.after}`, unit, shown) : "";
  const questions = asked === own
    ? conjuncts(own.condition!).map((q) => endQuestion(q, unit, shown))
    : [limit && asked.condition ? `${limit.slice(0, -1)} or ${endQuestion(asked.condition, unit, shown)}` : limit || endQuestion(asked.condition ?? "", unit, shown)];
  const notes = others.filter((e) => e !== asked).map((e) => `In BehaviorSpace, the experiment ${e.by} also ends ${endText(e, unit, false, shown)}`);
  if (asked !== own) notes.unshift(`Only in BehaviorSpace, the experiment ${asked.by}`);
  return { questions, notes };
}

/** A way a run ends, in words: "after 120 months (the experiment ten years)", "when ticks >= 120 (go)". */
export function endText(e: RunEnd, unit: string, by = true, shown = unit): string {
  const after = e.after ? `after ${ticksIn(e.after, unit, shown)}` : "";
  const when = e.condition ? `when ${e.condition}` : "";
  const what = [after, when].filter(Boolean).join(" or ") || "always";
  return by ? `${what} (${e.by === "go" ? "go" : `the experiment ${e.by}`})` : what;
}
