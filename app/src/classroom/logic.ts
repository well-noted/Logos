// Classroom experiments without the screens: the one-factor sweep a form or a preset makes,
// the values typed for it, the metrics offered from the monitors, and what a preset locks.

import { splitLiterals } from "../experiments/bspace";
import { $t } from "../i18n";

/** A global held at one value: a preset's locked slider. */
export interface LockedValue { name: string; value: string }
/** A parameter a preset varies: its starting values, and the range a student may choose in. */
export interface PresetParameter { name: string; values: string[]; min?: number | null; max?: number | null }
/** A setting a student may choose to vary, in a part where the student chooses: its
 * starting values and range, and the value it is held at when another one is chosen. */
export interface PresetChoice { name: string; values: string[]; min?: number | null; max?: number | null; value: string }
/** An instructor's preset (`[presets.<name>]` in the experiment settings). */
export interface Preset {
  name: string; instructions: string; parameters: PresetParameter[]; locked: LockedValue[];
  metrics: string[]; repetitions: number; stopTick: number; questions: string[];
  /** A part where the student chooses: the settings they may choose one of, `parameters` empty. */
  choices?: PresetChoice[];
  /** An experiment the app runs, or an observation the student makes on the Interface tab. */
  kind?: "experiment" | "observe";
  /** In an observation part, the moments it names, each with its questions. */
  snapshots?: SnapshotSpec[];
  /** Questions answered by choosing one of a few options: the variable to record, the
   * hypothesis to support. Each is in `questions` too. */
  picks?: Pick[];
  /** The outline the document has the student fill in, in its order; the export follows it. */
  form?: FormItem[];
  /** In an experiment part, the pictures of the view it asks for. */
  pictures?: PictureSpec[];
  /** What Run waits for (of RUN_NEEDS), and what makes the part complete (of NEXT_NEEDS); null
   * or absent for all of them. */
  beforeRun?: string[] | null;
  beforeNext?: string[] | null;
  /** Keep the hypothesis and reasoning once the runs start: changing them asks, and shows. */
  keepHypothesis?: boolean;
  /** The instructor's answer key: kept in the instructor's settings, left out of the
   * assignment students get, and used to mark answers on the check page. */
  keys?: AnswerKey[];
}

/** An expected answer to one of a preset's questions: a number with a tolerance (absolute, or a
 * percent of the expected value), or, without a tolerance, text that must match. */
export interface AnswerKey { question: string; expected: string; tolerance: number | null; percent: boolean }

/** The keys to keep for these questions: those with an expected answer, for a question still
 * there, in the questions' order. */
export function keysFor(questions: string[], keys: AnswerKey[] | undefined): AnswerKey[] {
  const list = keys ?? [];
  return questions.map((q) => list.find((k) => k.question === q.trim())).filter((k): k is AnswerKey => !!k && k.expected.trim() !== "");
}

/** What Run may wait for, and what may make a part complete, with their words. */
export const RUN_NEEDS: { id: string; label: string }[] = [
  { id: "hypothesis", label: "a hypothesis" }, { id: "reasoning", label: "a reasoning" }, { id: "choices", label: "the part's choices (the variable to record, the hypothesis to support)" },
];
export const NEXT_NEEDS: { id: string; label: string }[] = [
  { id: "runs", label: "the runs done (in an observation part, its snapshots)" }, { id: "pictures", label: "the pictures of the view taken" }, { id: "answers", label: "every question answered" },
];
export const runNeeds = (p: Preset): string[] => p.beforeRun ?? RUN_NEEDS.map((n) => n.id);
export const nextNeeds = (p: Preset): string[] => p.beforeNext ?? NEXT_NEEDS.map((n) => n.id);

/** What the student still has to write or choose before Run, as the host's `run_missing`:
 * "your hypothesis", "your choice of Variable Chosen ()". */
export function runMissing(p: Preset, n: Notes): string[] {
  const needs = runNeeds(p);
  const out: string[] = [];
  if (needs.includes("hypothesis") && asksFor(p, "hypothesis") && !n.hypothesis.trim()) out.push("your hypothesis");
  if (needs.includes("reasoning") && asksFor(p, "reasoning") && !n.reasoning.trim()) out.push("your reasoning");
  if (needs.includes("choices")) {
    for (const k of p.picks ?? []) {
      if (!n.answers.some((a) => a.question === k.question && a.answer.trim())) out.push(`your choice of ${k.question.replace(/:$/, "")}`);
    }
  }
  return out;
}

/** "a, b and c". */
export function joinWords(items: string[]): string {
  return items.length <= 1 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}

/** A picture of the view, with the monitors, an experiment part asks for, as the host's
 * `classroom::PictureSpec`: at a tick (`null`: at the end of each run) of the runs `runs` names:
 * `first`, `first of each value`, `every`, or run numbers ("1, 4"). */
export interface PictureSpec { tick: number | null; runs: string }
export const FIRST_OF_EACH_VALUE = "first of each value";

/** A picture in words, as the host writes it: "At tick 500 of the first run of each value". */
export function pictureText(p: PictureSpec): string {
  const at = p.tick === null ? "At the end" : `At tick ${p.tick}`;
  const r = p.runs.trim().toLowerCase();
  const numbers = r.split(/\D+/).filter(Boolean);
  const which = r === "" || r === FIRST_OF_EACH_VALUE ? "the first run of each value"
    : r === "first" ? "the first run" : r === "every" ? "every run"
    : `run${numbers.length === 1 ? "" : "s"} ${numbers.join(", ")}`;
  return `${at} of ${which}`;
}

/** A picture read from words: "At tick 500 of the first run of each value", "the end of run 3",
 * "tick 100 of every run". Without a run named, the first run of each value; `null` when the
 * words name no tick and no end. */
export function parsePicture(words: string): PictureSpec | null {
  const t = words.toLowerCase();
  const tick = t.match(/\btick\s*(\d+)/);
  const end = /\b(?:the )?end\b|\bfinal (?:tick|state)\b|\bwhen (?:it|the run|the model) (?:stops|ends)\b/.test(t);
  if (!tick && !end) return null;
  const listed = t.match(/\bruns?\s+(\d+(?:\s*(?:,|and|&)\s*\d+)*)/);
  const runs = /\bfirst run of (?:each|every) value\b|\b(?:each|every|per) value\b/.test(t) ? FIRST_OF_EACH_VALUE
    : /\b(?:every|each) run\b|\ball (?:the |of the )?runs\b/.test(t) ? "every"
    : listed ? listed[1].split(/\D+/).filter(Boolean).join(", ")
    : /\b(?:the )?first run\b/.test(t) ? "first"
    : FIRST_OF_EACH_VALUE;
  return { tick: tick ? Number(tick[1]) : null, runs };
}

/** Pictures written one per line, and back. */
export function parsePictures(text: string): PictureSpec[] {
  return text.split("\n").map((l) => parsePicture(l)).filter((p): p is PictureSpec => p !== null);
}
export function picturesText(list: PictureSpec[]): string {
  return list.map(pictureText).join("\n");
}

/** A question answered by choosing one of `options`; a pick of the variable to record names each
 * option's reporter (`reporters`, the same length). */
export interface Pick { question: string; options: string[]; reporters?: string[] }
/** One element of a part's form, as the host's `classroom::FormItem`. */
export type FormItem =
  | { kind: "field"; label: string; fills: "name" | "parameter" | "hypothesis" | "reasoning" | "answer"; question?: string }
  | { kind: "runs"; columns: string[]; rows: string[] }
  | { kind: "grid"; corner: string; columns: string[]; rows: string[]; reporters: string[] }
  | { kind: "question"; question: string }
  /** Where the document asks for pictures of the view; the part's pictures go there. */
  | { kind: "pictures"; label: string };

/** The pick asking `question`, if the part has one. */
export const pickFor = (p: Preset | null | undefined, question: string): Pick | undefined =>
  p?.picks?.find((k) => k.question === question);

/** Whether the part's form has a place for the hypothesis (or reasoning): a part whose form
 * has none (the student picks a hypothesis instead) doesn't ask for it as free text. */
export function asksFor(p: Preset | null | undefined, what: "hypothesis" | "reasoning"): boolean {
  if (!p?.form?.length) return true;
  return p.form.some((f) => f.kind === "field" && f.fills === what);
}

/** A moment an observation part names, with its questions. */
export interface SnapshotSpec { name: string; questions: string[] }
/** Something the student did between setup and a snapshot. */
export interface LogEvent { tick: number; kind: string; name: string; value: string }
/** A snapshot of an observation part, as the host keeps it (`classroom::Snapshot`). */
export interface Snapshot {
  name: string; tick: number; picture: string;
  monitors: { label: string; reporter: string; text: string; precision?: number | null }[];
  settings: LockedValue[]; seed: number | null; setup: string; go: string; log: LogEvent[];
  engine: string; note: string; answers: Answer[]; at: string; modelCoreSha256: string;
  /** A picture an experiment part asked for: the run it is of, and whether it is at its end. */
  run?: number | null; end?: boolean;
}
/** A student's observation of a part. */
export interface Observation { part: string; snapshots: Snapshot[]; answers: Answer[] }

export const observing = (p: Preset | null | undefined): boolean => p?.kind === "observe";

/** The folder an observation part's snapshots are kept in, beside the model (`observation_path`). */
export function observationFolder(part: string): string {
  return `observations/${[...part].map((c) => ('<>:"/\\|?*'.includes(c) || c < " " ? "-" : c)).join("").trim().replace(/\.+$/, "")}`;
}

/** Snapshots written one per line, "Name: question; question", and back. */
export function parseSnapshots(text: string): SnapshotSpec[] {
  return text.split("\n").map((l) => l.trim()).filter(Boolean).map((l) => {
    const at = l.indexOf(":");
    if (at < 0) return { name: l, questions: [] };
    return { name: l.slice(0, at).trim(), questions: l.slice(at + 1).split(";").map((q) => q.trim()).filter(Boolean) };
  }).filter((s) => s.name);
}
export function snapshotsText(list: SnapshotSpec[]): string {
  return list.map((s) => (s.questions.length ? `${s.name}: ${s.questions.join("; ")}` : s.name)).join("\n");
}

/** Whether the student chooses the setting `p` varies. */
export const choosing = (p: Preset | null | undefined): boolean => (p?.choices?.length ?? 0) > 0;

/** The preset an experiment made from `p` keeps to, as the host's `Preset::with_choice`: the
 * chosen setting varied with its values and range, the other choices held at their values; with
 * nothing chosen (or a name it doesn't offer), `p` itself, which locks none of them. */
export function withChoice(p: Preset, chosen: string | null | undefined): Preset {
  const c = chosen ? p.choices?.find((x) => x.name.toLowerCase() === chosen.toLowerCase()) : undefined;
  if (!c) return p;
  const locked = [...p.locked];
  for (const o of p.choices ?? []) {
    if (o !== c && !locked.some((l) => l.name.toLowerCase() === o.name.toLowerCase())) locked.push({ name: o.name, value: o.value });
  }
  return { ...p, parameters: [{ name: c.name, values: c.values, min: c.min ?? null, max: c.max ?? null }], locked, choices: [] };
}

/** A part's experiments in the order the host's `experiments_of` keeps: one set up and not run
 * yet first (the current attempt, the latest set up first), then those run, the newest first.
 * `i` is the order they were set up in, `at` when they last ran. */
export function orderAttempts<T extends { runs: number; at: string; i: number }>(list: T[]): T[] {
  return [...list].sort((a, b) => (a.runs === 0) !== (b.runs === 0) ? (a.runs === 0 ? -1 : 1)
    : a.runs === 0 ? b.i - a.i : b.at.localeCompare(a.at));
}

/** What a choice starts with and allows, in words. */
export function choiceText(c: PresetChoice): string {
  const range = c.min != null && c.max != null ? `, from ${c.min} to ${c.max}` : "";
  return `${c.name} (${c.values.join(", ") || "values you choose"}${range}; otherwise held at ${c.value})`;
}
/** One slider over a few values, repeated, as the host's `classroom::OneFactor`. */
export interface OneFactor {
  name: string; parameter: string; values: string[]; repetitions: number; stopTick: number;
  metrics: string[]; setup: string; go: string; constants: LockedValue[];
}
export interface Answer { question: string; answer: string }
/** What a person wrote about an experiment. */
export interface Notes { hypothesis: string; reasoning: string; answers: Answer[] }
export const NO_NOTES: Notes = { hypothesis: "", reasoning: "", answers: [] };

/** A global of the interface: a slider, switch, chooser or input box, with its value as a
 * NetLogo literal. */
export interface Global { name: string; kind: string; value: string; min?: number; max?: number; step?: number }
/** A monitor: what it shows and the reporter it runs. */
export interface MonitorChoice { label: string; reporter: string }

type WidgetLike = { display?: string | null; data: { kind: string; [k: string]: unknown } };

const quote = (s: string) => `"${s.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;

/** The interface's globals, in widget order, with their current values. */
export function globalsOf(widgets: WidgetLike[]): Global[] {
  const out: Global[] = [];
  for (const w of widgets) {
    const d = w.data as Record<string, unknown> & { kind: string };
    const name = typeof d.variable === "string" ? d.variable : "";
    if (!name) continue;
    if (d.kind === "slider") {
      const min = Number(d.min), max = Number(d.max), step = Number(d.step);
      out.push({
        name, kind: "slider", value: String(d.value), min: Number.isFinite(min) ? min : undefined, max: Number.isFinite(max) ? max : undefined,
        step: Number.isFinite(step) && step > 0 ? step : undefined,
      });
    } else if (d.kind === "switch") out.push({ name, kind: "switch", value: d.on ? "true" : "false" });
    else if (d.kind === "chooser") {
      const choices = (d.choices as { code: string }[] | undefined) ?? [];
      out.push({ name, kind: "chooser", value: choices[Number(d.current)]?.code ?? "" });
    } else if (d.kind === "input") {
      const v = String(d.value ?? "");
      out.push({ name, kind: "input", value: d.inputType === "number" || d.inputType === "color" ? v : quote(v) });
    }
  }
  return out;
}

/** The monitors, each once by its reporter. */
export function monitorsOf(widgets: WidgetLike[]): MonitorChoice[] {
  const out: MonitorChoice[] = [];
  for (const w of widgets) {
    const d = w.data as { kind: string; source?: string };
    const reporter = (d.source ?? "").trim();
    if (d.kind !== "monitor" || !reporter || out.some((m) => m.reporter === reporter)) continue;
    out.push({ label: w.display?.trim() || reporter, reporter });
  }
  return out;
}

/**
 * What a new sweep records until the user chooses: the first monitor, and the agents' count when the model makes agents,
 * so the results show an agent output and not only an environment input (an environment input such as rain does not
 * depend on the agents and would come out the same in every run).
 */
export function defaultSweepMetrics(widgets: WidgetLike[], code: string): string[] {
  const out = monitorsOf(widgets).slice(0, 1).map((m) => m.reporter);
  const makesAgents = /\b(create-turtles|crt|create-ordered-turtles|sprout|hatch)\b|^\s*breed\s*\[/im.test(code);
  if (makesAgents && !out.some((r) => /\bturtles\b/.test(r))) out.push("count turtles");
  return out;
}

/** The values typed for a parameter, with commas allowed between them, as NetLogo literals. */
export function parseValues(text: string): string[] | string {
  const parts = splitLiterals(text.replace(/,(?=(?:[^"]*"[^"]*")*[^"]*$)/g, " "));
  if (typeof parts === "string") return parts;
  if (parts.length === 0) return $t("classroomlogic.type_at_least_one_value");
  return parts;
}

/** Starting values for a slider: its minimum, current value and maximum, each once. When the
 * value is at an end of the range, the middle of the range (to the slider's step) stands in, so
 * there are three (move-dist 1 to 10 at 1 gave only 1 and 10). */
export function startingValues(g: Global): string[] {
  if (g.kind !== "slider") return [g.value];
  const vals = [g.min, Number(g.value), g.max].filter((v): v is number => v !== undefined && Number.isFinite(v));
  const out = [...new Set(vals.map((v) => +v.toPrecision(12)))];
  if (out.length === 2 && g.min !== undefined && g.max !== undefined) {
    const step = g.step && g.step > 0 ? g.step : Number.isInteger(g.min) && Number.isInteger(g.max) ? 1 : (g.max - g.min) / 10;
    const mid = +(g.min + Math.floor((g.max - g.min) / 2 / step) * step).toPrecision(12);
    if (mid > g.min && mid < g.max) out.splice(1, 0, mid);
  }
  return out.map(String);
}

/** A name not in `taken`: `base`, else `base 2`, `base 3`, ... */
/**
 * The name a new sweep gets when none is typed: the setting it varies and "sweep", joined by hyphens
 * (NetLogo's own command line splits an experiment name at a space, so a default with spaces can't be
 * run there), with -2, -3 ... when the name is taken.
 */
export function defaultSweepName(parameter: string, taken: string[]): string {
  const base = `${parameter.trim().replace(/\s+/g, "-")}-sweep`;
  const used = new Set(taken.map((t) => t.toLowerCase()));
  if (!used.has(base.toLowerCase())) return base;
  for (let i = 2; ; i++) if (!used.has(`${base}-${i}`.toLowerCase())) return `${base}-${i}`;
}

/**
 * Whether a new sweep should stop when the model stops itself: its code has a `stop` command outside
 * a comment or a string. A model that stops at tick 10 would otherwise run on to the form's fixed
 * 1000 ticks, a hundred times too long.
 */
export function modelStopsItself(code: string): boolean {
  const bare = code
    .split("\n")
    .map((line) => {
      let out = "";
      let inString = false;
      for (const ch of line) {
        if (ch === '"') inString = !inString;
        else if (ch === ";" && !inString) break;
        else if (!inString) out += ch;
      }
      return out;
    })
    .join("\n");
  return /(^|[\s\[\]()])stop($|[\s\[\]()])/i.test(bare);
}

export function freshName(base: string, taken: string[]): string {
  const used = new Set(taken.map((t) => t.toLowerCase()));
  if (!used.has(base.toLowerCase())) return base;
  for (let i = 2; ; i++) if (!used.has(`${base} ${i}`.toLowerCase())) return `${base} ${i}`;
}

/** The sweep a preset starts an experiment with: its first parameter over its values (or the
 * ends of its range), its locked sliders held, as `Preset::sweep` on the host. */
export function sweepFromPreset(p: Preset, name: string): OneFactor | string {
  const first = p.parameters[0];
  if (!first) return $t("classroomlogic.the_preset_preset_names_no_slider_to", { preset: p.name });
  const values = first.values.length ? first.values
    : first.min != null && first.max != null ? [String(first.min), String(first.max)] : [];
  if (values.length === 0) return $t("classroomlogic.the_preset_preset_gives_slider_no_values", { preset: p.name, slider: first.name });
  return {
    name, parameter: first.name, values, repetitions: Math.max(1, p.repetitions), stopTick: Math.max(0, p.stopTick),
    metrics: p.metrics, setup: "setup", go: "go", constants: p.locked,
  };
}

/** Why a variable can't be changed in an experiment made from `p`, or null. */
export function lockReason(p: Preset | null | undefined, variable: string): string | null {
  const l = p?.locked.find((x) => x.name.toLowerCase() === variable.toLowerCase());
  return l ? $t("classroomlogic.locked_at_value_by_the_preset_preset", { value: l.value, preset: p!.name }) : null;
}

/** The values in `values` outside the range `p` allows `variable` (none without a range). */
export function outsideRange(p: Preset | null | undefined, variable: string, values: string[]): string[] {
  const q = p?.parameters.find((x) => x.name.toLowerCase() === variable.toLowerCase());
  if (!q || (q.min == null && q.max == null)) return [];
  const lo = q.min ?? -Infinity, hi = q.max ?? Infinity;
  return values.filter((v) => { const x = Number(v); return !Number.isFinite(x) || x < lo || x > hi; });
}

/** What the prompt before changing a locked setting says. */
export function unlockPrompt(variable: string, why: string): string {
  return $t("classroomlogic.why_changing_variable_deviates_from_the_assignment", { why, variable });
}

/** The values a preset allows a parameter, as a sentence, or null when any value goes. */
export function rangeNote(p: Preset | null | undefined, variable: string): string | null {
  const q = p?.parameters.find((x) => x.name.toLowerCase() === variable.toLowerCase());
  if (!q || (q.min == null && q.max == null)) return null;
  if (q.min != null && q.max != null) return $t("classroomlogic.the_preset_allows_values_from_min_to_max", { min: q.min, max: q.max });
  return q.min != null ? $t("classroomlogic.the_preset_allows_values_of_at_least_min", { min: q.min }) : $t("classroomlogic.the_preset_allows_values_of_at_most_max", { max: q.max ?? "" });
}

/** How the runs end, as a phrase. */
export function stopText(stopTick: number): string {
  return stopTick > 0 ? `at tick ${stopTick}` : "when the model stops itself";
}

/** How many runs a sweep makes. */
export function runCount(values: string[], repetitions: number): number {
  return values.length * Math.max(1, Math.floor(repetitions));
}

/** The answers to show: one per preset question (with what was written for it), then the
 * free-form ones. */
export function answersFor(questions: string[], answers: Answer[]): Answer[] {
  const asked = questions.map((q) => ({ question: q, answer: answers.find((a) => a.question === q)?.answer ?? "" }));
  const others = answers.filter((a) => !questions.includes(a.question));
  return [...asked, ...others];
}

/** A number for a summary table, with the decimals its size reads well with (`decimalsFor`):
 * 2828.4271 is 2828, 254.5584 is 254.6, 1.41421 is 1.41. */
export function fmtStat(x: number | null | undefined): string {
  if (x == null || !Number.isFinite(x)) return "–";
  if (Number.isInteger(x)) return String(x);
  return String(+x.toFixed(decimalsFor([x])));
}

/** The decimals numbers read well with, by their size, as the host's `decimals_for`: none when
 * all whole or from 1000, one from 100, two below, two significant figures under 0.1. */
export function decimalsFor(xs: number[]): number {
  const f = xs.filter((x) => Number.isFinite(x));
  if (f.every((x) => Number.isInteger(x))) return 0;
  const big = Math.max(...f.map(Math.abs));
  if (big >= 1000) return 0;
  if (big >= 100) return 1;
  if (big >= 0.1) return 2;
  return Math.min(8, Math.max(2, 1 - Math.floor(Math.log10(big))));
}

/** `x` with `d` decimals, as the host's `fmt_fixed`. */
export function fmtFixed(x: number, d: number): string {
  if (!Number.isFinite(x)) return "–";
  if (d === 0 && Number.isInteger(x)) return String(x);
  const s = x.toFixed(d);
  return /^-?[0.]+$/.test(s) ? s.replace(/^-/, "") : s;
}

/** Numbers written as text, each rounded by the size of the set; other text as it is. */
export function roundTexts(texts: string[]): string[] {
  const nums = texts.map((t) => (/^\s*-?\d+(\.\d+)?(e-?\d+)?\s*$/i.test(t) ? Number(t) : NaN));
  const d = decimalsFor(nums.filter((x) => Number.isFinite(x)));
  return texts.map((t, i) => (Number.isFinite(nums[i]) ? fmtFixed(nums[i], d) : t));
}

/** The notice when a sweep has finished: what the results hold and where to see them. */
export function resultsReadyText(name: string, runs: number, failed: number): string {
  return failed > 0
    ? $t("classroomlogic.results_ready_name_finished_runs_of_which", { name, runs, failed })
    : $t("classroomlogic.results_ready_name_finished_runs", { name, runs });
}
