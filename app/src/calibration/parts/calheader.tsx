import { type CalibrationCtx } from "./context";

/** The section's title and what it is for. */
export function CalHeader({ c }: { c: CalibrationCtx }) {
  const { prefix } = c;
  return (
    <>
      <h3>Calibration</h3>
      <p class="muted">
        Finds parameter values that make the metrics match values you observed, in waves of runs chosen from the results so far.
        Every wave is kept in <span class="mono">results/{prefix}…</span>.
      </p>
    </>
  );
}
