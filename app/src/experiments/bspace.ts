// Helpers for the experiment editor: NetLogo literals typed as one line of values, and the
// number of runs an experiment makes.

/** Splits a line of NetLogo literals into one string per value: numbers, `true`/`false`,
 * strings in double quotes (with backslash escapes) and lists in brackets. Returns an error
 * message for an unclosed string or list. */
export function splitLiterals(line: string): string[] | string {
  const out: string[] = [];
  let i = 0;
  while (i < line.length) {
    const c = line[i];
    if (/\s/.test(c)) { i++; continue; }
    const start = i;
    if (c === '"') {
      i++;
      while (i < line.length && line[i] !== '"') i += line[i] === "\\" ? 2 : 1;
      if (i >= line.length) return "A string is missing its closing quote.";
      i++;
    } else if (c === "[") {
      let depth = 0;
      for (; i < line.length; i++) {
        const ch = line[i];
        if (ch === '"') {
          i++;
          while (i < line.length && line[i] !== '"') i += line[i] === "\\" ? 2 : 1;
        } else if (ch === "[") depth++;
        else if (ch === "]" && --depth === 0) { i++; break; }
      }
      if (depth !== 0) return "A list is missing its closing bracket.";
    } else if (c === "]") {
      return "A closing bracket has no opening one.";
    } else {
      while (i < line.length && !/[\s[\]"]/.test(line[i])) i++;
    }
    out.push(line.slice(start, i));
  }
  return out;
}

/** The values joined back into one line. */
export function joinLiterals(values: string[]): string {
  return values.join(" ");
}

/** How many values a stepped value set makes, as BehaviorSpace counts them: first, first +
 * step, ... while not past last. Null when the numbers don't make a sequence. */
export function steppedCount(first: string, step: string, last: string): number | null {
  const f = Number(first), s = Number(step), l = Number(last);
  if (![f, s, l].every(Number.isFinite) || s === 0) return null;
  const n = Math.floor((l - f) / s + 1e-9) + 1;
  return n > 0 ? n : 0;
}

/** A value a chooser or switch can take: its NetLogo literal and how it is shown. */
export interface Literal { code: string; label: string }

/** The values of a chooser or switch, to offer as checkboxes; null for any other widget. */
export function literalChoices(w: { kind: string; choices?: Literal[] }): Literal[] | null {
  if (w.kind === "chooser") return (w.choices ?? []).map((c) => ({ code: c.code, label: c.label }));
  if (w.kind === "switch") return [{ code: "true", label: "on (true)" }, { code: "false", label: "off (false)" }];
  return null;
}

/** Whether two literals are the same value: numbers by value, `true`/`false` in any case. */
export function sameLiteral(a: string, b: string): boolean {
  const x = a.trim(), y = b.trim();
  if (x === y) return true;
  if (/^(true|false)$/i.test(x) && /^(true|false)$/i.test(y)) return x.toLowerCase() === y.toLowerCase();
  const nx = Number(x), ny = Number(y);
  return x !== "" && y !== "" && !x.startsWith('"') && Number.isFinite(nx) && nx === ny;
}

/** The values with `code` checked or unchecked, in the chooser's order; values the chooser
 * doesn't have stay, after its own. */
export function toggleLiteral(values: string[], choices: Literal[], code: string, on: boolean): string[] {
  const has = (c: string) => values.some((v) => sameLiteral(v, c));
  const own = choices
    .filter((c) => (sameLiteral(c.code, code) ? on : has(c.code)))
    .map((c) => values.find((v) => sameLiteral(v, c.code)) ?? c.code);
  const extra = values.filter((v) => !choices.some((c) => sameLiteral(v, c.code)));
  return [...own, ...extra];
}

// Compare engines: the report `compare_status` returns, and its text.

export interface CompareSummary { mean: number | null; sd: number | null }
export type CompareOutcome = "same" | "different" | "constant" | "notCompared";
export interface CompareReporter {
  reporter: string; settings: [string, string][]; outcome: CompareOutcome;
  statistic: number | null; pValue: number | null;
  netlogo: CompareSummary | null; native: CompareSummary | null; note: string | null;
}
export interface CompareReport {
  experiment: string; seeds: number[]; combinations: number; runs: number;
  level: number; threshold: number; tests: number; different: number; identicalRuns: number;
  failedRuns: [number, number]; reporters: CompareReporter[]; same: boolean; verdict: string;
  seconds: [number, number];
  /** The experiment's own random-seed values, set aside for the comparison's seeds. */
  setAsideSeeds?: string[];
}

/** The combinations of settings a comparison runs at each seed: the experiment's runs over its
 *  repetitions, less its own `random-seed` values, which the comparison sets aside (BehaviorSpace
 *  would set them after the comparison's seed, making its seeds copies of one run). */
export function compareCombinations(runCount: number, repetitions: number, variables: [string, string[]][]): { combinations: number; seedValues: string[] } {
  const seedValues = variables.filter(([name]) => name.trim().toLowerCase() === "random-seed").flatMap(([, values]) => values);
  const perSeed = Math.max(1, seedValues.length);
  return { combinations: Math.max(1, Math.round(runCount / Math.max(1, repetitions) / perSeed)), seedValues };
}

/** What the comparison says about an experiment's own seed values: they are set aside. */
export function setAsideNote(values: string[]): string | null {
  if (!values.length) return null;
  const shown = values.length > 6 ? `${values.slice(0, 5).join(", ")}, …` : values.join(", ");
  return `This experiment sets random-seed itself (${shown}). The comparison sets those values aside and runs each combination at its own seeds instead, so the seeds really differ.`;
}

/** The fewest seeds a comparison runs (`MIN_SEEDS`) and the most (`MAX_SAMPLE`). */
// The fewest seeds by default: a first comparison, quick. With fewer
// than 5 no p-value can fall under the gate's level, so 5 is also the least it takes; 20 or
// more find smaller differences.
export const COMPARE_SEEDS = { min: 5, max: 500, default: 5 };

/** A comparison's time, from the pace of the experiment's last results (`perRun` seconds a run
 * on `engine`): "about 2 min on the native engine", and NetLogo's when it is known. */
export function compareEstimate(runs: number, perRun: number | null, engine: "native" | "netlogo" | null): string | null {
  if (perRun == null || !Number.isFinite(perRun) || perRun <= 0 || !engine) return null;
  const s = runs * perRun;
  const t = s < 60 ? `${Math.max(1, Math.round(s))} s` : s < 3600 ? `${Math.round(s / 60)} min` : `${(s / 3600).toFixed(1)} h`;
  return engine === "native"
    ? `about ${t} on the native engine at the last sweep's pace; NetLogo usually takes several times longer`
    : `about ${t} on NetLogo at the last sweep's pace; the native engine is usually quicker`;
}

/** Time left in a comparison's current engine, from its pace so far. */
export function compareLeft(done: number, total: number, elapsed: number): number {
  return done > 0 && total > done ? (elapsed / done) * (total - done) : NaN;
}

/** What the gate found, in a word or two. */
export function outcomeLabel(o: CompareOutcome): string {
  switch (o) {
    case "same": return "Same";
    case "different": return "Different";
    case "constant": return "Same in every run";
    case "notCompared": return "Not tested";
  }
}

/** A combination of settings as one line; empty when the experiment varies nothing. */
export function settingsLabel(settings: [string, string][]): string {
  return settings.map(([k, v]) => `${k} = ${v}`).join(", ");
}

/** How far a comparison has got: the native engine runs first, then NetLogo. */
export function compareProgress(engine: "native" | "netlogo" | null | undefined, done: number, total: number): string {
  if (!engine) return "Starting…";
  const which = engine === "native" ? "1 of 2: the native engine" : "2 of 2: NetLogo";
  return `${which}, ${done} of ${total} runs`;
}

/** Why a number of seeds can't be used, or null. */
export function seedsProblem(seeds: number): string | null {
  if (!Number.isInteger(seeds)) return "The number of seeds must be a whole number.";
  if (seeds < COMPARE_SEEDS.min || seeds > COMPARE_SEEDS.max) return `The number of seeds must be from ${COMPARE_SEEDS.min} to ${COMPARE_SEEDS.max}.`;
  return null;
}

/** A number for the report: four significant digits, "–" for none. */
export function reportNumber(v: number | null | undefined): string {
  return v == null || !Number.isFinite(v) ? "–" : Number(v.toPrecision(4)).toString();
}
