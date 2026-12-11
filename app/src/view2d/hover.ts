// The hover and tap cards' lines (`; @view-hover <agents> <reporter> "<label>" ["<note>"] [decimals=<n>]`) and the questions a card asks the
// model. A line is only a comment, so NetLogo ignores it and a model's numbers do not depend on it; the card only reads (every value is
// asked through `ipc.observe`, which runs between iterations on a copy of the random number generator). This mirrors
// crates/logos-capabilities/src/view_hover.rs, and both are tested against app/tests/fixtures/view-hover.json. Pure logic: runs under node.

import { isReader, words } from "../landscape/publicview";

export interface HoverRow {
  /** `turtles`, `links`, a breed's plural name or `patches` (no card is drawn for patches yet), in lower case. */
  agents: string;
  reporter: string;
  label: string;
  note: string | null;
  decimals: number | null;
}

/** A hover line that is not understood: kept as it is, and said so. */
export interface HoverLeftover { line: number; text: string; why: string }

export interface HoverDoc { rows: HoverRow[]; leftover: HoverLeftover[] }

/** The breeds a model declares, as [plural, singular] in lower case. */
export interface BreedTable {
  turtle: [string, string][];
  link: [string, string][];
  /** The model's own procedures and reporters: a card may not call one (observe keeps a run's random numbers, not its world). */
  procedures: string[];
}

/** A line of the code that is a hover line (`@view-hover`, a neutral tag any tool can adopt). */
export const HOVER_LINE = /^\s*;+\s*(@view-hover)(?=\s|$)/;

export function isHoverLine(line: string): boolean {
  return HOVER_LINE.test(line.replace(/\r$/, ""));
}

/** The breeds in a model's code, read from its `breed`, `directed-link-breed` and `undirected-link-breed` declarations. */
export function breedsOf(code: string): BreedTable {
  const t: BreedTable = { turtle: [], link: [], procedures: [] };
  const lines = code.split("\n").map((l) => l.replace(/;.*$/, ""));
  for (const l of lines) { const p = /^\s*to(?:-report)?\s+([^\s[]+)/i.exec(l); if (p) t.procedures.push(p[1].toLowerCase()); }
  const text = lines.join(" ");
  const re = /\b(directed-link-breed|undirected-link-breed|breed)\s*\[\s*([^\s\]]+)(?:\s+([^\s\]]+))?\s*\]/gi;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    const plural = m[2].toLowerCase();
    const pair: [string, string] = [plural, (m[3] ?? plural).toLowerCase()];
    (m[1].toLowerCase() === "breed" ? t.turtle : t.link).push(pair);
  }
  return t;
}

/** Why a row cannot be used, or null when it can. */
export function checkRow(r: HoverRow, breeds: BreedTable): string | null {
  const a = r.agents.toLowerCase();
  if (!(["turtles", "links", "patches"].includes(a) || [...breeds.turtle, ...breeds.link].some(([p]) => p === a))) return `"${r.agents}" is not a breed in this model`;
  if (!r.reporter.trim()) return "the value to show is missing";
  if (!isReader(r.reporter)) return "the value may only be read from the model, not changed";
  const called = r.reporter.toLowerCase().split(/[\s[\]()]+/).find((w) => breeds.procedures.includes(w));
  if (called) return `the value may not call the model's own procedure "${called}": it could change the model`;
  if (!r.label.trim()) return "the label is missing";
  if (r.decimals !== null && !(Number.isInteger(r.decimals) && r.decimals >= 0 && r.decimals <= 10)) return "decimals must be a whole number from 0 to 10";
  return null;
}

function parseLine(line: string, tagLen: number, breeds: BreedTable): HoverRow | string {
  const rest = line.trimStart().replace(/^;+\s*/, "").slice(tagLen).trim();
  const w = words(rest);
  if (w.length < 3) return "a hover line needs the agents, the value and a quoted label";
  let note: string | null = null;
  let decimals: number | null = null;
  for (const x of w.slice(3)) {
    if (x.startsWith("decimals=")) {
      const n = x.slice(9);
      if (!/^\d+$/.test(n) || Number(n) > 10) return "decimals must be a whole number from 0 to 10";
      decimals = Number(n);
    } else if (/^[a-z-]+=/.test(x)) return `"${x.slice(0, x.indexOf("="))}" is not an option of a hover line`;
    else if (note === null) note = x;
    else return "a hover line has at most one note";
  }
  const row: HoverRow = { agents: w[0].toLowerCase(), reporter: w[1], label: w[2], note, decimals };
  return checkRow(row, breeds) ?? row;
}

/** The hover lines in a model's code. */
export function parseHover(code: string): HoverDoc {
  const breeds = breedsOf(code);
  const d: HoverDoc = { rows: [], leftover: [] };
  code.split("\n").forEach((raw, i) => {
    const line = raw.replace(/\r$/, "");
    const tag = HOVER_LINE.exec(line);
    if (!tag) return;
    const got = parseLine(line, tag[1].length, breeds);
    if (typeof got === "string") d.leftover.push({ line: i + 1, text: line, why: got });
    else d.rows.push(got);
  });
  return d;
}

/** The kinds of agent a card is drawn for. */
export type AgentRef = { kind: "turtle"; who: number } | { kind: "link"; end1: number; end2: number };

/**
 * The rows of one agent's card: those of its own breed first, in the order the lines appear, then those for all turtles (or all links).
 * `breedPlural` is the agent's breed as the model prints it (`farmers`, `turtles` for a turtle of no breed).
 */
export function rowsFor(d: HoverDoc, breedPlural: string, kind: "turtle" | "link"): HoverRow[] {
  const b = breedPlural.toLowerCase();
  const all = kind === "turtle" ? "turtles" : "links";
  return [...d.rows.filter((r) => r.agents === b && b !== all), ...d.rows.filter((r) => r.agents === all)];
}

/** Whether any row could apply to a turtle or link at all (a model with none gets no cards). */
export function hasCards(d: HoverDoc, breeds: BreedTable, kind: "turtle" | "link"): boolean {
  const mine = new Set((kind === "turtle" ? breeds.turtle : breeds.link).map(([p]) => p));
  return d.rows.some((r) => r.agents === (kind === "turtle" ? "turtles" : "links") || mine.has(r.agents));
}

/** The NetLogo text that asks for one row of an agent's card. */
export function cardExpr(row: HoverRow, agent: AgentRef): string {
  const value = row.decimals === null ? row.reporter : `precision (${row.reporter}) ${row.decimals}`;
  return `[ ${value} ] of ${agent.kind === "turtle" ? `turtle ${agent.who}` : `link ${agent.end1} ${agent.end2}`}`;
}

/** The questions for the rows of one card. */
export function cardExprs(rows: readonly HoverRow[], agent: AgentRef): string[] {
  return rows.map((r) => cardExpr(r, agent));
}

/** The breed probe that comes first: which breed the agent is in now. */
export function breedExpr(agent: AgentRef): string {
  return `[ breed ] of ${agent.kind === "turtle" ? `turtle ${agent.who}` : `link ${agent.end1} ${agent.end2}`}`;
}

/** Whether a row's reporter may give a different answer each time it is asked (so the card says so). */
export function mayVary(row: HoverRow): boolean {
  return /\b(random[a-z-]*|one-of|n-of|up-to-n-of|with-max|with-min|max-one-of|min-one-of)\b/i.test(row.reporter);
}

/** The agent as NetLogo prints it, without the parentheses: `farmer 12`, `exchange 3 17`. */
export function cardTitle(agent: AgentRef, breedPlural: string, breeds: BreedTable): string {
  const list = agent.kind === "turtle" ? breeds.turtle : breeds.link;
  const singular = list.find(([p]) => p === breedPlural.toLowerCase())?.[1] ?? (agent.kind === "turtle" ? "turtle" : "link");
  return agent.kind === "turtle" ? `${singular} ${agent.who}` : `${singular} ${agent.end1} ${agent.end2}`;
}

/** One value of a card. */
export interface CardLine { label: string; text: string; note: string | null; error: string | null; varies: boolean }

export interface CardData {
  title: string;
  lines: CardLine[];
  /** The tick the engine read these values at, or null when the model has no ticks. */
  ticks: number | null;
}

/** A list value is shown as NetLogo prints it, cut at 120 characters. */
export function cutValue(text: string, max = 120): string {
  return text.length > max ? `${text.slice(0, max)}…` : text;
}

/** The card as one sentence for a screen reader: "farmer 12. Wealth: 340 bushels. Household: 7 people." */
export function cardSentence(c: CardData): string {
  return [c.title, ...c.lines.map((l) => `${l.label}: ${l.error ? "not available" : l.text}${l.note ? ` ${l.note}` : ""}`)].join(". ") + ".";
}

/** What the engine's observe call returns. */
export interface Observed { ticks: number | null; values: { text: string; ok: boolean }[] }
export type Observe = (reporters: string[]) => Promise<Observed>;

/** The breed's name out of what the engine prints for `[ breed ] of ...`, which is the breed as an agentset: `(agentset, 20 turtles)`. */
export function breedName(printed: string): string {
  const m = /^\(agentset, \d+ ([^\s)]+)\)$/.exec(printed.trim());
  return (m ? m[1] : printed.trim()).toLowerCase();
}

/** Says the agent is gone (died between pointing and reading). */
export class AgentGone extends Error {
  constructor() { super("This agent is no longer in the world."); }
}

/**
 * Reads one card: first the breed probe, then the rows of that breed. A dead agent gives `AgentGone`; a reporter that errors gives its row
 * the engine's text and `—` as the value, and the other rows still show.
 */
export async function readCard(observe: Observe, d: HoverDoc, breeds: BreedTable, agent: AgentRef): Promise<CardData | null> {
  const probe = await observe([breedExpr(agent)]);
  const first = probe.values[0];
  if (!first || !first.ok) {
    throw new AgentGone();
  }
  const plural = breedName(first.text);
  const rows = rowsFor(d, plural, agent.kind);
  if (!rows.length) return null;
  const got = await observe(cardExprs(rows, agent));
  return {
    title: cardTitle(agent, plural, breeds),
    ticks: got.ticks,
    lines: rows.map((r, i) => {
      const v = got.values[i];
      return v?.ok
        ? { label: r.label, text: cutValue(v.text), note: r.note, error: null, varies: mayVary(r) }
        : { label: r.label, text: "—", note: r.note, error: v?.text ?? "The model gave no answer.", varies: mayVary(r) };
    }),
  };
}

/** The sentence for the card of an agent that is gone: "This farmer is no longer in the world." */
export function goneText(breedWord: string): string {
  return `This ${breedWord} is no longer in the world.`;
}
