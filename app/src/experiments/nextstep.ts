// What to run after a one-at-a-time or grid experiment (Janssen's *Introduction to Agent-Based
// Modeling*, ch. 12): a variance-based (Sobol) or screening (Morris) design over the variables
// it varied, with as many runs per setting as the runs so far say a setting needs.

import { type Cell, displayValue, isNumeric } from "./quickchart";

/** Lorscheid, Heine and Meyer's (2012) rule as Janssen states it: the smallest n after which the
 * coefficient of variation of the first m runs changes by less than `e` for every larger m.
 * Null when the values can't say (fewer than 3, or a mean of 0). */
export function settlesAt(values: number[], e = 0.01): number | null {
  if (values.length < 3) return null;
  const cv: number[] = [];
  for (let m = 2; m <= values.length; m++) {
    const xs = values.slice(0, m);
    const mean = xs.reduce((a, b) => a + b, 0) / m;
    if (mean === 0) return null;
    const sd = Math.sqrt(xs.reduce((a, b) => a + (b - mean) ** 2, 0) / (m - 1));
    cv.push(sd / Math.abs(mean));
  }
  // cv[k] is the CV of the first k + 2 runs.
  for (let k = 0; k < cv.length; k++) {
    if (cv.slice(k + 1).every((c) => Math.abs(c - cv[k]) < e)) return k + 2;
  }
  return values.length;
}

export interface Replicates {
  /** Runs per setting to use. */
  runs: number;
  /** Whether every combination settled before its last run (else more runs would confirm it). */
  settled: boolean;
  /** The runs per combination the rule had to work with. */
  had: number;
}

/** Runs per setting from final values grouped by combination (each in run order): the largest
 * n any combination and metric needed, or `fallback` when no combination had 3 runs. */
export function replicatesNeeded(groups: number[][], fallback = 10): Replicates {
  let runs = 0, settled = true, had = 0;
  for (const g of groups) {
    had = Math.max(had, g.length);
    const n = settlesAt(g);
    if (n == null) continue;
    runs = Math.max(runs, n);
    if (n >= g.length) settled = false;
  }
  return runs ? { runs, settled, had } : { runs: fallback, settled: false, had };
}

/** A variable that numbers replicates rather than a condition. */
export const isReplicate = (name: string) => /seed|replicate|repetition|^rep$/i.test(name);

export interface Swept { name: string; values: Cell[] }

/** The experiment's swept variables as an OAT or grid sees them: one or two numbers with
 * several values, apart from replicate numbers; null when it isn't one. */
export function oatOrGrid(swept: Swept[]): { name: string; min: number; max: number }[] | null {
  const numeric = swept.filter((v) => !isReplicate(v.name) && v.values.length > 2 && isNumeric(v.values));
  if (numeric.length < 1 || numeric.length > 2) return null;
  return numeric.map((v) => {
    const xs = v.values.map(Number);
    return { name: v.name, min: Math.min(...xs), max: Math.max(...xs) };
  });
}

export type Next = "sobol" | "morris";

export interface NextPlan {
  method: Next;
  /** Sobol: the base sample N; Morris: trajectories. */
  samples: number;
  rows: number;
  repetitions: number;
  runs: number;
}

/** The design's rows per setting count, and the repetitions so that each row runs `perSetting`
 * times: the replicate variable's values, if the experiment has one, count toward them. */
export function planNext(method: Next, variables: number, perSetting: number, replicateValues: number, otherCombos: number): NextPlan {
  const samples = method === "sobol" ? 64 : 20;
  const rows = method === "sobol" ? samples * (variables + 2) : samples * (variables + 1);
  const repetitions = Math.max(1, Math.ceil(perSetting / Math.max(1, replicateValues)));
  return { method, samples, rows, repetitions, runs: rows * repetitions * Math.max(1, replicateValues) * Math.max(1, otherCombos) };
}

/** Each combination's final values in run order, for one metric: runs grouped by the swept
 * variables that aren't replicates. */
export function finalsByCombination(columns: string[], finals: Cell[][], metric: string, swept: string[]): number[][] {
  const yi = columns.indexOf(metric), ri = columns.indexOf("[run number]");
  if (yi < 0) return [];
  const keys = swept.filter((v) => !isReplicate(v)).map((v) => columns.indexOf(v)).filter((i) => i >= 0);
  const groups = new Map<string, [number, number][]>();
  for (const r of finals) {
    const v = r[yi];
    const y = v === null || v === "" ? NaN : Number(v);
    if (!Number.isFinite(y)) continue;
    const k = keys.map((i) => displayValue(r[i])).join("\u0000");
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k)!.push([Number(r[ri]), y]);
  }
  return [...groups.values()].map((g) => g.sort((a, b) => a[0] - b[0]).map((p) => p[1]));
}
