// Meters: a progress bar for the Build step (and a fetch in progress), and the quiet track of a score that is not computed yet.

import "./datastep.css";

/**
 * A progress bar: `value` of `max` (megabytes, years, files). With no `max` it is indeterminate (a pause the server asked
 * for). `text` is said aloud as well as shown: "20.3 of 32.7 MB".
 */
export function ProgressMeter(p: { label: string; value?: number; max?: number; text?: string }) {
  const known = p.max !== undefined && p.value !== undefined && p.max > 0;
  const pct = known ? Math.max(0, Math.min(100, ((p.value as number) / (p.max as number)) * 100)) : 0;
  return (
    <div
      class={`ds-progress ${known ? "" : "indet"}`}
      role="progressbar"
      aria-label={p.label}
      aria-valuemin={0}
      aria-valuemax={known ? p.max : undefined}
      aria-valuenow={known ? p.value : undefined}
      aria-valuetext={p.text}
    >
      <i style={known ? { width: `${pct.toFixed(1)}%` } : undefined} />
    </div>
  );
}

/** One of the layer card's precision rows (Where, When, Meaning): an empty track: the score is not computed. */
export function PrecisionMeter(p: { label: string; caption: string }) {
  return (
    <div class="ds-meter-row">
      <span>{p.label}</span>
      <span class="track" aria-hidden="true"><i style={{ width: "0%" }} /></span>
      <span class="muted" style={{ fontSize: "11px" }}>{p.caption}</span>
    </div>
  );
}
