// Compare engines: the experiment runs on the native engine and on
// NetLogo at the same seeds, and the statistical gate says, reporter by reporter, whether the
// two engines give the same distributions. A section of the experiment editor.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { Icon } from "../icons";
import { addActivity, dirty, ensureWritable, model, saveModel, showToast } from "../state";
import {
  COMPARE_SEEDS, type CompareReport, compareCombinations, compareEstimate, compareLeft, compareProgress, outcomeLabel, reportNumber, seedsProblem, setAsideNote, settingsLabel,
} from "./bspace";

interface ComparisonView {
  id: number; experiment: string; state: string; engine?: "native" | "netlogo" | null;
  done: number; total: number; elapsed: number; report?: CompareReport | null; error?: string | null;
}

export function CompareSection({ exp }: { exp: { name: string; runCount: number; repetitions: number; variables: [string, string[]][] } }) {
  const m = model.value!;
  const [seeds, setSeeds] = useState(COMPARE_SEEDS.default);
  const [view, setView] = useState<ComparisonView | null>(null);
  const phase = useRef<{ engine: string | null; since: number }>({ engine: null, since: 0 });
  useEffect(() => setView(null), [m.id, exp.name]);
  // The pace of this experiment's newest results, for the time a comparison takes.
  const [pace, setPace] = useState<{ perRun: number; engine: "native" | "netlogo" } | null>(null);
  useEffect(() => {
    setPace(null);
    let stale = false;
    (async () => {
      const past = await invoke<{ dir: string; experiment: string; saved: number }[]>("results_past", { id: m.id });
      const last = past.find((p) => p.experiment === exp.name && p.saved > 0);
      if (!last) return;
      const r = await invoke<{ meta: { engineVersion?: string }; runs: { seconds: number }[] }>("results_read", { dir: last.dir });
      const secs = r.runs.map((x) => x.seconds).filter((x) => x > 0);
      if (!stale && secs.length) setPace({ perRun: secs.reduce((a, b) => a + b, 0) / secs.length, engine: r.meta.engineVersion ? "native" : "netlogo" });
    })().catch(() => {});
    return () => { stale = true; };
  }, [m.id, exp.name]);

  // While it runs: which engine, and how many of its runs are done.
  useEffect(() => {
    if (!view || !["running", "stopping"].includes(view.state)) return;
    const t = setInterval(async () => {
      try {
        const v = await invoke<ComparisonView>("compare_status", { id: view.id });
        // Each engine's pace from when it started.
        if (phase.current.engine !== v.engine) phase.current = { engine: v.engine ?? null, since: v.elapsed };
        setView(v);
        if (!["running", "stopping"].includes(v.state)) {
          addActivity(v.state === "finished"
            ? `Compared engines on ${exp.name}: ${v.report?.same ? "same results" : "different results"}`
            : `Compare engines on ${exp.name} ${v.state}`);
        }
      } catch (e) { showToast(errorText(e)); }
    }, 500);
    return () => clearInterval(t);
  }, [view?.id, view?.state]);

  const problem = seedsProblem(seeds);
  const report = view?.report ?? null;
  const { combinations, seedValues } = compareCombinations(exp.runCount, exp.repetitions, exp.variables);
  const seedNote = setAsideNote(report?.setAsideSeeds ?? seedValues);
  const active = view !== null && ["running", "stopping"].includes(view.state);
  const start = async () => {
    if (dirty.value && !(await ensureWritable("compare engines on this experiment"))) return;
    if (dirty.value && !(await saveModel())) return;
    try {
      const id = await invoke<number>("compare_start", { id: model.value!.id, name: exp.name, seeds });
      setView(await invoke<ComparisonView>("compare_status", { id }));
      addActivity(`Comparing engines on ${exp.name} (${seeds} seeds)`);
    } catch (e) { showToast(errorText(e)); }
  };
  const stop = () => { if (view) invoke("compare_stop", { id: view.id }).catch((e) => showToast(errorText(e))); };
  const several = (report?.combinations ?? 1) > 1;

  return (
    <div data-tour="experiments.compare">
      <h3>Compare engines</h3>
      <p class="muted">
        Runs this experiment on the native engine and on NetLogo, each combination of settings at the same seeds on both
        (in place of its repetitions), and tests each reporter's final value and each run's length for the same
        distribution on both engines (the Kolmogorov-Smirnov test at 1% over all the reporters). Needs NetLogo.
      </p>
      <div class="card" style="display: flex; align-items: center; gap: 12px; flex-wrap: wrap">
        <label for="cmp-seeds">Seeds</label>
        <input id="cmp-seeds" type="number" min={COMPARE_SEEDS.min} max={COMPARE_SEEDS.max} value={seeds} style="width: 80px"
          disabled={active} onInput={(e) => setSeeds(Number((e.target as HTMLInputElement).value))} />
        <span class="muted">{problem ?? `${combinations * seeds} runs on each engine${(() => {
          const t = compareEstimate(combinations * seeds, pace?.perRun ?? null, pace?.engine ?? null);
          return t ? `, ${t}` : "";
        })()}`}</span>
        <span style="flex: 1" />
        {active
          ? <>
              <span role="status">{view!.state === "stopping" ? "Stopping…" : compareProgress(view!.engine, view!.done, view!.total)}
                {(() => { const left = compareLeft(view!.done, view!.total, view!.elapsed - phase.current.since); return Number.isFinite(left) && view!.state !== "stopping" ? <span class="muted"> · about {left < 60 ? `${Math.round(left)} s` : `${Math.round(left / 60)} min`} left on this engine</span> : null; })()}</span>
              <button class="btn" onClick={stop} disabled={view!.state === "stopping"}>Stop</button>
            </>
          : <button class="btn" onClick={start} disabled={problem !== null}><Icon name="play" /> Compare engines</button>}
      </div>
      {seedNote && <p class="muted" role="note">{seedNote}</p>}
      {view?.state === "stopped" && <p class="muted">Stopped before the runs finished; no report.</p>}
      {view?.state === "failed" && <p class="err" role="alert">{view.error ?? "The comparison failed."}</p>}
      {report && (
        <div style="margin-top: 8px">
          <p class={report.same ? "ok" : "err"} role="status"><strong>{report.same ? "✓" : "✕"}</strong> {report.verdict}</p>
          <table class="grid-table">
            <thead><tr>
              {several && <th>Settings</th>}
              <th>Reporter</th><th>Result</th><th>NetLogo mean (sd)</th><th>Native mean (sd)</th><th>KS</th><th>p-value</th>
            </tr></thead>
            <tbody>
              {report.reporters.map((r) => (
                <tr>
                  {several && <td class="mono">{settingsLabel(r.settings)}</td>}
                  <td class="mono">{r.reporter}</td>
                  <td class={r.outcome === "different" ? "err" : undefined} title={r.note ?? undefined}>{outcomeLabel(r.outcome)}</td>
                  <td>{r.netlogo ? `${reportNumber(r.netlogo.mean)} (${reportNumber(r.netlogo.sd)})` : "–"}</td>
                  <td>{r.native ? `${reportNumber(r.native.mean)} (${reportNumber(r.native.sd)})` : "–"}</td>
                  <td>{reportNumber(r.statistic)}</td>
                  <td>{r.pValue == null ? "–" : r.pValue.toExponential(2)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p class="muted" style="font-size: 12px">
            {report.runs} runs on each engine at seeds {report.seeds[0]} to {report.seeds[report.seeds.length - 1]};
            a reporter differs when its p-value is under {report.threshold.toExponential(2)} (1% over {report.tests} tests).
            {` ${report.identicalRuns} of ${report.runs} runs were identical on both engines bit for bit.`}
            {(report.failedRuns[0] > 0 || report.failedRuns[1] > 0) && ` Failed runs: ${report.failedRuns[0]} on NetLogo, ${report.failedRuns[1]} natively.`}
            {` ${reportNumber(report.seconds[1])} s natively, ${reportNumber(report.seconds[0])} s on NetLogo.`}
          </p>
        </div>
      )}
    </div>
  );
}
