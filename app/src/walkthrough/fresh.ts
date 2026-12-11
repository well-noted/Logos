// Two small readings for walkthrough checks that need no app state, so they can be tested alone:
// the tick count of a run that began after the step opened, and a monitor's number.

import { signal } from "@preact/signals";

/** Whether the model has been set up (ticks back at 0) since the current step opened, or was
 * already at 0 when it opened. A `ticks >= 100` check can then not be met by an earlier run. */
export const freshRun = signal(false);
let previous: number | null = null;

/** Fed every change of the tick counter: a counter that returns to 0 or goes down is a new setup. */
export function noteTicks(now: number | null) {
  if (now === 0 || (now !== null && previous !== null && now < previous)) freshRun.value = true;
  previous = now;
}

/** A step opens: only a setup from now on counts (or a counter that is at 0 already). */
export function armFreshRun(current: number | null) {
  freshRun.value = current === 0;
  previous = current;
}

/** The `ticks-since-setup` fact: the tick counter once a new run has begun, else "0"; null when
 * the model has no clock. */
export function ticksSinceSetup(ticks: number | null): string | null {
  if (ticks === null) return null;
  return freshRun.value ? String(ticks) : "0";
}

/** What a comparison reads of a control's text. A monitor's text is its label and its number
 * ("agents0"), so for `>`, `>=`, `<` and `<=` the number at the end is what is compared. */
export function readNumeric(op: string, now: string | null): string | null {
  if (now === null || !/^(>=|<=|>|<)$/.test(op)) return now;
  if (now.trim() !== "" && Number.isFinite(Number(now))) return now;
  return /-?\d+(\.\d+)?\s*$/.exec(now)?.[0].trim() ?? now;
}
