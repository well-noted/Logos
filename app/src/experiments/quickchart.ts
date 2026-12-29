// The run page's quick chart: a metric over the steps, one line per run, or each run's final
// value against a variable, as points for a number and a box per value for a chooser or
// switch, colored by a swept variable.

export type Cell = number | string | null;
/** The results' rows (perhaps only the first of them), and each run's last row from all of
 * them when the host gives it. */
export interface ChartData { columns: string[]; rows: Cell[][]; finals?: Cell[][] }

/** How series are colored: one palette color per value, or a scale from low to high for a
 * number with many values. */
export type Coloring =
  | { kind: "none" }
  | { kind: "values"; variable: string; values: string[] }
  | { kind: "scale"; variable: string; min: number; max: number };

export interface Series { group: string; points: [number, number][] }
export interface BoxStats { n: number; min: number; q1: number; median: number; q3: number; max: number }
export interface Box { label: string; values: number[]; stats: BoxStats }

export type ChartPlan =
  | { kind: "empty"; why: string }
  | { kind: "lines" | "points"; xLabel: string; yLabel: string; series: Series[]; coloring: Coloring }
  | { kind: "boxes"; xLabel: string; yLabel: string; boxes: Box[]; coloring: Coloring };

/** More numeric values than this are colored on a scale rather than one color each. */
export const MAX_VALUE_COLORS = 8;

/** A value as shown: a NetLogo string literal without its quotes. */
export function displayValue(v: Cell): string {
  if (v === null) return "";
  if (typeof v === "number") return String(+v.toPrecision(8));
  const s = v.trim();
  return s.length >= 2 && s.startsWith('"') && s.endsWith('"') ? s.slice(1, -1).replace(/\\"/g, '"') : s;
}

function asNumber(v: Cell): number | null {
  if (typeof v === "number") return Number.isFinite(v) ? v : null;
  if (typeof v === "string" && v.trim() !== "" && Number.isFinite(Number(v))) return Number(v);
  return null;
}

/** A NetLogo list of numbers as the host shows it (`[1 2.5 3]`), or null for anything else,
 * nested lists included. */
export function parseList(v: Cell): number[] | null {
  if (typeof v !== "string") return null;
  const s = v.trim();
  if (!s.startsWith("[") || !s.endsWith("]")) return null;
  const inner = s.slice(1, -1).trim();
  if (inner === "") return [];
  const parts = inner.split(/\s+/);
  const nums = parts.map(Number);
  return nums.every(Number.isFinite) ? nums : null;
}

/** Whether a metric's values are lists of numbers (a series per row), judged by its first
 * value present. */
export function isListMetric(data: ChartData, metric: string): boolean {
  const i = data.columns.indexOf(metric);
  if (i < 0) return false;
  const first = [...data.rows, ...(data.finals ?? [])].map((r) => r[i]).find((v) => v !== null && v !== "");
  return first !== undefined && parseList(first) !== null;
}

/** Whether every value present is a number. */
export function isNumeric(values: Cell[]): boolean {
  const present = values.filter((v) => v !== null && v !== "");
  return present.length > 0 && present.every((v) => asNumber(v) !== null);
}

/** Each run's rows, in the order of their steps. */
function byRun(data: ChartData): Map<number, Cell[][]> {
  const run = data.columns.indexOf("[run number]");
  const step = data.columns.indexOf("[step]");
  const out = new Map<number, Cell[][]>();
  if (run < 0) return out;
  for (const r of data.rows) {
    const k = Number(r[run]);
    if (!out.has(k)) out.set(k, []);
    out.get(k)!.push(r);
  }
  if (step >= 0) for (const rows of out.values()) rows.sort((a, b) => Number(a[step]) - Number(b[step]));
  return out;
}

/** The distinct values of a column over the runs, in the order they first appear (numbers
 * sorted). */
function distinctValues(data: ChartData, column: string): Cell[] {
  const i = data.columns.indexOf(column);
  if (i < 0) return [];
  const seen = new Map<string, Cell>();
  for (const r of [...data.rows, ...(data.finals ?? [])]) {
    const key = displayValue(r[i]);
    if (!seen.has(key)) seen.set(key, r[i]);
  }
  const values = [...seen.values()];
  return isNumeric(values) ? values.sort((a, b) => asNumber(a)! - asNumber(b)!) : values;
}

export function coloringFor(data: ChartData, variable: string | null): Coloring {
  if (!variable || data.columns.indexOf(variable) < 0) return { kind: "none" };
  const values = distinctValues(data, variable);
  if (isNumeric(values) && values.length > MAX_VALUE_COLORS) {
    const nums = values.map((v) => asNumber(v)!);
    return { kind: "scale", variable, min: Math.min(...nums), max: Math.max(...nums) };
  }
  return { kind: "values", variable, values: values.map(displayValue) };
}

/** Where a group falls in the coloring: a palette index, or 0 to 1 on the scale. */
export function colorIndex(c: Coloring, group: string): { palette: number } | { scale: number } {
  if (c.kind === "values") return { palette: Math.max(0, c.values.indexOf(group)) };
  if (c.kind === "scale") {
    const v = Number(group);
    return { scale: c.max === c.min || !Number.isFinite(v) ? 0.5 : (v - c.min) / (c.max - c.min) };
  }
  return { palette: 0 };
}

/** The variable to color by when none is chosen: of the variables that vary, one that is not a
 * seed or replicate number, a chooser or switch before a number. */
export function defaultColorBy(data: ChartData, varied: string[]): string | null {
  const present = varied.filter((v) => data.columns.includes(v));
  const notSeeds = present.filter((v) => !/seed|replicate|repetition|^rep$/i.test(v));
  const pool = notSeeds.length ? notSeeds : present;
  return pool.find((v) => !isNumeric(distinctValues(data, v))) ?? pool[0] ?? null;
}

/** Quantiles by linear interpolation, as numpy's default. */
function quantile(sorted: number[], q: number): number {
  const at = (sorted.length - 1) * q;
  const lo = Math.floor(at), hi = Math.ceil(at);
  return sorted[lo] + (sorted[hi] - sorted[lo]) * (at - lo);
}

export function boxStats(values: number[]): BoxStats {
  const s = [...values].sort((a, b) => a - b);
  return { n: s.length, min: s[0], q1: quantile(s, 0.25), median: quantile(s, 0.5), q3: quantile(s, 0.75), max: s[s.length - 1] };
}

/** Whether two values differ by no more than rounding errors do. */
export const nearlySame = (a: number, b: number): boolean => Math.abs(a - b) <= 1e-10 * Math.max(Math.abs(a), Math.abs(b));

/** About `count` round tick values covering lo to hi. */
export function niceTicks(lo: number, hi: number, count = 5): number[] {
  if (!Number.isFinite(lo) || !Number.isFinite(hi)) return [];
  if (nearlySame(lo, hi)) return [lo];
  const raw = (hi - lo) / Math.max(1, count - 1);
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((f) => f * mag).find((s) => s >= raw) ?? 10 * mag;
  const out: number[] = [];
  for (let v = Math.ceil(lo / step - 1e-9) * step; v <= hi + step * 1e-9; v += step) out.push(+v.toPrecision(12));
  return out;
}

/** What the chart draws for `metric` against `x` (`[step]` or a variable), colored by
 * `colorBy`; `mean` draws one line per value of `colorBy` instead of one per run. The axis names
 * the metric `name`: its monitor's label, when it has one. */
export function planChart(data: ChartData, metric: string, x: string, colorBy: string | null, mean = false, name = metric): ChartPlan {
  const yi = data.columns.indexOf(metric);
  const xi = data.columns.indexOf(x);
  if (yi < 0 || xi < 0 || data.columns.indexOf("[run number]") < 0) return { kind: "empty", why: "No results to draw." };
  const runs = byRun(data);
  const ci = colorBy ? data.columns.indexOf(colorBy) : -1;
  const groupOf = (rows: Cell[][]) => (ci >= 0 ? displayValue(rows[0][ci]) : "");
  const noNumbers = { kind: "empty" as const, why: `${metric} has no numeric values to draw.` };

  // A metric that reports a list (a yearly series, say): each run's last list against the
  // position in it, whatever the x choice.
  if (isListMetric(data, metric)) {
    const lasts: { list: number[]; group: string }[] = [];
    if (data.finals?.length) {
      for (const r of data.finals) {
        const list = parseList(r[yi]);
        if (list?.length) lasts.push({ list, group: groupOf([r]) });
      }
    } else {
      for (const rows of runs.values()) {
        const list = [...rows].reverse().map((r) => parseList(r[yi])).find((l) => l?.length);
        if (list) lasts.push({ list, group: groupOf(rows) });
      }
    }
    if (lasts.length === 0) return noNumbers;
    let series: Series[] = lasts.map(({ list, group }) => ({ group, points: list.map((y, i) => [i, y] as [number, number]) }));
    if (mean) {
      const groups = new Map<string, number[][]>();
      for (const { list, group } of lasts) {
        if (!groups.has(group)) groups.set(group, []);
        groups.get(group)!.push(list);
      }
      series = [...groups].map(([group, lists]) => {
        const n = Math.max(...lists.map((l) => l.length));
        const points: [number, number][] = [];
        for (let i = 0; i < n; i++) {
          const ys = lists.filter((l) => i < l.length).map((l) => l[i]);
          points.push([i, ys.reduce((t, y) => t + y, 0) / ys.length]);
        }
        return { group, points };
      });
    }
    return {
      kind: "lines",
      xLabel: "position in the list",
      yLabel: mean ? `${name} (each run's last list, mean of the runs)` : `${name} (each run's last list)`,
      series,
      coloring: coloringFor(data, colorBy),
    };
  }

  if (x === "[step]") {
    const coloring = coloringFor(data, colorBy);
    let series: Series[] = [];
    for (const rows of runs.values()) {
      const points = rows
        .map((r) => [asNumber(r[xi]), asNumber(r[yi])] as const)
        .filter((p): p is [number, number] => p[0] !== null && p[1] !== null);
      if (points.length) series.push({ group: groupOf(rows), points: points.map(([a, b]) => [a, b]) });
    }
    if (series.length === 0) return noNumbers;
    if (mean) {
      const groups = new Map<string, Map<number, number[]>>();
      for (const s of series) {
        if (!groups.has(s.group)) groups.set(s.group, new Map());
        const g = groups.get(s.group)!;
        for (const [a, b] of s.points) {
          if (!g.has(a)) g.set(a, []);
          g.get(a)!.push(b);
        }
      }
      series = [...groups].map(([group, g]) => ({
        group,
        points: [...g].sort((a, b) => a[0] - b[0]).map(([a, ys]) => [a, ys.reduce((t, y) => t + y, 0) / ys.length] as [number, number]),
      }));
    }
    return { kind: "lines", xLabel: "step", yLabel: mean ? `${name} (mean of the runs)` : name, series, coloring };
  }

  // Against a variable: each run's final value, from every run when the host gave each run's
  // last row.
  const finals: { x: Cell; y: number; group: string }[] = [];
  if (data.finals?.length) {
    for (const r of data.finals) {
      const y = asNumber(r[yi]);
      if (y !== null) finals.push({ x: r[xi], y, group: groupOf([r]) });
    }
  } else {
    for (const rows of runs.values()) {
      const last = [...rows].reverse().find((r) => asNumber(r[yi]) !== null);
      if (last) finals.push({ x: last[xi], y: asNumber(last[yi])!, group: groupOf(rows) });
    }
  }
  if (finals.length === 0) return noNumbers;
  const yLabel = `${name} (final value)`;
  if (isNumeric(finals.map((f) => f.x))) {
    const coloring = coloringFor(data, colorBy);
    const groups = new Map<string, [number, number][]>();
    for (const f of finals) {
      if (!groups.has(f.group)) groups.set(f.group, []);
      groups.get(f.group)!.push([asNumber(f.x)!, f.y]);
    }
    const series = [...groups].map(([group, points]) => ({ group, points: points.sort((a, b) => a[0] - b[0]) }));
    return { kind: "points", xLabel: x, yLabel, series, coloring };
  }
  // A chooser, switch or other text: a box per value, in the order the values first appear.
  const order = distinctValues(data, x).map(displayValue);
  const boxes = order
    .map((label) => {
      const values = finals.filter((f) => displayValue(f.x) === label).map((f) => f.y);
      return { label, values, stats: boxStats(values) };
    })
    .filter((b) => b.values.length > 0);
  return { kind: "boxes", xLabel: x, yLabel, boxes, coloring: { kind: "values", variable: x, values: boxes.map((b) => b.label) } };
}

/** What the chart leaves out, if anything: runs it has no rows for, or steps thinned out. */
export function chartNote(chart: ChartData, x: string, runs: number, perRun: number | null): string | null {
  const ri = chart.columns.indexOf("[run number]");
  const drawn = x === "[step]" || !chart.finals?.length
    ? new Set(chart.rows.map((r) => r[ri])).size
    : chart.finals.length;
  const parts: string[] = [];
  if (runs > 0 && drawn < runs) parts.push(`${drawn} of ${runs} runs drawn: the others have no rows in these results`);
  if (x === "[step]" && perRun) parts.push(`each run's steps are thinned to ${perRun}, evenly spread from its first to its last`);
  return parts.length ? parts.join("; ") + "." : null;
}
