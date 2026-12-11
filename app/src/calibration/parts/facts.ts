import { type Spec, costOf, dimsOf, profileSpec } from "../logic";
import { type S5 } from "./context";

/** Worked out each time the section is drawn: the result shown, whether a calibration is running, and what a profile would cost. */
export function calibrationFacts(c: Pick<S5, "spec" | "running" | "runningSpec" | "shown" | "reps" | "crossed">) {
  const { spec, running, runningSpec, shown, reps, crossed } = c;
  const view = running?.result ? { result: running.result, spec: runningSpec ?? spec, folder: running.folder } : shown;

  const active = running?.state === "running";

  const checkCost = (s: Spec) => costOf(profileSpec(s, []).method, dimsOf(s), reps, crossed).runs;
  return { view, active, checkCost };
}
