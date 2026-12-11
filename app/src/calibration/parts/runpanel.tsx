import { Icon } from "../../icons";
import { dirty } from "../../state";
import { costOf, dimsOf, fitText, surrogateFor } from "../logic";
import { num } from "./support";
import { type CalibrationCtx } from "./context";

/** The card that starts and stops a calibration, with what is wrong, its cost and its progress. */
export function RunPanel({ c }: { c: CalibrationCtx }) {
  const { spec, running, progress, error, set, reps, crossed, cost, problems, start, stop, active } = c;
  return (
    <>
      <div class="card cal-run">
        {problems.length > 0
          ? <span class="muted">{problems[0]}</span>
          : <span><strong>{cost.runs.toLocaleString()}</strong> runs: {cost.settings.toLocaleString()} settings × {cost.perSetting} run{cost.perSetting === 1 ? "" : "s"} each
              {cost.perSetting > 1 && <span class="muted"> ({[reps > 1 ? `${reps} repetitions` : "", crossed > 1 ? `${crossed} other values` : ""].filter(Boolean).join(" × ")})</span>}</span>}
        {dirty.value && <span class="muted">Save the model first.</span>}
        <span style="flex: 1" />
        {active
          ? <button class="btn" onClick={() => void stop()}><Icon name="stop" /> Stop after this wave</button>
          : <button class="btn primary" disabled={problems.length > 0 || dirty.value} onClick={() => void start()}><Icon name="play" /> Calibrate</button>}
      </div>
      {problems.length === 0 && cost.large && (
        <p class="cal-note" role="note">
          That is a large calibration. Expected improvement fits a surrogate to the runs so far and needs far fewer settings
          ({costOf(surrogateFor(dimsOf(spec)), dimsOf(spec), reps, crossed).runs.toLocaleString()} runs here).
          {" "}<button class="btn small" onClick={() => set({ method: surrogateFor(dimsOf(spec)) })}>Use expected improvement</button>
          {" "}The Replicates needed analysis, in a notebook of an earlier run, says how many runs a setting needs.
        </p>
      )}
      {error && <p class="err" role="alert">{error}</p>}
      {active && running && (
        <p class="cal-progress" role="status">
          Wave {running.wave} of {running.waves}
          {progress && progress.total > 0 && <> · {progress.done} of {progress.total} runs</>}
          {running.result && Number.isFinite(num(running.result.bestDistance)) && <> · best so far: {fitText(num(running.result.bestDistance), running.result.fit)}</>}
        </p>
      )}
    </>
  );
}
