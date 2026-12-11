// A sweep's time left, from the steps the runs have made: a run that
// is slow shows in the estimate while it runs, not only once it ends.

export interface EstimateRun {
  status: string;
  steps: number;
  /** Seconds so far, counted on to now for a run in progress. */
  seconds: number;
}

export interface Estimate {
  /** Seconds left, or NaN when nothing says yet. */
  seconds: number;
  /** The runs have no step limit, so a run in progress may take longer than this. */
  atLeast: boolean;
  /** A run in progress, its steps not known, has taken longer than the finished runs did, so
   * there is no saying how long it has left. */
  overdue?: boolean;
}

/** Seconds left for `runs` on `workers` workers, each run stopping at `timeLimit` steps (0 when
 * a stop condition or nothing ends it). */
export function estimateLeft(runs: EstimateRun[], workers: number, timeLimit: number): Estimate {
  const finished = runs.filter((r) => (r.status === "done" || r.status === "failed") && r.seconds > 0);
  const running = runs.filter((r) => r.status === "running");
  const waiting = runs.filter((r) => r.status === "waiting").length;
  const average = finished.length ? finished.reduce((s, r) => s + r.seconds, 0) / finished.length : NaN;
  // Each run in progress: its own pace over the steps it still has to make.
  const left = running.map((r) => {
    if (timeLimit > 0 && r.steps > 0) return (Math.max(0, timeLimit - r.steps) * r.seconds) / r.steps;
    return Number.isFinite(average) && r.seconds <= average ? average - r.seconds : NaN;
  });
  if (running.some((r, i) => !Number.isFinite(left[i]) && Number.isFinite(average))) {
    return { seconds: NaN, atLeast: timeLimit <= 0, overdue: true };
  }
  // A run not started yet takes what finished runs took, or, before any has, what the runs in
  // progress will have taken.
  const projected = running.map((r, i) => r.seconds + left[i]).filter(Number.isFinite);
  const perRun = Number.isFinite(average) ? average
    : projected.length ? projected.reduce((s, x) => s + x, 0) / projected.length : NaN;
  if (left.some((x) => !Number.isFinite(x)) || (waiting > 0 && !Number.isFinite(perRun))) {
    return { seconds: NaN, atLeast: timeLimit <= 0 };
  }
  const work = left.reduce((s, x) => s + x, 0) + waiting * perRun;
  const slowest = left.length ? Math.max(...left) : 0;
  return { seconds: Math.max(slowest, work / Math.max(1, workers)), atLeast: timeLimit <= 0 };
}

/** Seconds since a run in progress last reported, added to what it reported, so its time keeps
 * moving during a long step. `seen` keeps each run's last report and when it came. */
export function liveSeconds(
  run: number, reported: number, now: number,
  seen: Map<number, { reported: number; at: number }>,
): number {
  const was = seen.get(run);
  if (!was || was.reported !== reported) {
    seen.set(run, { reported, at: now });
    return reported;
  }
  return reported + (now - was.at) / 1000;
}

/** Whether to offer Stop now: the sweep is stopping and no run in progress has made a step for
 * `wait` seconds. */
export function offerStopNow(stoppingSince: number | null, lastStepAt: number, now: number, wait = 10): boolean {
  if (stoppingSince == null) return false;
  return now - Math.max(stoppingSince, lastStepAt) >= wait * 1000;
}
