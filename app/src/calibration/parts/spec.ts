import { type Method, type Pattern, type Spec, type AcceptRule, type SeriesTarget, costOf, dimsOf, seriesProblems } from "../logic";
import { type S2 } from "./context";

/** Editing the spec: its parts, what the run would cost, and what is still missing before it can start. */
export function useCalibrationSpec(c: Pick<S2, "exp" | "spec" | "setSpec" | "patterns">) {
  const { exp, spec, setSpec, patterns } = c;
  const set = (patch: Partial<Spec>) => setSpec({ ...spec, ...patch });

  const setMethod = (patch: Record<string, number>) => setSpec({ ...spec, method: { ...spec.method, ...patch } as Method });

  const setPattern = (i: number, patch: Partial<Pattern>) => set({ patterns: patterns.map((x, j) => (j === i ? { ...x, ...patch } : x)) });

  const reps = Math.max(1, exp.repetitions);

  // NetLogo runs each parameter set with every combination of the experiment's other swept
  // values (seeds, say), so those act as replicates too.
  const calibrated = new Set(spec.parameters.map((p) => p.name.toLowerCase()));

  const others = exp.variables.filter(([name, values]) => values.length > 1 && !calibrated.has(name.toLowerCase()));

  const crossed = others.reduce((n, [, values]) => n * values.length, 1);

  const cost = costOf(spec.method, dimsOf(spec), reps, crossed, spec.replication);

  const problems: string[] = [];

  if (spec.replication && exp.repetitions !== 1) problems.push(`Replicates are made by the calibration: set the experiment's repetitions to 1 (it has ${exp.repetitions}), or turn replicates off.`);

  if (spec.parameters.length === 0 && !(spec.shares ?? []).length) problems.push("Add a parameter to calibrate.");

  if (spec.parameters.some((p) => !p.name.trim())) problems.push("Name each parameter: a slider or other variable of the model.");

  if (spec.parameters.some((p) => !(p.min < p.max))) problems.push("Each parameter needs a minimum below its maximum.");

  if (spec.targets.filter((t) => !t.holdout).length === 0) problems.push("Add a metric and the value observed for it (not held out).");

  const blank = spec.targets.find((t) => !Number.isFinite(t.observed));

  if (blank) problems.push(`Type the observed value of ${blank.metric}.`);

  if (patterns.some((p) => !Number.isFinite(p.value))) problems.push("Give each pattern a number to compare with.");

  const series = spec.series ?? [];

  const rules = spec.rules ?? [];

  const sp = seriesProblems(series, rules);

  if (sp) problems.push(sp);

  const setSeries = (i: number, patch: Partial<SeriesTarget>) => set({ series: series.map((x, j) => (j === i ? { ...x, ...patch } : x)) });

  const setRule = (i: number, patch: Partial<AcceptRule>) => set({ rules: rules.map((x, j) => (j === i ? { ...x, ...patch } : x)) });
  return { set, setMethod, setPattern, reps, others, crossed, cost, problems, series, rules, setSeries, setRule };
}
