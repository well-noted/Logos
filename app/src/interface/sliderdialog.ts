// The slider editor's rules (sliderdialog.tsx draws it): one dialog for a slider's variable, limits,
// step, value, units and orientation, checked live with the rules of `logos_nlogox::validate`
// (crates/logos-nlogox/src/validate.rs), and written as ONE interface edit (a batch = one undo step)
// of the attributes NetLogo 7.0.4 reads in the `<slider>` element: variable, min, max, step, default,
// units, direction.

import type { WidgetData } from "../ipc";
import type { Op } from "./editor";

export type SliderData = Extract<WidgetData, { kind: "slider" }>;

export interface SliderDraft { variable: string; min: string; max: string; step: string; value: string; units: string; vertical: boolean }
export type DraftField = keyof SliderDraft;
/** otherVariables/names must EXCLUDE the slider being edited. */
export interface SliderContext { otherVariables: string[]; names: string[]; namesUnknown: boolean }
export interface DraftProblem {
  field: DraftField | "range";            // anchor for display
  fields: DraftField[];                    // inputs involved (aria-describedby)
  key: string;                             // i18n suffix
  params?: Record<string, string | number>;
  blocking: boolean;                       // true iff an involved field changed
}

const FLOAT = /^[+-]?(?:(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?|inf|infinity|nan)$/i;
const BARE = /^[\p{Alphabetic}_][\p{Alphabetic}\p{N}\-_?!*<>=/+.:%$&^~]*$/u;
const BAD_VAR = /[\s()[\]{}"';]/u;

/** Mirrors Rust `str::parse::<f64>()`: null if it does not parse. */
export function parseF64(s: string): number | null {
  if (!FLOAT.test(s)) return null;
  const body = s.replace(/^[+-]/, "").toLowerCase();
  const neg = s.startsWith("-");
  if (body === "inf" || body === "infinity") return neg ? -Infinity : Infinity;
  if (body === "nan") return NaN;
  return Number(s);
}

export type Bound =
  | { kind: "empty" } | { kind: "number"; n: number } | { kind: "nonfinite" }
  | { kind: "name"; name: string } | { kind: "expr" };

export function classifyBound(text: string): Bound {
  const t = text.trim();
  if (t === "") return { kind: "empty" };
  const f = parseF64(t);
  if (f !== null) return Number.isFinite(f) ? { kind: "number", n: f } : { kind: "nonfinite" };
  if (BARE.test(t)) return { kind: "name", name: t };
  return { kind: "expr" };
}

export function formatValue(n: number): string {
  const s = String(n === 0 ? 0 : n);      // drop -0
  return /^-?\d+$/.test(s) ? s + ".0" : s;
}

export function draftFrom(d: SliderData): SliderDraft {
  return { variable: d.variable, min: d.min, max: d.max, step: d.step,
    value: String(d.value === 0 ? 0 : d.value), units: d.units ?? "", vertical: d.vertical };
}

function parsedValue(s: string): number | null {
  const f = parseF64(s.trim());
  return f !== null && Number.isFinite(f) ? f : null;
}

export function changedFields(from: SliderDraft, to: SliderDraft): Set<DraftField> {
  const c = new Set<DraftField>();
  if (from.variable.trim() !== to.variable.trim()) c.add("variable");
  for (const k of ["min", "max", "step"] as const) if (from[k].trim() !== to[k].trim()) c.add(k);
  const a = parsedValue(from.value), b = parsedValue(to.value);
  if (a === null || b === null ? from.value.trim() !== to.value.trim() : a !== b) c.add("value");
  if (from.units !== to.units) c.add("units");
  if (from.vertical !== to.vertical) c.add("vertical");
  return c;
}

export function validateDraft(d: SliderDraft, ctx: SliderContext, from?: SliderDraft): DraftProblem[] {
  const changed = from ? changedFields(from, d) : null;
  const out: DraftProblem[] = [];
  const add = (field: DraftProblem["field"], fields: DraftField[], key: string, params?: DraftProblem["params"]) =>
    out.push({ field, fields, key, params, blocking: changed ? fields.some(f => changed.has(f)) : true });

  const v = d.variable.trim();
  if (v === "") add("variable", ["variable"], "variable.empty");
  else if (BAD_VAR.test(v)) add("variable", ["variable"], "variable.invalid");
  else if (ctx.otherVariables.some(o => o.toLowerCase() === v.toLowerCase()))
    add("variable", ["variable"], "variable.duplicate", { name: v });

  const names = new Set(ctx.names.map(n => n.toLowerCase()));
  const b = {} as Record<"min" | "max" | "step", Bound>;
  for (const k of ["min", "max", "step"] as const) {
    const r = (b[k] = classifyBound(d[k]));
    if (r.kind === "empty") add(k, [k], `${k}.empty`);
    else if (r.kind === "nonfinite") add(k, [k], `${k}.notFinite`);
    else if (r.kind === "name" && !ctx.namesUnknown && !names.has(r.name.toLowerCase()))
      add(k, [k], `${k}.unknownName`, { name: r.name });
  }

  const val = parsedValue(d.value);
  if (val === null) add("value", ["value"], "value.notNumber");

  const lo = b.min, hi = b.max;
  if (lo.kind === "number" && hi.kind === "number") {
    if (lo.n > hi.n) add("range", ["min", "max"], "range.minAboveMax", { min: lo.n, max: hi.n });
    else if (val !== null && (val < lo.n || val > hi.n))
      add("value", ["min", "max", "value"], "value.outOfRange", { min: lo.n, max: hi.n });
  }
  if (b.step.kind === "number" && b.step.n <= 0) add("step", ["step"], "step.notPositive");
  return out;
}

export function canApply(from: SliderDraft, to: SliderDraft, ctx: SliderContext): boolean {
  return !validateDraft(to, ctx, from).some(p => p.blocking);
}

export function opsFor(index: number, from: SliderDraft, to: SliderDraft): Op[] {
  const c = changedFields(from, to);
  const ops: Op[] = [];
  const attr = (name: string, value: string) => ops.push({ op: "attr", index, name, value });
  if (c.has("variable")) attr("variable", to.variable.trim());
  if (c.has("min")) attr("min", to.min.trim());
  if (c.has("max")) attr("max", to.max.trim());
  if (c.has("step")) attr("step", to.step.trim());
  if (c.has("value")) {
    const n = parsedValue(to.value);
    if (n === null) throw new Error("opsFor: invalid value");
    attr("default", formatValue(n));
  }
  if (c.has("units")) attr("units", to.units);
  if (c.has("vertical")) attr("direction", to.vertical ? "Vertical" : "Horizontal");
  return ops;
}

/** null = nothing to do; one attr op; or a batch (= one undo step). */
export function toOp(index: number, from: SliderDraft, to: SliderDraft): Op | null {
  const ops = opsFor(index, from, to);
  return ops.length === 0 ? null : ops.length === 1 ? ops[0] : { op: "batch", ops };
}

/** What the dialog checks a draft against, for the slider with widget index `index`: the other widgets' variables and the
 *  names the model's code defines (the slider's own variable is left out of both, as the Rust check does). */
export function contextFor(
  widgets: { index: number; data: WidgetData }[], codeNames: string[], code: string, index: number,
): SliderContext {
  const otherVariables: string[] = [];
  for (const w of widgets) {
    if (w.index === index) continue;
    const d = w.data as { variable?: string };
    if (typeof d.variable === "string" && d.variable !== "") otherVariables.push(d.variable);
  }
  return { otherVariables, names: [...codeNames, ...otherVariables], namesUnknown: /__includes\b/i.test(code) };
}
