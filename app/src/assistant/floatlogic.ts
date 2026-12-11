// The floating assistant's words: the line saying what it is doing as a tool runs, from the
// host's step events, and the models Ctrl+Alt+M moves through. Kept free of the page so the tests
// can run it.

import { $t, type Key } from "../i18n";

/** "Reading abandon-land", "Changing the code", "Running the experiment": a tool's capability
 * (`model.set_procedure`) and what it works on, as a short line. */
export function describeStep(capability: string, target?: string | null): string {
  const [area, action = ""] = capability.split(".");
  const verb = /^(set|replace|apply|rename|generate|fill|build|concept|derive|toml|nls|import|duplicate)/.test(action) ? "changing"
    : /^(add)/.test(action) ? (target?.trim() ? "adding" : "adding_to")
    : /^(delete|remove)/.test(action) ? (target?.trim() ? "removing" : "removing_from")
    : /^(move)/.test(action) ? "moving"
    : /^(run|try_run|start|calibrate|tournament|restart)/.test(action) ? "running"
    : /^(stop)/.test(action) ? "stopping"
    : /^(export)/.test(action) ? "exporting"
    : "reading";
  const thing = THINGS[`${area}.${action}`] ?? THINGS[area];
  const what = target?.trim() || (thing ? $t(`floatlogic.thing.${thing}` as Key) : area.replace(/_/g, " "));
  return $t(`floatlogic.step.${verb}` as Key, { what });
}

const THINGS: Record<string, string> = {
  model: "the_model",
  "model.code": "the_code",
  "model.set_code": "the_code",
  "model.replace_in_code": "the_code",
  "model.widgets": "the_widgets",
  "model.add_widget": "the_interface",
  "model.delete_widget": "the_interface",
  "model.set_widget_attribute": "a_widget",
  "model.info": "the_info_tab",
  "model.set_info": "the_info_tab",
  "model.outline": "the_model_s_outline",
  "model.diagnostics": "the_model_s_problems",
  "model.try_run": "the_model",
  experiment: "the_experiment",
  "experiment.results": "the_results",
  "model.experiments": "the_experiments",
  data: "the_data",
  notebook: "the_notebook",
  flow: "the_flowchart",
  behavior: "the_agent_behavior",
  project: "the_project",
  secrets: "the_secrets",
  widget: "the_widgets",
  noise_color: "the_noise_color_library",
  "noise_color.apply": "the_model",
  fire_spread: "the_fire_spread_library",
  "fire_spread.apply": "the_model",
  quantwealth: "the_quantwealth_library",
  "quantwealth.apply": "the_model",
  economics: "the_economics_library",
  "economics.apply": "the_model",
  memetics: "the_memetics_library",
  "memetics.apply": "the_model",
  resilience_indicators: "the_resilience_indicators_library",
  "resilience_indicators.apply": "the_model",
  analysis: "the_analysis",
};

export interface ModelChoice { provider: string; model: string }

/** The models Ctrl+Alt+M moves through: the one in use first, then each configured provider's
 * model and the ones used before (newest first), each once. Empty names are left out. */
export function modelChoices(current: ModelChoice | null, configured: { kind: string; model?: string | null }[], used: ModelChoice[] = []): ModelChoice[] {
  const out: ModelChoice[] = [];
  const add = (c: ModelChoice | null | undefined) => {
    if (!c || !c.model?.trim()) return;
    const m = { provider: c.provider, model: c.model.trim() };
    if (!out.some((x) => x.provider === m.provider && x.model === m.model)) out.push(m);
  };
  add(current);
  for (const p of configured) add({ provider: p.kind, model: p.model ?? "" });
  for (const u of used) add(u);
  return out;
}

/** The choice `steps` places after `from` (wrapping round), for Ctrl+Alt+M pressed again. */
export function stepChoice(n: number, from: number, steps: number): number {
  if (n <= 0) return 0;
  return (((from + steps) % n) + n) % n;
}

/** Models used before, newest first, at most `max`, from the setting's stored value. */
export function readUsed(stored: unknown, max = 8): ModelChoice[] {
  if (!Array.isArray(stored)) return [];
  return stored.filter((x): x is ModelChoice => !!x && typeof x.provider === "string" && typeof x.model === "string").slice(0, max);
}

export function noteUsed(used: ModelChoice[], c: ModelChoice, max = 8): ModelChoice[] {
  return [c, ...used.filter((u) => !(u.provider === c.provider && u.model === c.model))].slice(0, max);
}
