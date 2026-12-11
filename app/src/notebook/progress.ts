// What a notebook says while its cells run, and where an inserted analysis goes.

/** A notebook's run in progress: the cell running, its place in Run all, whether the kernel
 *  had to be started for it, and when it began. */
export interface RunProgress {
  index: number;
  step?: number;
  of?: number;
  starting: boolean;
  since: number;
}

/** The kernel's status beside its name: "Starting Python...", "Running cell 3 of 11, 12 s". */
export function progressText(p: RunProgress | null, kernel: "python" | "r", now: number = Date.now()): string {
  if (!p) return "Idle";
  const secs = Math.max(0, Math.floor((now - p.since) / 1000));
  const took = secs >= 3 ? `, ${secs} s` : "";
  if (p.starting) {
    const lang = kernel === "r" ? "R" : "Python";
    return `Starting ${lang}${p.of ? ` for cell ${p.step} of ${p.of}` : ""}… (the first run can take a minute)${took}`;
  }
  return p.of ? `Running cell ${p.step} of ${p.of}${took}` : `Running cell ${p.index + 1}${took}`;
}

/** Where an analysis picked in the notebook goes: below the cell the researcher selected, at
 *  the end when they haven't chosen one, and never above the cell that loads the results. */
export function insertIndex(count: number, selected: number, chosen: boolean, dataAt: number): number {
  let at = count === 0 || !chosen ? count : Math.min(count, selected + 1);
  if (dataAt >= 0) at = Math.max(at, dataAt + 1);
  return at;
}
