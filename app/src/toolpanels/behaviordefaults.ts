// What the Agent behavior panel starts from, and what its one Apply does. No DOM, for
// app/tests.

/** The variables a breed has in the model's code: its own (`sheep-own [ ... ]`) and every turtle's
 *  (`turtles-own [ ... ]`), in the order written. Comments are ignored. */
export function breedVariables(code: string, breed: string): string[] {
  const plain = code.split("\n").map((l) => l.replace(/;.*$/, "")).join("\n");
  const out: string[] = [];
  const re = /([A-Za-z0-9_?-]+)-own\s*\[([^\]]*)\]/g;
  for (const m of plain.matchAll(re)) {
    const owner = m[1].toLowerCase();
    if (owner !== breed.toLowerCase() && !(owner === "turtles" && breed.toLowerCase() !== "patches" && breed.toLowerCase() !== "links")) continue;
    for (const v of m[2].split(/\s+/).filter(Boolean)) if (!out.includes(v)) out.push(v);
  }
  return out;
}

/** Variable names that usually hold what an agent gained, best first. */
const PAYOFF_NAMES = ["payoff", "reward", "profit", "income", "wealth", "fitness", "utility", "score", "energy", "resources", "food", "gain"];

/** The breed's variable that suits as a first payoff reporter, or null when none looks like one. */
export function suggestPayoff(vars: string[]): string | null {
  for (const n of PAYOFF_NAMES) {
    const hit = vars.find((v) => v.toLowerCase() === n);
    if (hit) return hit;
  }
  for (const n of PAYOFF_NAMES) {
    const hit = vars.find((v) => v.toLowerCase().includes(n));
    if (hit) return hit;
  }
  return null;
}

export interface WiringState { initIn: string[]; decideIn: string[]; observeIn: string[]; hasSetup: boolean; hasGo: boolean }
export type Place = "init" | "decide" | "observe";

/** The calls Apply adds in the same step: those not in the model yet, where the procedure exists.
 *  The payoff call waits for a payoff (a payoff of 0 has nothing to learn from). `skipped` says
 *  what was left out and why. */
export function wiringPlan(w: WiringState, payoff: string): { places: Place[]; skipped: string[] } {
  const places: Place[] = [];
  const skipped: string[] = [];
  if (w.initIn.length === 0) { if (w.hasSetup) places.push("init"); else skipped.push("the call in setup (the model has no setup procedure)"); }
  if (w.decideIn.length === 0) { if (w.hasGo) places.push("decide"); else skipped.push("the call in go (the model has no go procedure)"); }
  if (w.observeIn.length === 0) {
    if (payoff.trim() === "0" || payoff.trim() === "") skipped.push("the step that tells the rule what each action earned. A payoff is the number an agent gets for its action each tick; type one in the Payoff box on this page (for example a variable of the agents), then press Apply again");
    else if (w.hasGo) places.push("observe");
  }
  return { places, skipped };
}

/** In plain words what an Apply did: the files, the include, the variables and sliders, and the calls it added (and where). */
export function applySummary(label: string, breed: string, added: Place[]): string {
  const where = (p: Place) => (p === "init" ? "setup" : "go");
  const calls = added.length ? ` and added ${added.length === 1 ? "a call" : `${added.length} calls`} in ${[...new Set(added.map(where))].join(" and ")}` : "";
  return `${label} now runs for ${breed}: wrote behavior.nls and behavior.toml, included them in the code, added the breed's variables and the sliders${calls}.`;
}

/** The note after an Apply that worked: the wiring it could not add, and whether other code edits went with it. */
export function applyNote(notes: string[], otherEdits: boolean, summary: string | null = null): string | null {
  const parts = summary ? [summary, ...notes] : [...notes];
  if (otherEdits) parts.push("Your other edits on the Code tab were applied with it.");
  return parts.length ? `Applied. ${parts.join(" ")}` : null;
}
