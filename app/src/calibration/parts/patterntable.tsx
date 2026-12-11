import { Icon } from "../../icons";
import { type PatternOp } from "../logic";
import { stepOf } from "./support";
import { type CalibrationCtx } from "./context";

/** The patterns each run passes or fails. */
export function PatternTable({ c }: { c: CalibrationCtx }) {
  const { exp, patterns, set, setPattern } = c;
  return (
    <>
      <h4 class="cal-h4">Patterns the model must reproduce</h4>
      <p class="muted small">Optional: qualitative patterns each run passes or fails, such as "count homesteads &gt;= 20 at step 100", reported per condition.
        On one sample, a setting is accepted when every one of its runs passes every pattern.</p>
      {patterns.length > 0 && <table class="grid-table cal-table">
        <thead><tr><th>Metric</th><th>Is</th><th>Value</th><th>At step</th><th style="width: 40px" /></tr></thead>
        <tbody>
          {patterns.map((p, i) => (
            <tr>
              <td><select value={p.metric} aria-label={`Pattern ${i + 1} metric`} onChange={(e) => setPattern(i, { metric: (e.target as HTMLSelectElement).value })}>
                {[...new Set([...exp.metrics, p.metric])].map((x) => <option value={x}>{x}</option>)}
              </select></td>
              <td><select value={p.op} aria-label={`Pattern ${i + 1} comparison`} onChange={(e) => setPattern(i, { op: (e.target as HTMLSelectElement).value as PatternOp })}>
                {(["<", "<=", ">", ">="] as PatternOp[]).map((o) => <option value={o}>{o}</option>)}
              </select></td>
              <td><input type="number" step="any" value={Number.isFinite(p.value) ? p.value : ""} aria-label={`Pattern ${i + 1} value`}
                onInput={(e) => { const v = (e.target as HTMLInputElement).value; setPattern(i, { value: v.trim() ? Number(v) : NaN }); }} /></td>
              <td><input type="number" min={0} step={1} value={p.step ?? ""} placeholder="end" style="width: 80px" aria-label={`Pattern ${i + 1} step`}
                onInput={(e) => setPattern(i, { step: stepOf((e.target as HTMLInputElement).value) })} /></td>
              <td><button class="icon-btn" aria-label={`Remove pattern ${i + 1}`} onClick={() => set({ patterns: patterns.filter((_, j) => j !== i) })}><Icon name="close" /></button></td>
            </tr>
          ))}
        </tbody>
      </table>}
      <button class="btn small" disabled={exp.metrics.length === 0} onClick={() => set({ patterns: [...patterns, { metric: exp.metrics[0], op: ">=", value: NaN }] })}><Icon name="add" /> Pattern</button>
    </>
  );
}
