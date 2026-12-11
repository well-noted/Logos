import { Icon } from "../../icons";
import { sliderRange } from "./support";
import { type CalibrationCtx } from "./context";

/** The parameters to calibrate, with their lowest and highest values. */
export function ParameterTable({ c }: { c: CalibrationCtx }) {
  const { m, spec, set } = c;
  return (
    <>
      <h4 class="cal-h4">Parameters to calibrate</h4>
      {spec.parameters.length === 0 && (
        <p class="muted small">Add the variables whose values you don't know, such as a rate or a threshold, with the lowest and highest
          values worth trying. A slider's range is filled in from the slider.</p>
      )}
      {spec.parameters.length > 0 && <table class="grid-table cal-table">
        <thead><tr><th>Parameter</th><th>Minimum</th><th>Maximum</th><th style="width: 40px" /></tr></thead>
        <tbody>
          {spec.parameters.map((p, i) => (
            <tr>
              <td><input type="text" class="mono" list="cal-globals" value={p.name} aria-label={`Parameter ${i + 1}`} placeholder="variable"
                onInput={(e) => {
                  const name = (e.target as HTMLInputElement).value;
                  // A slider's own range, while the row still has the starting one.
                  const range = p.min === 0 && p.max === 1 ? sliderRange(name) : null;
                  set({ parameters: spec.parameters.map((x, j) => j === i ? { ...x, name, ...range } : x) });
                }} /></td>
              <td><input type="number" step="any" value={p.min} aria-label={`Minimum of ${p.name}`}
                onInput={(e) => set({ parameters: spec.parameters.map((x, j) => j === i ? { ...x, min: Number((e.target as HTMLInputElement).value) } : x) })} /></td>
              <td><input type="number" step="any" value={p.max} aria-label={`Maximum of ${p.name}`}
                onInput={(e) => set({ parameters: spec.parameters.map((x, j) => j === i ? { ...x, max: Number((e.target as HTMLInputElement).value) } : x) })} /></td>
              <td><button class="icon-btn" aria-label={`Remove ${p.name}`} onClick={() => set({ parameters: spec.parameters.filter((_, j) => j !== i) })}><Icon name="close" /></button></td>
            </tr>
          ))}
        </tbody>
      </table>}
      <datalist id="cal-globals">
        {(m.widgets ?? []).map((w) => ("variable" in w.data ? w.data.variable : "")).filter(Boolean).map((g) => <option value={g} />)}
      </datalist>
      <button class="btn small" onClick={() => set({ parameters: [...spec.parameters, { name: "", min: 0, max: 1 }] })}><Icon name="add" /> Parameter</button>
    </>
  );
}
