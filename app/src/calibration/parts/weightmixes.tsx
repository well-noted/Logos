import { dirty } from "../../state";
import { type CalibrationCtx } from "./context";

/** The mixes of weights the calibration may fit. */
export function WeightMixes({ c }: { c: CalibrationCtx }) {
  const { setValues, nested, problems, mixes, groupOf, setMix, paradigmOf, mixChooser, runNested, active } = c;
  return (
    <>
      {mixes.map((mx) => {
        const all = mx.weights.map((w) => w.variable);
        const g = groupOf(mx.breed);
        const on = g?.weights ?? [];
        const chooser = mixChooser(mx.breed);
        return (
          <div class="cal-mix">
            <h4 class="cal-h4">Mix of decision models ({mx.breed})</h4>
            <p class="muted small">Calibrates the shares of the checked decision models in the {mx.breed}' heterogeneous mix (the Interface's
              weight sliders), always summing to 1; the others are held at 0. The decision-model switch rate, if the model has one, is an ordinary parameter.</p>
            <div class="choice-values" role="group" aria-label={`Decision models in the ${mx.breed} mix`}>
              {mx.weights.map((w) => (
                <label><input type="checkbox" checked={on.includes(w.variable)}
                  onChange={(e) => setMix(mx.breed, all, (e.target as HTMLInputElement).checked ? all.filter((x) => on.includes(x) || x === w.variable) : on.filter((x) => x !== w.variable))} /> {w.paradigm}</label>
              ))}
            </div>
            {g && !chooser.ok && (
              <p class="cal-note" role="note">The mix only decides the decision models when <span class="mono">{chooser.variable}</span> is
                "heterogeneous-mix"; this experiment runs other values.
                {setValues && <> <button class="btn small" onClick={() => void setValues(chooser.variable, ['"heterogeneous-mix"'])}>Run it as heterogeneous-mix</button></>}</p>
            )}
            {g && g.weights.length > 1 && (
              <p class="small">
                <button class="btn small" disabled={active || !!nested || problems.length > 0 || dirty.value} onClick={() => void runNested(g)}>Compare mixes of 1 to {g.weights.length} decision models…</button>
                <span class="muted"> Calibrates {paradigmOf(g.weights[0])} alone, then the first two, and so on, so the saved calibrations' AIC, BIC and holdout fit say whether each added decision model earns its place.</span>
              </p>
            )}
            {nested && <p class="cal-progress" role="status">{nested}</p>}
          </div>
        );
      })}
    </>
  );
}
