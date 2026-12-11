// Opening the Equation in code tab. The Module Library's "Use in my code…" button and the hub call
// `openEquation`; the tab picks up the equation they name.

import { signal } from "@preact/signals";
import { openDoc } from "../state";

/** The equation a caller asked for, until the tab has selected it. */
export const requestedEquation = signal<string | null>(null);

/** Opens the Equation in code tab, with `equation` (a catalog id such as "slope") chosen when it is given. */
export function openEquation(opts: { equation?: string } = {}): void {
  requestedEquation.value = opts.equation ?? null;
  openDoc({ id: "equation", kind: "equation" });
}
