// Calibration's arithmetic, apart from the screen: what a calibration costs in runs, how its
// fit reads, and the settings of the checks that follow one.

export type Method =
  | { kind: "abc-smc"; particles: number; waves: number; quantile: number }
  | { kind: "nsga2"; population: number; generations: number }
  | { kind: "gp-ei"; initial: number; batch: number; waves: number }
  | { kind: "simulated-annealing"; iterations: number; initial_temperature: number; cooling_rate: number; step_size: number }
  | { kind: "differential-evolution"; population: number; f: number; cr: number; generations: number }
  | { kind: "hybrid-evolutionary"; generations: number; restarts: number; population?: number | null; sigma: number; local_search: LocalSearch; polish_waves: number }
  | { kind: "morris-fit"; trajectories: number; levels: number; keep: number; then: Method }
  | { kind: "sample"; settings: number }
  | { kind: "profile"; center: number[]; steps: number };

export type LocalSearch = "none" | "nelder-mead" | "solis-wets" | "both";
export type Fit = "distance" | "index";
export type Summary = "mean-values" | "median" | "mean" | "trimmed-mean";
export type PatternOp = "<" | "<=" | ">" | ">=";

export interface Parameter { name: string; min: number; max: number }
export interface Target { metric: string; observed: number; scale?: number | null; step?: number | null; holdout?: boolean }
export interface Pattern { metric: string; op: PatternOp; value: number; step?: number | null }
/** Weights calibrated as shares of a whole (a heterogeneous mix's paradigms); `off` are 0. */
export interface ShareGroup { label: string; weights: string[]; off?: string[] }
/** A metric's series recorded in a CSV of the project, set against the runs' per condition. */
export interface SeriesTarget {
  metric: string; file: string; stepColumn: string; valueColumn: string;
  conditionColumn?: string | null; holdoutFrom?: number | null;
}
export type Measure = "peak-height" | "peak-time" | "rms" | "correlation" | "extinction";
export type RuleOp = "<" | "<=" | ">" | ">=" | "within";
/** One row of an acceptance rule: every row must pass, per condition. */
export interface AcceptRule { series: number; measure: Measure; op: RuleOp; value: number }
/** Replicates of each setting that the calibration seeds itself: the same seeds for every setting
 * (common random numbers), and more runs for the settings whose fit is still uncertain. */
export interface Replication {
  replicates: number;
  commonRandomNumbers: boolean;
  adaptive?: { halfWidth: number; maxReplicates: number } | null;
}
export interface Spec {
  method: Method; parameters: Parameter[]; targets: Target[]; seed: number;
  fit?: Fit; summary?: Summary; patterns?: Pattern[]; shares?: ShareGroup[]; label?: string | null;
  series?: SeriesTarget[]; rules?: AcceptRule[]; holdoutSeeds?: string[]; replication?: Replication | null;
}

export const MEASURES: { value: Measure; label: string; op: RuleOp; value0: number }[] = [
  { value: "peak-height", label: "peak height (model / recorded)", op: "within", value0: 0.1 },
  { value: "peak-time", label: "peak time (model / recorded)", op: "within", value0: 0.1 },
  { value: "rms", label: "RMS error (the metric's units)", op: "<=", value0: 1 },
  { value: "correlation", label: "correlation", op: ">=", value0: 0.8 },
  { value: "extinction", label: "share of runs that reach 0", op: "<=", value0: 0 },
];

/** What's missing from the recorded series and the rule's rows, if anything. */
export function seriesProblems(series: SeriesTarget[], rules: AcceptRule[]): string | null {
  const s = series.find((x) => !x.file.trim() || !x.stepColumn.trim() || !x.valueColumn.trim());
  if (s) return `Give the file and its step and value columns for the recorded ${s.metric}.`;
  if (rules.some((r) => !series[r.series])) return "Each rule needs a recorded series.";
  if (rules.some((r) => !Number.isFinite(r.value))) return "Give each rule a number.";
  return null;
}

/** The dimensions a calibration searches: its parameters, and k − 1 for a mix of k weights. */
export function dimsOf(spec: Spec): number {
  return spec.parameters.length + (spec.shares ?? []).reduce((n, g) => n + Math.max(0, g.weights.length - 1), 0);
}

/** The paradigms of the agent behavior library, which name a mix's weight sliders. */
const PARADIGMS = ["random-utility", "satisficing", "prospect-theory", "q-learning", "cultural-imitation", "consumat",
  "bounded-confidence", "planned-behavior"];

/**
 * A heterogeneous mix's weight sliders in a model: `<breed>-weight-<paradigm>` or
 * `logos-<breed>-weight-<paradigm>`, by breed, in the Interface's order. `prefix` is what the
 * library's names start with in this model: "logos-" or "".
 */
export function mixWeights(variables: string[]): { breed: string; prefix: string; weights: { variable: string; paradigm: string }[] }[] {
  const out: { breed: string; prefix: string; weights: { variable: string; paradigm: string }[] }[] = [];
  for (const v of variables) {
    const m = /^(logos-)?(.+?)-weight-(.+)$/.exec(v);
    if (!m || !PARADIGMS.includes(m[3])) continue;
    let g = out.find((x) => x.breed === m[2]);
    if (!g) out.push((g = { breed: m[2], prefix: m[1] ?? "", weights: [] }));
    g.weights.push({ variable: v, paradigm: m[3] });
  }
  return out;
}

/** The nested mixes of a group's weights, in order: the first alone, the first two, ... all of
 * them, each with the rest held at 0 and labeled for the saved list. */
export function nestedMixes(spec: Spec, group: ShareGroup, paradigm: (w: string) => string): Spec[] {
  const all = [...group.weights, ...(group.off ?? [])];
  const others = (spec.shares ?? []).filter((g) => g.label !== group.label);
  return group.weights.map((_, i) => {
    const weights = group.weights.slice(0, i + 1);
    return {
      ...spec,
      shares: [...others, { label: group.label, weights, off: all.filter((w) => !weights.includes(w)) }],
      label: `${group.label} of ${i + 1}: ${weights.map(paradigm).join(", ")}`,
    };
  });
}

/** The parameter sets a calibration runs. */
export function settingsOf(m: Method, parameters: number): number {
  switch (m.kind) {
    case "abc-smc": return m.particles * m.waves;
    case "nsga2": return m.population * m.generations;
    case "gp-ei": return m.initial + m.batch * m.waves;
    case "simulated-annealing": return m.iterations;
    case "differential-evolution": return m.population * m.generations;
    case "hybrid-evolutionary": {
      // Restarts double the population, so a run that restarts costs more; this is the cost
      // without restarts (the generations are the budget, restarts included, so it is a limit).
      const population = m.population ?? 4 + Math.floor(3 * Math.log(Math.max(1, parameters)));
      return m.generations * population + (m.local_search === "none" ? 0 : m.polish_waves);
    }
    case "morris-fit": return m.trajectories * (parameters + 1) + settingsOf(m.then, parameters);
    case "sample": return m.settings;
    case "profile": return 1 + parameters * m.steps;
  }
}

/** Past this many runs, a calibration that isn't already the surrogate offers it. */
export const LARGE_CALIBRATION = 2000;

export interface Cost { settings: number; perSetting: number; runs: number; large: boolean }

/** What a calibration costs: each setting runs once per repetition and per combination of the
 * experiment's other swept variables. */
export function costOf(m: Method, parameters: number, repetitions: number, crossed: number, replication?: Replication | null): Cost {
  // Nothing to search (a mix of one paradigm): the one setting there is.
  const settings = parameters === 0 ? 1 : settingsOf(m, parameters);
  // With replication the calibration makes the replicates (at most the adaptive cap) itself.
  const reps = replication ? Math.max(replication.replicates, replication.adaptive?.maxReplicates ?? 0) : repetitions;
  const perSetting = Math.max(1, reps) * Math.max(1, crossed);
  const runs = settings * perSetting;
  return { settings, perSetting, runs, large: runs > LARGE_CALIBRATION && m.kind !== "gp-ei" };
}

/** The surrogate's settings for the same parameters: room to learn the shape, then batches. */
export function surrogateFor(parameters: number): Method {
  const initial = Math.max(10, 5 * parameters);
  return { kind: "gp-ei", initial, batch: 5, waves: 6 };
}

/** A distance as the screen says it: as the fit index, I = 1 − distance, when the fit is one. */
export function fitText(distance: number, fit: Fit | undefined): string {
  if (!Number.isFinite(distance)) return "–";
  const v = fit === "index" ? 1 - distance : distance;
  const s = Number(v.toPrecision(3)).toString();
  return fit === "index" ? `fit index ${s}` : `distance ${s}`;
}

export const SUMMARIES: { value: Summary; label: string }[] = [
  { value: "mean-values", label: "the fit of their mean values" },
  { value: "median", label: "the median of their fits" },
  { value: "mean", label: "the mean of their fits" },
  { value: "trimmed-mean", label: "the mean of their fits, without the best and worst tenth" },
];

/** The spec of a profile around `best`: the same parameters, targets and judging, `steps`
 * values per parameter. */
export function profileSpec(spec: Spec, best: number[], steps = 9): Spec {
  return { ...spec, method: { kind: "profile", center: best, steps } };
}

/** Bins for the runs' own distances: `count` equal bins from the smallest to the largest finite
 * one, and how many runs had no number. */
export function histogram(values: number[], count = 12): { lo: number; hi: number; bins: number[]; missing: number } {
  const finite = values.filter(Number.isFinite);
  const missing = values.length - finite.length;
  if (finite.length === 0) return { lo: 0, hi: 0, bins: [], missing };
  const lo = Math.min(...finite), hi = Math.max(...finite);
  const bins = new Array(count).fill(0);
  for (const v of finite) bins[hi === lo ? 0 : Math.min(count - 1, Math.floor(((v - lo) / (hi - lo)) * count))]++;
  return { lo, hi, bins, missing };
}

/** The runs that fit much worse than the setting's typical run: more than twice its median
 * distance (and at least 0.05 more), or with no number. */
export function badRuns(values: number[]): number {
  const finite = values.filter(Number.isFinite).sort((a, b) => a - b);
  if (finite.length === 0) return values.length;
  const mid = finite.length % 2 ? finite[(finite.length - 1) / 2] : (finite[finite.length / 2 - 1] + finite[finite.length / 2]) / 2;
  return values.filter((v) => !Number.isFinite(v) || (v > 2 * mid && v > mid + 0.05)).length;
}

export const METHOD_NAMES: Record<string, string> = {
  tolerance: "Near the best (calibration)",
  rejection: "Rejection ABC (best tenth)",
  patterns: "Pattern-oriented (passes every pattern and rule)",
  surrogate: "Surrogate (Gaussian process)",
  bootstrap: "Best setting, resampling the runs",
};
