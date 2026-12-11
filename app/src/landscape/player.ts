// The 3D tab's player bar: which of the model's own Interface buttons
// it shows, the run's state in words, the time words for a step ("April 1935"), the year marks under the timeline, and how long to
// wait before reading the model again. Pure logic: runs under node's test runner. The bar itself is playerbar.tsx; it keeps no
// run state of its own: every press goes through the shared run path (`pressButton`, `stepModel`, `stopModel`, `setSpeed` in state.ts),
// the same calls the Interface tab and the flowchart's run bar make, so the three always show one run.

/** A button as the model's file has it (the fields of `model.widgets` the bar needs). */
export interface ButtonWidget {
  display?: string | null;
  data: { kind: string; source?: string; forever?: boolean; agentKind?: string; disableUntilTicks?: boolean };
}

/** One of the bar's buttons: the Interface widget's index, its name as the Interface shows it, and whether it waits for setup. */
export interface PlayerButton { index: number; name: string; waits: boolean }

export interface PlayerButtons {
  /** The button that makes a new world ("setup"). */
  setup: PlayerButton | null;
  /** The observer forever button that runs the model ("go"). */
  go: PlayerButton | null;
  /** A plain button that runs go's commands once ("go once"); null means the bar's go once is `stepModel` (the host runs go's commands once). */
  once: PlayerButton | null;
}

const first = (src: string) => src.trim().split(/\s+/)[0]?.toLowerCase() ?? "";
const nameOf = (w: ButtonWidget) => (w.display && w.display.trim()) || (w.data.source ?? "").trim().split("\n")[0] || "button";
const norm = (src: string) => src.trim().replace(/\s+/g, " ").toLowerCase();

/**
 * The model's own buttons the bar shows, from its Interface widgets. Only observer buttons: the host runs a forever button for turtles,
 * patches or links nowhere but the Interface. setup is the first plain observer button whose commands begin with `setup` (else none);
 * go is the first observer forever button; go once is a plain observer button with go's very commands (the Dust Bowl's "go once").
 */
export function runButtons(widgets: readonly ButtonWidget[]): PlayerButtons {
  const obs = widgets
    .map((w, index) => ({ w, index }))
    .filter(({ w }) => w.data.kind === "button" && (w.data.agentKind ?? "Observer") === "Observer" && (w.data.source ?? "").trim() !== "");
  const pb = ({ w, index }: { w: ButtonWidget; index: number }): PlayerButton => ({ index, name: nameOf(w), waits: !!w.data.disableUntilTicks });
  const setupW = obs.find(({ w }) => !w.data.forever && first(w.data.source ?? "").startsWith("setup"));
  const goW = obs.find(({ w }) => w.data.forever);
  const onceW = goW ? obs.find(({ w }) => !w.data.forever && norm(w.data.source ?? "") === norm(goW.w.data.source ?? "")) : undefined;
  return { setup: setupW ? pb(setupW) : null, go: goW ? pb(goW) : null, once: onceW ? pb(onceW) : null };
}

export type RunState = "unset" | "ready" | "running" | "paused" | "finished";

/**
 * Where the run is. `ticks` null is a world not set up (or a model that never calls reset-ticks); a run that ended because the model
 * executed `stop` (the host's reason "stopped") is finished; one the user paused, or that a "Pause when" condition or an error stopped,
 * is paused, since go would carry on.
 */
export function runState(p: { ticks: number | null; running: boolean; end: { reason: string | null } | null; setupDone: boolean }): RunState {
  if (p.running) return "running";
  if (p.ticks === null && !p.setupDone) return "unset";
  if ((p.ticks ?? 0) <= 0) return "ready";
  if (p.end?.reason === "stopped") return "finished";
  return "paused";
}

export function stateWords(s: RunState, setupName = "setup", goName = "go"): string {
  switch (s) {
    case "unset": return `Not set up yet: press ${setupName}`;
    case "ready": return `Ready: press ${goName}`;
    case "running": return "Running";
    case "paused": return "Paused";
    case "finished": return "Finished";
  }
}

const MONTHS = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/** A month from the model's words for it: a name ("April", "apr") or a number 1 to 12; null otherwise. */
export function monthNumber(text: string): number | null {
  const t = text.trim().replace(/^"|"$/g, "").toLowerCase();
  if (/^\d+$/.test(t)) { const n = Number(t); return n >= 1 && n <= 12 ? n : null; }
  const i = MONTHS.findIndex((m) => t.length >= 3 && m.startsWith(t));
  return i >= 0 ? i + 1 : null;
}

/** A shown setting the time comes from: its name and the model's text for it now. */
export interface ShownValue { name: string; text: string }

/** The calendar a model shows with its title, when it has one: a month and a year (the Dust Bowl's `month-name` and `year`). */
export function calendarOf(shown: readonly ShownValue[]): { month: number; year: number } | null {
  const mo = shown.find((s) => /^month(-name)?$/i.test(s.name) && monthNumber(s.text) !== null);
  const yr = shown.find((s) => /^year$/i.test(s.name) && /^-?\d+(\.0+)?$/.test(s.text.trim()));
  if (!mo || !yr) return null;
  return { month: monthNumber(mo.text)!, year: Math.round(Number(yr.text)) };
}

export function monthName(m: number): string {
  const n = MONTHS[(m - 1 + 12) % 12];
  return n.charAt(0).toUpperCase() + n.slice(1);
}

/** The words for one step on the timeline: "April 1935" for a model with a calendar, else "step 64". */
export function timeWords(cal: { month: number; year: number } | null, tick: number): string {
  return cal ? `${monthName(cal.month)} ${cal.year}` : `step ${tick}`;
}

/** What one step is called: "month" for a model with a calendar, else "step". */
export const unitWord = (cal: unknown) => (cal ? "month" : "step");

/**
 * The year marks under the timeline, from one step whose month and year are known: the step of each January from that year on,
 * up to `total` (each mark placed at the middle of its year). A model without a calendar has none.
 */
export function yearMarks(anchor: { tick: number; month: number; year: number } | null, total: number): { tick: number; label: string }[] {
  if (!anchor || total <= 0) return [];
  const out: { tick: number; label: string }[] = [];
  const jan0 = anchor.tick - (anchor.month - 1);
  for (let k = Math.floor(-jan0 / 12); ; k++) {
    const t = jan0 + k * 12;
    if (t > total) break;
    const mid = t + 6;
    if (mid >= 0 && mid <= total) out.push({ tick: mid, label: String(anchor.year + k) });
    if (out.length > 60) break;
  }
  // Too many to read: keep every other, or every fifth.
  if (out.length > 24) return out.filter((_, i) => i % 5 === 0);
  if (out.length > 12) return out.filter((_, i) => i % 2 === 0);
  return out;
}

/** The line over the timeline: "Showing April 1935, month 64 of 120", plus where the run got to when looking back. */
export function showingLine(p: { shown: string; tick: number; total: number | null; unit: string; newest: string | null }): string {
  const of = p.total ? ` of ${p.total}` : "";
  // A step named by its number already ("tick 200") is not counted twice.
  const step = new RegExp(`(^|\\D)${p.tick}(\\D|$)`).test(p.shown) ? of : `, ${p.unit} ${p.tick}${of}`;
  return `Showing ${p.shown}${step}${p.newest ? ` · the run reached ${p.newest}` : ""}`;
}

/** The card at the end of a run. */
export function endCardText(p: { when: string; kept: string | null; setupName: string }): string {
  if (p.kept) return `The run finished at ${p.when}. It is kept with the model as "${p.kept}".`;
  return `The run finished at ${p.when}. It stays on screen until you press ${p.setupName}. To keep it with the model for later, press Keep this run.`;
}

export function speedWord(v: number): string {
  return v >= 100 ? "full speed" : v === 50 ? "normal" : v > 50 ? "faster" : "slower";
}

/**
 * The sampling throttle: reading the grids pauses the engine, so after a read that took `costMs` the 3D tab
 * waits three times as long before the next one. The engine then spends at most about a quarter of its time answering the 3D tab, and
 * the picture always shows the newest finished read. Reads under 4 ms (a small world) are not held back.
 */
export function sampleWait(costMs: number): number {
  return costMs < 4 ? 0 : Math.min(2000, 3 * costMs);
}
