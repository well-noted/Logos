// The Legend and labels panel's logic: which title rule sets the title
// now and why, the title for a number someone tries, which rules can never be used (an earlier rule always matches first), plain names
// for the model's variables, the number most likely to say where water gathers, and the list of changes not yet saved. Pure logic:
// runs under node's test runner.

import type { HintScenario } from "./hintdoc";

export const OPS: { op: string; label: string }[] = [
  { op: ">=", label: "is at least" }, { op: ">", label: "is over" }, { op: "<=", label: "is up to" }, { op: "<", label: "is under" }, { op: "=", label: "is exactly" },
];
export const opWords = (op: string) => OPS.find((o) => o.op === op)?.label ?? op;

/** Whether a rule matches a value (as `scenarioOf` decides). */
export function matches(r: Pick<HintScenario, "op" | "value">, v: number): boolean {
  if (!Number.isFinite(v)) return false;
  return r.op === "<" ? v < r.value : r.op === "<=" ? v <= r.value : r.op === ">" ? v > r.value : r.op === ">=" ? v >= r.value : Math.abs(v - r.value) < 1e-9;
}

/** The first rule that matches the values now, its index and the value that made it match; null when none does. */
export function ruleNow(rules: readonly HintScenario[], values: ReadonlyMap<string, number>): { index: number; value: number } | null {
  for (let i = 0; i < rules.length; i++) {
    const v = values.get(rules[i].name);
    if (v !== undefined && matches(rules[i], v)) return { index: i, value: v };
  }
  return null;
}

/** "Try it": the rule that would set the title if `name` were `value` and every other setting stayed as it is now. */
export function tryIt(rules: readonly HintScenario[], values: ReadonlyMap<string, number>, name: string, value: number): { index: number } | null {
  const m = new Map(values);
  m.set(name, value);
  const r = ruleNow(rules, m);
  return r ? { index: r.index } : null;
}

/** The values a rule matches, as an interval. */
function interval(r: Pick<HintScenario, "op" | "value">): { lo: number; hi: number; loIn: boolean; hiIn: boolean } {
  switch (r.op) {
    case ">=": return { lo: r.value, hi: Infinity, loIn: true, hiIn: false };
    case ">": return { lo: r.value, hi: Infinity, loIn: false, hiIn: false };
    case "<=": return { lo: -Infinity, hi: r.value, loIn: false, hiIn: true };
    case "<": return { lo: -Infinity, hi: r.value, loIn: false, hiIn: false };
    default: return { lo: r.value, hi: r.value, loIn: true, hiIn: true };
  }
}

/** Whether every value rule `b` matches is matched by rule `a` too (same setting). */
export function covers(a: HintScenario, b: HintScenario): boolean {
  if (a.name !== b.name) return false;
  const x = interval(a), y = interval(b);
  const loOk = x.lo < y.lo || (x.lo === y.lo && (x.loIn || !y.loIn));
  const hiOk = x.hi > y.hi || (x.hi === y.hi && (x.hiIn || !y.hiIn));
  return loOk && hiOk;
}

/** The number (from 0) of an earlier rule that always matches first, so rule `i` is never used; -1 when it can be used. */
export function shadowedBy(rules: readonly HintScenario[], i: number): number {
  for (let j = 0; j < i; j++) if (covers(rules[j], rules[i])) return j;
  return -1;
}

/** Moves rule `i` to just above rule `j` (j < i), keeping the others in order. */
export function moveAbove<T>(list: readonly T[], i: number, j: number): T[] {
  const out = [...list];
  const [r] = out.splice(i, 1);
  out.splice(Math.min(j, out.length), 0, r);
  return out;
}

/** A model variable by its plain name: the words the model gave it with `view3d-show`, else the name with its dashes as spaces. */
export function plainName(name: string, shows: readonly { name: string; label: string }[]): string {
  const s = shows.find((x) => x.name.toLowerCase() === name.toLowerCase());
  if (s) return s.label;
  return name.replace(/\?$/, "").replace(/[-_]+/g, " ");
}

/** The model's number most likely to say where water gathers (the river is where it is high), by its name; null when none looks like one. */
export function likelyRiver(vars: readonly string[]): string | null {
  const order = [/^(flow-)?accum(ulation)?$/i, /accum/i, /^(river|stream)(-?flow)?$/i, /discharge/i, /flow-?acc/i, /^water$/i, /river/i, /stream/i];
  for (const re of order) { const v = vars.find((x) => re.test(x)); if (v) return v; }
  return null;
}

/** Whether a switch's rule (`name?`) reads as on/off: such rules compare with 1 or 0. */
export const isSwitch = (name: string) => name.endsWith("?");

/** One rule as a line: "When Days of dust storm this month is at least 8: A month of heavy dust storms". */
export function ruleLine(r: HintScenario, plain: (n: string) => string): string {
  if (isSwitch(r.name)) return `When ${plain(r.name)} is ${r.value >= 1 ? "on" : "off"}: ${r.label || "(no title yet)"}`;
  return `When ${plain(r.name)} ${opWords(r.op)} ${r.value}: ${r.label || "(no title yet)"}`;
}

/** A change not yet saved, with a key so that typing more into the same box updates its line instead of adding one. */
export interface Change { key: string; text: string }

/** Adds a change to the list, or replaces the one with the same key. */
export function noteChange(list: readonly Change[], c: Change): Change[] {
  const i = list.findIndex((x) => x.key === c.key);
  if (i < 0) return [...list, c];
  const out = [...list];
  out[i] = c;
  return out;
}

/** The save bar's line: what is not saved yet, or what was saved and when, or that nothing has changed. */
export function saveLine(p: { changes: readonly Change[]; saved: { at: string; list: readonly string[] } | null; dirty: boolean }): { kind: "unsaved" | "saved" | "none"; text: string } {
  const n = p.changes.length;
  if (n) return { kind: "unsaved", text: `Not saved yet (${n} change${n > 1 ? "s" : ""}): ${p.changes.map((c) => c.text).join("; ")}` };
  if (p.dirty) return { kind: "unsaved", text: "The model has changes that are not saved yet (made outside this panel)." };
  if (p.saved) return { kind: "saved", text: `Saved into the model file, ${p.saved.at}${p.saved.list.length ? `: ${p.saved.list.join("; ")}` : ""}. They will be there next time it opens.` };
  return { kind: "none", text: "No changes since the model was opened." };
}
