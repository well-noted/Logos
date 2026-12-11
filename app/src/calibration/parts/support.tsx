import { Icon } from "../../icons";
import { model } from "../../state";
import { type Fit, type Method, type Spec, type Summary, METHOD_NAMES, SUMMARIES, badRuns, dimsOf, fitText, histogram } from "../logic";

export interface Estimate { name: string; mean: number; sd: number; low: number; high: number }
export interface ConditionFit { condition: string; distance: number | null; runs: number; point?: number[]; nearBest?: boolean }
export interface Cluster { settings: number; best: number[]; bestDistance: number; low: number[]; high: number[] }
export interface MethodEstimate { method: string; settings: number; estimates: Estimate[] }
export interface ProfileLine { parameter: string; values: number[]; distances: (number | null)[]; flatShare: number; verdict: string }
export interface Result {
  method: string; runs: number; waves: number; done: boolean;
  best: number[]; bestDistance: number | null; estimates: Estimate[];
  effectiveSampleSize?: number | null;
  fit?: Fit; summary?: Summary; tolerance?: number; bestRuns?: (number | null)[];
  conditions?: ConditionFit[]; conditionBest?: ConditionFit[];
  patterns?: { label: string; conditions: [string, number, number][] }[];
  holdoutDistance?: number | null; observations?: number; aic?: number | null; bic?: number | null;
  clusters?: Cluster[]; comparison?: MethodEstimate[]; bootstrap?: Estimate[]; profiles?: ProfileLine[];
  /** The reported variables (parameters, then mixes' weights) and the best setting's values. */
  variables?: string[]; bestValues?: number[];
  acceptance?: { condition: string; passed: boolean; rules: RuleCheck[] }[];
  seriesFits?: { condition: string; metric: string; steps: number[]; recorded: number[]; model: (number | null)[]; holdoutFrom?: number | null }[];
  holdoutSeedDistance?: number | null;
}
export interface RuleCheck {
  label: string; value: number | null; passed: boolean;
  holdoutSteps?: number | null; holdoutStepsPassed?: boolean | null; holdoutSeeds?: number | null; holdoutSeedsPassed?: boolean | null;
}

/** A result's reported variables and the best setting's values of them. */
export function bestOf(result: Result, spec: Spec): { names: string[]; values: number[] } {
  return result.variables?.length
    ? { names: result.variables, values: result.bestValues ?? [] }
    : { names: spec.parameters.map((p) => p.name), values: result.best };
}

/** A reported variable's range: a parameter's own, or 0 to 1 for a weight. */
export function rangeOf(spec: Spec, name: string): { min: number; max: number } {
  return spec.parameters.find((p) => p.name === name) ?? { min: 0, max: 1 };
}
export interface View {
  id: number; experiment: string; folder: string; state: string; wave: number; waves: number;
  study?: number | null; result?: Result | null; error?: string | null;
}
export interface Saved { folder: string; path: string; spec: Spec; result: Result }

export interface ExperimentLike {
  name: string;
  metrics: string[];
  variables: [string, string[]][];
  repetitions: number;
}

/** The methods offered as a choice; a profile starts from a result instead. */
export const METHODS: { kind: Method["kind"]; title: string; what: string; make: () => Method }[] = [
  { kind: "abc-smc", title: "Approximate Bayesian computation (ABC-SMC)", what: "A posterior distribution of the parameters: their likely values and how sure the data make them.", make: () => ({ kind: "abc-smc", particles: 100, waves: 5, quantile: 0.5 }) },
  { kind: "nsga2", title: "Genetic algorithm (NSGA-II)", what: "The trade-offs between several targets, when no parameter set matches all of them.", make: () => ({ kind: "nsga2", population: 40, generations: 10 }) },
  { kind: "gp-ei", title: "Expected improvement (Gaussian process)", what: "A good fit in few runs, for slow models: a surrogate chooses where to run next.", make: () => ({ kind: "gp-ei", initial: 20, batch: 5, waves: 6 }) },
  { kind: "simulated-annealing", title: "Simulated annealing", what: "One good fit by a random walk that sometimes accepts a worse one while it is hot, then settles. One run per wave, so the runs go one after another.", make: () => ({ kind: "simulated-annealing", iterations: 200, initial_temperature: 1, cooling_rate: 0.98, step_size: 0.2 }) },
  { kind: "differential-evolution", title: "Differential evolution", what: "One good fit by a population that mixes its own members' differences, for rough or many-peaked fits.", make: () => ({ kind: "differential-evolution", population: 20, f: 0.7, cr: 0.9, generations: 15 }) },
  { kind: "hybrid-evolutionary", title: "Evolution strategy with polish (IPOP-CMA-ES)", what: "One good fit for hard fits: a self-adapting evolution strategy that restarts with a bigger population, then Nelder-Mead or Solis-Wets polishes the best setting.", make: () => ({ kind: "hybrid-evolutionary", generations: 60, restarts: 2, population: null, sigma: 0.3, local_search: "nelder-mead", polish_waves: 40 }) },
  { kind: "morris-fit", title: "Screen the parameters, then fit (Morris)", what: "Many parameters: a Morris screening run finds the ones the fit depends on, and differential evolution fits only those.", make: () => ({ kind: "morris-fit", trajectories: 10, levels: 4, keep: 0.1, then: { kind: "differential-evolution", population: 20, f: 0.7, cr: 0.9, generations: 15 } }) },
  { kind: "sample", title: "Compare methods on one sample", what: "One sample of settings read four ways (near the best, rejection ABC, the patterns, a surrogate), each parameter's estimates side by side.", make: () => ({ kind: "sample", settings: 200 }) },
];

export const fmt = (v: number | null | undefined) => (v != null && Number.isFinite(v) ? Number(v.toPrecision(4)).toString() : "–");
export const num = (v: number | null | undefined) => (v == null ? Infinity : v);

/** A slider's range, to start a parameter of that name from. */
export function sliderRange(name: string): { min: number; max: number } | null {
  const w = (model.value?.widgets ?? []).find((x) => x.data.kind === "slider" && x.data.variable.toLowerCase() === name.trim().toLowerCase());
  if (!w || w.data.kind !== "slider") return null;
  const min = Number(w.data.min), max = Number(w.data.max);
  return Number.isFinite(min) && Number.isFinite(max) && min < max ? { min, max } : null;
}

/** A saved spec to start editing from: a profile goes back to the first method. */
export const editable = (s: Spec): Spec => (s.method.kind === "profile" ? { ...s, method: METHODS[0].make() } : s);

/** A step typed in a table: blank for the end of the run. */
export const stepOf = (v: string): number | null => (v.trim() === "" || !(Number(v) >= 0) ? null : Math.floor(Number(v)));

export function SavedList({ saved, prefix, onShow }: { saved: Saved[]; prefix: string; onShow: (s: Saved) => void }) {
  const methodTitle = (k: string) => k === "profile" ? "Profile around the best fit" : METHODS.find((x) => x.kind === k)?.title ?? k;
  const anyCriteria = saved.some((s) => s.result.aic != null);
  return (
    <>
      <h4 class="cal-h4">Saved calibrations</h4>
      <table class="grid-table cal-saved-table">
        <thead><tr><th>When</th><th>Method</th><th title="Parameters calibrated">k</th><th title="Observed values fitted">n</th><th>Best fit</th>
          <th title="The held-out values' fit at the best setting">Holdout</th>{anyCriteria && <><th>AIC</th><th>BIC</th></>}<th /></tr></thead>
        <tbody>
          {saved.map((s) => (
            <tr>
              <td class="mono">{s.folder.split("/").pop()!.slice(prefix.length)}</td>
              <td>{s.spec.label ?? methodTitle(s.spec.method.kind)}{s.result.done ? "" : <span class="muted"> (unfinished)</span>}</td>
              <td>{dimsOf(s.spec)}</td>
              <td>{s.result.observations ?? s.spec.targets.length}</td>
              <td>{fitText(num(s.result.bestDistance), s.result.fit)}</td>
              <td>{s.result.holdoutDistance != null ? fitText(s.result.holdoutDistance, s.result.fit) : ""}</td>
              {anyCriteria && <><td>{fmt(s.result.aic)}</td><td>{fmt(s.result.bic)}</td></>}
              <td><button class="btn small" onClick={() => onShow(s)}>Show</button></td>
            </tr>
          ))}
        </tbody>
      </table>
      {anyCriteria && <p class="muted small">Comparing calibrations of the same observed values: lower AIC or BIC is better once the extra parameters are
        paid for, and a drop of less than about 2 doesn't make the larger model the better one. The holdout fit says the same on values neither was fitted to.</p>}
    </>
  );
}

export function ResultCard({ result, spec, folder, onNotebook, onContinue, onCheck, checkRuns }: {
  result: Result; spec: Spec; folder: string; onNotebook: (folder: string) => void; onContinue?: () => void;
  onCheck?: () => void; checkRuns: number;
}) {
  const rel = folder.replace(/\\/g, "/").replace(/^.*\/(results\/[^/]+)$/, "$1");
  const abc = result.method === "abc-smc";
  const profile = result.method === "profile";
  const best = num(result.bestDistance);
  const tol = result.tolerance ?? 0;
  const clusters = result.clusters ?? [];
  const nearConditions = (result.conditionBest ?? []).filter((c) => c.nearBest);
  return (
    <div class="card cal-result">
      <p>
        <strong>{result.done ? "Finished" : "So far"}:</strong> {result.runs} parameter sets in {result.waves} wave{result.waves === 1 ? "" : "s"}.
        {bestOf(result, spec).values.length > 0 && <> Best match {bestOf(result, spec).names.map((n, i) => `${n} = ${fmt(bestOf(result, spec).values[i])}`).join(", ")} ({fitText(best, result.fit)}).</>}
      </p>
      {result.holdoutDistance != null && <p class="small">Held-out values at the best setting: {fitText(result.holdoutDistance, result.fit)}.</p>}
      {result.estimates.length > 0 && (
        <table class="grid-table">
          <thead><tr><th>Parameter</th><th>{abc ? "Posterior mean" : "Mean"}</th><th>Sd</th><th>{abc ? "95% interval" : "Range of the best"}</th></tr></thead>
          <tbody>
            {result.estimates.map((e) => (
              <tr><td class="mono">{e.name}</td><td>{fmt(e.mean)}</td><td>{fmt(e.sd)}</td><td>{fmt(e.low)} to {fmt(e.high)}</td></tr>
            ))}
          </tbody>
        </table>
      )}
      {!profile && result.estimates.length > 0 && <p class="muted small">
        {abc ? `From the final population of the posterior (effective sample size ${fmt(result.effectiveSampleSize ?? 0)}); a small one means more runs per wave would help.`
          : result.method === "nsga2" ? "From the non-dominated members of the final population."
          : "From the best tenth of the settings."}
      </p>}
      <BestRuns runs={(result.bestRuns ?? []).map(num)} summary={result.summary} fit={result.fit} />
      <Conditions result={result} />
      {(clusters.length > 1 || nearConditions.length > 1) && (
        <div class="cal-equifinal" role="note">
          <strong>Several explanations fit about as well</strong>
          <span class="muted small"> (within {fmt(tol)} of the best). A good fit doesn't make a model correct.</span>
          {clusters.length > 1 && <>
            <p class="small">{clusters.length} groups of settings, far apart in the parameters:</p>
            <table class="grid-table">
              <thead><tr><th>Group</th><th>Settings</th><th>Best</th>{bestOf(result, spec).names.map((n) => <th class="mono">{n}</th>)}</tr></thead>
              <tbody>{clusters.slice(0, 6).map((c, i) => (
                <tr><td>{i + 1}</td><td>{c.settings}</td><td>{fitText(c.bestDistance, result.fit)}</td>
                  {c.low.map((lo, j) => <td>{fmt(lo)} to {fmt(c.high[j])}</td>)}</tr>
              ))}</tbody>
            </table>
          </>}
          {nearConditions.length > 1 && <p class="small">Conditions whose own best fits about as well as the best one's: {nearConditions.map((c) => c.condition).join("; ")}.</p>}
        </div>
      )}
      {(result.acceptance?.length ?? 0) > 0 && <Acceptance result={result} />}
      {result.holdoutSeedDistance != null && <p class="small">Runs with held-out seeds at the best setting: {fitText(result.holdoutSeedDistance, result.fit)}.</p>}
      {(result.comparison?.length ?? 0) > 0 && <MethodsChart spec={spec} result={result} />}
      {!result.comparison?.length && (result.bootstrap?.length ?? 0) > 0 && (
        <p class="small">Resampling the runs of each setting moves the best to: {result.bootstrap!.map((e) => `${e.name} ${fmt(e.low)} to ${fmt(e.high)}`).join(", ")} (95%).</p>
      )}
      {(result.profiles?.length ?? 0) > 0 && <Profiles lines={result.profiles!} fit={result.fit} />}
      <div class="card-actions">
        <button class="btn small" onClick={() => onNotebook(rel)}><Icon name="results" /> Open in notebook</button>
        {onContinue && <button class="btn small" onClick={onContinue}>Continue</button>}
        {onCheck && <button class="btn small" onClick={onCheck} title={`Each parameter at 9 values across its range, the others at the best fit: ${checkRuns.toLocaleString()} runs`}>
          Check how firmly the data fix each estimate…</button>}
      </div>
    </div>
  );
}

/** The best setting's runs: how their own fits spread, so runs that never match are seen. */
export function BestRuns({ runs, summary, fit }: { runs: number[]; summary?: Summary; fit?: Fit }) {
  if (runs.length < 2) return null;
  const h = histogram(fit === "index" ? runs.map((d) => 1 - d) : runs);
  const bad = badRuns(runs);
  const top = Math.max(1, ...h.bins);
  const W = 240, H = 44, bw = W / Math.max(1, h.bins.length);
  return (
    <div class="cal-runs">
      <svg width={W} height={H + 14} role="img" aria-label={`The best setting's ${runs.length} runs, by their own fit`}>
        {h.bins.map((c, i) => <rect x={i * bw + 1} y={H - (H * c) / top} width={bw - 2} height={(H * c) / top} class="cal-bar" />)}
        <text x={0} y={H + 12} class="cal-axis">{fmt(h.lo)}</text>
        <text x={W} y={H + 12} class="cal-axis" text-anchor="end">{fmt(h.hi)}</text>
      </svg>
      <span class="small">
        The best setting's {runs.length} runs by their own {fit === "index" ? "fit index" : "distance"}; the setting is judged by {SUMMARIES.find((s) => s.value === (summary ?? "mean-values"))!.label}.
        {bad > 0 && <> <strong>{bad}</strong> run{bad === 1 ? "" : "s"} fit much worse than the typical one{h.missing ? ` (${h.missing} with no number)` : ""}.</>}
      </span>
    </div>
  );
}

/** The best setting under each condition, and the patterns each condition's runs passed. */
export function Conditions({ result }: { result: Result }) {
  const conds = result.conditions ?? [];
  const pats = result.patterns ?? [];
  if (conds.length === 0 && pats.length === 0) return null;
  const names = conds.length ? conds.map((c) => c.condition) : [...new Set(pats.flatMap((p) => p.conditions.map((c) => c[0])))];
  return (
    <table class="grid-table cal-conditions">
      <thead><tr><th>{names.length > 1 || names[0] ? "Condition" : ""}</th>{conds.length > 0 && <th>Fit at the best setting</th>}{pats.map((p) => <th class="mono">{p.label}</th>)}</tr></thead>
      <tbody>
        {names.map((n) => {
          const c = conds.find((x) => x.condition === n);
          return (
            <tr>
              <td>{n || "All runs"}</td>
              {conds.length > 0 && <td>{c ? fitText(num(c.distance), result.fit) : ""}</td>}
              {pats.map((p) => {
                const cell = p.conditions.find((x) => x[0] === n);
                if (!cell) return <td />;
                const [, passed, runs] = cell;
                return <td class={passed === runs ? "ok" : passed === 0 ? "err" : ""}>{passed === runs ? "✓" : passed === 0 ? "✕" : "◐"} {passed} of {runs}</td>;
              })}
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

/** Each parameter's estimates from every method on one sample, on one chart per parameter:
 * a line for the 95% interval and a dot at the mean. */
export function MethodsChart({ spec, result }: { spec: Spec; result: Result }) {
  const rows: MethodEstimate[] = [...(result.comparison ?? [])];
  if (result.bootstrap?.length) rows.push({ method: "bootstrap", settings: 0, estimates: result.bootstrap });
  const W = 420, label = 210, rowH = 20;
  return (
    <div class="cal-methods-chart">
      <h4 class="cal-h4">The methods on one sample</h4>
      {bestOf(result, spec).names.map((name, j) => {
        const p = { name, ...rangeOf(spec, name) };
        const sx = (v: number) => label + ((v - p.min) / (p.max - p.min || 1)) * (W - label - 10);
        return (
          <svg width={W} height={rows.length * rowH + 22} role="img" aria-label={`Estimates of ${p.name} from each method`}>
            <text x={0} y={12} class="cal-axis mono">{p.name}</text>
            <text x={label} y={12} class="cal-axis">{fmt(p.min)}</text>
            <text x={W - 10} y={12} class="cal-axis" text-anchor="end">{fmt(p.max)}</text>
            {rows.map((r, i) => {
              const e = r.estimates[j];
              const y = 22 + i * rowH + rowH / 2;
              return (
                <g>
                  <text x={0} y={y + 4} class="cal-axis">{METHOD_NAMES[r.method] ?? r.method}{r.method !== "bootstrap" ? ` (${r.settings})` : ""}</text>
                  <line x1={label} x2={W - 10} y1={y} y2={y} class="cal-track" />
                  {e && <>
                    <line x1={sx(e.low)} x2={sx(e.high)} y1={y} y2={y} class="cal-interval" />
                    <circle cx={sx(e.mean)} cy={y} r={4} class="cal-dot" />
                  </>}
                  {!e && <text x={label + 4} y={y + 4} class="cal-axis">none accepted</text>}
                </g>
              );
            })}
          </svg>
        );
      })}
      <p class="muted small">Each line is a method's 95% range, the dot its mean. Methods that disagree mean the estimate depends on how the fit is judged.</p>
    </div>
  );
}

/** The best setting's mean series against the recorded ones, and the acceptance rule per
 * condition. */
export function Acceptance({ result }: { result: Result }) {
  const W = 220, H = 70;
  const v = (x: number | null | undefined) => (x == null ? "–" : fmt(x));
  return (
    <div class="cal-acceptance">
      <h4 class="cal-h4">Against the recorded series</h4>
      <div class="cal-profile-row">
        {(result.seriesFits ?? []).map((f) => {
          const ys = [...f.recorded, ...f.model.filter((x): x is number => x != null)];
          const lo = Math.min(...ys), hi = Math.max(...ys);
          const x0 = f.steps[0], x1 = f.steps[f.steps.length - 1];
          const sx = (s: number) => ((s - x0) / (x1 - x0 || 1)) * W;
          const sy = (y: number) => H - ((y - lo) / (hi - lo || 1)) * H + 2;
          const line = (vals: (number | null)[]) => f.steps.map((s, i) => (vals[i] == null ? null : `${sx(s)},${sy(vals[i]!)}`)).filter(Boolean).join(" ");
          return (
            <figure>
              <svg width={W} height={H + 6} role="img" aria-label={`${f.metric}${f.condition ? ` (${f.condition})` : ""}: recorded and model`}>
                {f.holdoutFrom != null && <rect x={sx(f.holdoutFrom)} y={0} width={Math.max(0, W - sx(f.holdoutFrom))} height={H + 4} class="cal-held" />}
                <polyline points={line(f.recorded)} class="cal-recorded" />
                <polyline points={line(f.model)} class="cal-line" />
              </svg>
              <figcaption><span class="mono">{f.metric}</span>{f.condition ? `, ${f.condition}` : ""}: recorded (gray), model (blue){f.holdoutFrom != null ? "; shaded steps held out" : ""}</figcaption>
            </figure>
          );
        })}
      </div>
      <table class="grid-table cal-conditions">
        <thead><tr><th>Condition</th><th>Rule</th><th>Value</th><th>Held-out steps</th><th>Held-out seeds</th></tr></thead>
        <tbody>
          {(result.acceptance ?? []).flatMap((a) => a.rules.map((r, i) => (
            <tr>
              <td>{i === 0 ? <><strong>{a.condition || "All runs"}</strong> <span class={a.passed ? "ok" : "err"}>{a.passed ? "✓ accepted" : "✕ not accepted"}</span></> : ""}</td>
              <td class="mono">{r.label}</td>
              <td class={r.passed ? "ok" : "err"}>{r.passed ? "✓" : "✕"} {v(r.value)}</td>
              <td>{r.holdoutSteps != null ? <span class={r.holdoutStepsPassed ? "ok" : "err"}>{r.holdoutStepsPassed ? "✓" : "✕"} {v(r.holdoutSteps)}</span> : ""}</td>
              <td>{r.holdoutSeeds != null ? <span class={r.holdoutSeedsPassed ? "ok" : "err"}>{r.holdoutSeedsPassed ? "✓" : "✕"} {v(r.holdoutSeeds)}</span> : ""}</td>
            </tr>
          )))}
        </tbody>
      </table>
    </div>
  );
}

export const VERDICTS: Record<string, string> = {
  pinned: "pinned down: only values near the best fit as well",
  loose: "loosely fixed",
  flat: "flat: most of the range fits about as well",
};

/** A profile: the fit along each parameter with the others at the best. */
export function Profiles({ lines, fit }: { lines: ProfileLine[]; fit?: Fit }) {
  const W = 200, H = 60;
  return (
    <div class="cal-profiles">
      <h4 class="cal-h4">How firmly the data fix each estimate</h4>
      <div class="cal-profile-row">
        {lines.map((l) => {
          const d = l.distances.map(num);
          const ys = d.map((v) => (fit === "index" ? 1 - v : v)).filter(Number.isFinite);
          const lo = Math.min(...ys), hi = Math.max(...ys);
          const x0 = l.values[0], x1 = l.values[l.values.length - 1];
          const sx = (v: number) => ((v - x0) / (x1 - x0 || 1)) * W;
          const sy = (v: number) => H - ((v - lo) / (hi - lo || 1)) * H;
          const pts = l.values.map((x, i) => [x, fit === "index" ? 1 - d[i] : d[i]] as const).filter(([, y]) => Number.isFinite(y));
          return (
            <figure>
              <svg width={W} height={H + 4} role="img" aria-label={`${fit === "index" ? "Fit index" : "Distance"} along ${l.parameter}`}>
                <polyline points={pts.map(([x, y]) => `${sx(x)},${sy(y) + 2}`).join(" ")} class="cal-line" />
              </svg>
              <figcaption><span class="mono">{l.parameter}</span>: {VERDICTS[l.verdict] ?? l.verdict} ({Math.round(l.flatShare * 100)}% of the range)</figcaption>
            </figure>
          );
        })}
      </div>
      <p class="muted small">Each parameter across its range with the others at the best fit; the share is the part of the range that fits within the tolerance of the line's best.</p>
    </div>
  );
}
