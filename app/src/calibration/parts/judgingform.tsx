import { type Fit, type Summary, SUMMARIES } from "../logic";
import { type CalibrationCtx } from "./context";

/** How a setting is judged: the fit, how its runs are summed up, and the replicates. */
export function JudgingForm({ c }: { c: CalibrationCtx }) {
  const { spec, set, reps, others, crossed } = c;
  return (
    <>
      <h4 class="cal-h4">How a setting is judged</h4>
      <div class="form-grid">
        <label for="cal-fit">Fit</label>
        <div>
          <select id="cal-fit" value={spec.fit ?? "distance"} onChange={(e) => set({ fit: (e.target as HTMLSelectElement).value as Fit })}>
            <option value="distance">Distance: root mean square of the scaled errors (0 is a perfect match)</option>
            <option value="index">Fit index: 1 − Σ|observed − simulated| / Σ observed per series, averaged (1 is a perfect fit)</option>
          </select>
        </div>
        <label for="cal-summary">A setting's runs, by</label>
        <div>
          <select id="cal-summary" value={spec.summary ?? "mean-values"} onChange={(e) => set({ summary: (e.target as HTMLSelectElement).value as Summary })}>
            {SUMMARIES.map((x) => <option value={x.value}>{x.label}</option>)}
          </select>
          <span class="muted small"> The median isn't moved by a few runs that never match.</span>
        </div>
        <label for="cal-replicates">Replicates</label>
        <div>
          <input id="cal-replicates" type="number" min={0} style="width: 70px" value={spec.replication?.replicates ?? 0}
            title="0 uses the experiment's own repetitions"
            onChange={(e) => {
              const n = Math.max(0, Math.floor(Number((e.target as HTMLInputElement).value) || 0));
              set({ replication: n === 0 ? null : { commonRandomNumbers: true, ...spec.replication, replicates: n } });
            }} />
          <span class="muted small"> runs of each setting, seeded by the calibration (0: the experiment's repetitions)</span>
          {spec.replication && <div>
            <label class="small"><input type="checkbox" checked={spec.replication.commonRandomNumbers}
              onChange={(e) => set({ replication: { ...spec.replication!, commonRandomNumbers: (e.target as HTMLInputElement).checked } })} />
              {" "}Same seeds for every setting (common random numbers)</label>
            <label class="small"><input type="checkbox" checked={!!spec.replication.adaptive}
              onChange={(e) => set({ replication: { ...spec.replication!, adaptive: (e.target as HTMLInputElement).checked ? { halfWidth: 0.1, maxReplicates: Math.max(10, spec.replication!.replicates * 4) } : null } })} />
              {" "}Add replicates where the fit is still uncertain</label>
            {spec.replication.adaptive && <span class="small">
              {" "}until the 95% interval of the distance is within ±
              <input type="number" min={0.0001} step={0.01} style="width: 80px" value={spec.replication.adaptive.halfWidth}
                onChange={(e) => set({ replication: { ...spec.replication!, adaptive: { ...spec.replication!.adaptive!, halfWidth: Number((e.target as HTMLInputElement).value) || 0.1 } } })} />
              {" "}or at most
              <input type="number" min={2} style="width: 70px" value={spec.replication.adaptive.maxReplicates}
                onChange={(e) => set({ replication: { ...spec.replication!, adaptive: { ...spec.replication!.adaptive!, maxReplicates: Math.max(2, Math.floor(Number((e.target as HTMLInputElement).value) || 2)) } } })} />
              {" "}runs
            </span>}
          </div>}
        </div>
        <label for="cal-holdout-seeds">Hold out seeds</label>
        <div>
          <input id="cal-holdout-seeds" type="text" class="mono" style="width: 160px" placeholder="none"
            value={(spec.holdoutSeeds ?? []).join(" ")}
            onInput={(e) => set({ holdoutSeeds: (e.target as HTMLInputElement).value.split(/[\s,]+/).filter(Boolean) })} />
          <span class="muted small"> values of the replicate or seed variable whose runs are left out of the fit and reported beside it</span>
        </div>
      </div>
      <p class="muted small">
        The value of each metric is compared, over the experiment's {reps} repetition{reps === 1 ? "" : "s"}
        {others.length > 0 && <> and the {crossed} combination{crossed === 1 ? "" : "s"} of its other swept variables ({others.map(([n]) => n).join(", ")}), each a condition</>}.
      </p>
    </>
  );
}
