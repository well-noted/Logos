import { Icon } from "../../icons";
import { stepOf } from "./support";
import { type CalibrationCtx } from "./context";

/** The observed values to match. */
export function TargetTable({ c }: { c: CalibrationCtx }) {
  const { exp, spec, set } = c;
  return (
    <>
      <h4 class="cal-h4">Observed values to match</h4>
      {spec.targets.length === 0 && (
        <p class="muted small">{exp.metrics.length === 0
          ? "Add a metric to the experiment's reporters first: calibration compares a metric's final value with the value observed."
          : "Add a metric of the experiment and the value observed for it, in your data or the literature, that the runs should come close to. A metric observed at several steps makes a series."}</p>
      )}
      {spec.targets.length > 0 && <table class="grid-table cal-table">
        <thead><tr><th>Metric</th><th title="The step it was observed at; empty for the end of the run">At step</th><th>Observed value</th>
          <th title="The error is divided by this; the observed value's size if left empty">Scale (optional)</th>
          <th title="Left out of the fit and reported beside it, to see whether the fit holds on values it wasn't fitted to">Hold out</th><th style="width: 40px" /></tr></thead>
        <tbody>
          {spec.targets.map((t, i) => (
            <tr>
              <td><select value={t.metric} aria-label={`Target metric ${i + 1}`}
                onChange={(e) => set({ targets: spec.targets.map((x, j) => j === i ? { ...x, metric: (e.target as HTMLSelectElement).value } : x) })}>
                {[...new Set([...exp.metrics, t.metric])].map((x) => <option value={x}>{x}</option>)}
              </select></td>
              <td><input type="number" min={0} step={1} value={t.step ?? ""} placeholder="end" aria-label={`Step of ${t.metric}`} style="width: 80px"
                onInput={(e) => set({ targets: spec.targets.map((x, j) => j === i ? { ...x, step: stepOf((e.target as HTMLInputElement).value) } : x) })} /></td>
              <td><input type="number" step="any" value={Number.isFinite(t.observed) ? t.observed : ""} placeholder="observed" aria-label={`Observed ${t.metric}`}
                onInput={(e) => { const v = (e.target as HTMLInputElement).value; set({ targets: spec.targets.map((x, j) => j === i ? { ...x, observed: v.trim() ? Number(v) : NaN } : x) }); }} /></td>
              <td><input type="number" step="any" value={t.scale ?? ""} placeholder="auto" aria-label={`Scale of ${t.metric}`}
                onInput={(e) => { const v = (e.target as HTMLInputElement).value; set({ targets: spec.targets.map((x, j) => j === i ? { ...x, scale: v ? Number(v) : null } : x) }); }} /></td>
              <td><input type="checkbox" checked={!!t.holdout} aria-label={`Hold out ${t.metric}`}
                onChange={(e) => set({ targets: spec.targets.map((x, j) => j === i ? { ...x, holdout: (e.target as HTMLInputElement).checked } : x) })} /></td>
              <td><button class="icon-btn" aria-label={`Remove ${t.metric}`} onClick={() => set({ targets: spec.targets.filter((_, j) => j !== i) })}><Icon name="close" /></button></td>
            </tr>
          ))}
        </tbody>
      </table>}
      <button class="btn small" disabled={exp.metrics.length === 0} onClick={() => set({ targets: [...spec.targets, { metric: exp.metrics[0], observed: NaN }] })}><Icon name="add" /> Observed value</button>
    </>
  );
}
