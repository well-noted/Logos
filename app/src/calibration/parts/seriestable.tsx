import { Icon } from "../../icons";
import { type Measure, type RuleOp, MEASURES } from "../logic";
import { stepOf } from "./support";
import { type CalibrationCtx } from "./context";

/** The recorded series, and the acceptance rules over them. */
export function SeriesTable({ c }: { c: CalibrationCtx }) {
  const { exp, set, series, rules, setSeries, setRule } = c;
  return (
    <>
      <h4 class="cal-h4">Recorded series and an acceptance rule</h4>
      <p class="muted small">Optional: a metric's series as recorded (a CSV in the model's folder, a row per step, and a column naming the
        condition if it differs by condition). Each condition's mean series at the best setting is set against it, and the rule's rows
        (all must pass) decide whether it is accepted. Steps from "hold out from" on are reported apart.</p>
      {series.length > 0 && <table class="grid-table cal-table">
        <thead><tr><th>Metric</th><th>File</th><th>Step column</th><th>Value column</th><th>Condition column</th><th>Hold out from step</th><th style="width: 40px" /></tr></thead>
        <tbody>
          {series.map((x, i) => (
            <tr>
              <td><select value={x.metric} aria-label={`Recorded series ${i + 1} metric`} onChange={(e) => setSeries(i, { metric: (e.target as HTMLSelectElement).value })}>
                {[...new Set([...exp.metrics, x.metric])].map((v) => <option value={v}>{v}</option>)}</select></td>
              <td><input type="text" class="mono" value={x.file} placeholder="data/observed.csv" aria-label={`Recorded series ${i + 1} file`}
                onInput={(e) => setSeries(i, { file: (e.target as HTMLInputElement).value })} /></td>
              <td><input type="text" class="mono" value={x.stepColumn} placeholder="step" aria-label={`Recorded series ${i + 1} step column`}
                onInput={(e) => setSeries(i, { stepColumn: (e.target as HTMLInputElement).value })} /></td>
              <td><input type="text" class="mono" value={x.valueColumn} placeholder="value" aria-label={`Recorded series ${i + 1} value column`}
                onInput={(e) => setSeries(i, { valueColumn: (e.target as HTMLInputElement).value })} /></td>
              <td><input type="text" class="mono" value={x.conditionColumn ?? ""} placeholder="none" aria-label={`Recorded series ${i + 1} condition column`}
                onInput={(e) => setSeries(i, { conditionColumn: (e.target as HTMLInputElement).value || null })} /></td>
              <td><input type="number" min={0} step={1} value={x.holdoutFrom ?? ""} placeholder="none" aria-label={`Recorded series ${i + 1} held out from`}
                onInput={(e) => setSeries(i, { holdoutFrom: stepOf((e.target as HTMLInputElement).value) })} /></td>
              <td><button class="icon-btn" aria-label={`Remove recorded series ${i + 1}`}
                onClick={() => set({ series: series.filter((_, j) => j !== i), rules: rules.filter((r) => r.series !== i).map((r) => (r.series > i ? { ...r, series: r.series - 1 } : r)) })}><Icon name="close" /></button></td>
            </tr>
          ))}
        </tbody>
      </table>}
      <button class="btn small" disabled={exp.metrics.length === 0}
        onClick={() => set({ series: [...series, { metric: exp.metrics[0], file: "", stepColumn: "", valueColumn: "" }] })}><Icon name="add" /> Recorded series</button>
      {series.length > 0 && <>
        {rules.length > 0 && <table class="grid-table cal-table">
          <thead><tr><th>Series</th><th>Measure</th><th>Is</th><th>Tolerance</th><th style="width: 40px" /></tr></thead>
          <tbody>
            {rules.map((r, i) => (
              <tr>
                <td><select value={r.series} aria-label={`Rule ${i + 1} series`} onChange={(e) => setRule(i, { series: Number((e.target as HTMLSelectElement).value) })}>
                  {series.map((x, j) => <option value={j}>{x.metric}</option>)}</select></td>
                <td><select value={r.measure} aria-label={`Rule ${i + 1} measure`} onChange={(e) => {
                  const m = MEASURES.find((x) => x.value === (e.target as HTMLSelectElement).value)!;
                  setRule(i, { measure: m.value as Measure, op: m.op, value: m.value0 });
                }}>{MEASURES.map((m) => <option value={m.value}>{m.label}</option>)}</select></td>
                <td><select value={r.op} aria-label={`Rule ${i + 1} comparison`} onChange={(e) => setRule(i, { op: (e.target as HTMLSelectElement).value as RuleOp })}>
                  {(["within", "<", "<=", ">", ">="] as RuleOp[]).map((o) => <option value={o}>{o === "within" ? "within ± of 1" : o}</option>)}</select></td>
                <td><input type="number" step="any" value={Number.isFinite(r.value) ? r.value : ""} aria-label={`Rule ${i + 1} tolerance`}
                  onInput={(e) => { const v = (e.target as HTMLInputElement).value; setRule(i, { value: v.trim() ? Number(v) : NaN }); }} /></td>
                <td><button class="icon-btn" aria-label={`Remove rule ${i + 1}`} onClick={() => set({ rules: rules.filter((_, j) => j !== i) })}><Icon name="close" /></button></td>
              </tr>
            ))}
          </tbody>
        </table>}
        <button class="btn small" onClick={() => set({ rules: [...rules, { series: 0, measure: "peak-height", op: "within", value: 0.1 }] })}><Icon name="add" /> Rule</button>
      </>}
    </>
  );
}
