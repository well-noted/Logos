// Experiments: the Experiments panel, the experiment document with
// BehaviorSpace's settings and the Logos-only settings, the run dashboard, and results.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { signal } from "@preact/signals";
import { Icon } from "../icons";
import { AnalysisPicker, type AnalysisContextView, type Recommendation, bindingSummary, loadCatalog, titleOf } from "../notebook/analysis";
import { CalibrationSection } from "../calibration/section";
import { CompareSection } from "./compare";
import { errorText } from "../ipc";
import { ask, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { confirmDialog } from "../shell/dialog";
import { addActivity, closeDoc, closeGuards, dirty, docs, ensureWritable, findings, instructorMode, model, observePart, openDoc, openPart, project, rememberOpenWork, saveModel, showToast } from "../state";
import { type NetLogoOffer, offerText, runsOnText } from "../engine/enginelabel";
import { GetNetLogo } from "../engine/getnetlogo";
import { type WidgetEdit, applyResult, canRedo, canUndo, undoInterface } from "../interface/editor";
import { type Literal, joinLiterals, literalChoices, sameLiteral, splitLiterals, steppedCount, toggleLiteral } from "./bspace";
import { gabmOn } from "../settings/aisettings";
import { modelUsesLlm } from "../shell/panels";
import { type ChartPlan, chartNote, colorIndex, defaultColorBy, niceTicks, planChart } from "./quickchart";
import { type InputCheck, InputChecksNote } from "../project/data";
import { type Next, finalsByCombination, isReplicate, oatOrGrid, planNext, replicatesNeeded } from "./nextstep";
import { AssignmentPanel, More, NotesSection, inAssignment, PartRunTools, PresetNote, PresetsList, SummaryView, askUnlock, presetLock, presetRange, useStudentView } from "../classroom/tab";
import { partRunStarted } from "./replay";
import { NO_NOTES, type Notes, type OneFactor, monitorsOf, resultsReadyText } from "../classroom/logic";

const sameCode = (a: string, b: string) => a.replace(/\s+/g, " ").trim() === b.replace(/\s+/g, " ").trim();
import { estimateLeft, liveSeconds, offerStopNow } from "./sweepestimate";
import { $t } from "../i18n";

interface LlmSettings {
  record: boolean; cache: boolean; maxTokens?: number | null; maxCost?: number | null;
  callsPerMinute: Record<string, number>;
}
export type DesignMethod = "factorial" | "latin-hypercube" | "sobol" | "morris";
export interface VariableRange { name: string; min: number; max: number }
export interface DesignSettings {
  method: DesignMethod; samples: number; seed: number; secondOrder: boolean; levels: number;
  ranges: VariableRange[]; table: number[][];
}
const DEFAULT_DESIGN: DesignSettings = {
  method: "factorial", samples: 16, seed: 42, secondOrder: true, levels: 4, ranges: [], table: [],
};
export interface AnalysisItem {
  discipline?: string;
  kind: string;
  metric?: string;
  parameter?: string | null;
  bindings?: Record<string, string>;
  metrics?: string[];
}
export interface AnalysisSlotDescriptor {
  name: string;
  label: string;
  kind: string;
  required: boolean;
  defaultValue?: string | null;
}
export interface AnalysisTemplateDescriptor {
  discipline: string;
  kind: string;
  title: string;
  purpose: string;
  slots: AnalysisSlotDescriptor[];
  acceptsMetricsList: boolean;
}
export interface AnalysisCatalogOutput {
  disciplines: string[];
  templates: AnalysisTemplateDescriptor[];
}
export interface AnalysisConfig { sourceFormat: string; items: AnalysisItem[] }
const DEFAULT_ANALYSIS: AnalysisConfig = { sourceFormat: "parquet", items: [] };
interface LogosSettings {
  workers: number; updatePlots: boolean; outputs: string[]; llm?: LlmSettings;
  design?: DesignSettings; analysis?: AnalysisConfig;
  /** Choosers and switches marked as structural: variants of how the model is built. */
  structural?: string[];
  /** Leave out the runs that only repeat others because a swept value has no effect there. */
  skipIneffective?: boolean;
  /** The hypothesis, reasoning and answers written for the experiment. */
  notes?: Notes;
  /** The instructor's preset the experiment was made from. */
  preset?: string | null;
  /** In an experiment made from a part where the student chooses, the setting they chose. */
  chosen?: string | null;
  /** The preset's locked settings unlocked with "Enable anyway", and when. */
  unlocked?: { name: string; at: string }[];
}
/** A swept variable with no effect under some settings of the others (from the code). */
interface Ineffective { variable: string; when: [string, string][]; code: string[]; repeats: number[] }
const NO_LLM: LlmSettings = { record: false, cache: false, maxTokens: null, maxCost: null, callsPerMinute: {} };
interface ExperimentView {
  name: string; repetitions: number; sequentialRunOrder: boolean; runMetricsEveryStep: boolean;
  setup: string; go: string; timeLimit: number; exitCondition: string; metrics: string[];
  variables: [string, string[]][]; runCount: number; settings: LogosSettings;
  parts: string[]; valueSets: ValueSet[]; ineffective?: Ineffective[];
}
interface RunRow {
  run: number; settings: [string, string][]; status: string; steps: number; seconds: number; worker?: number | null; errors: string[];
  llmCalls?: number | null; llmTokens?: number | null; llmCost?: number | null;
}
interface StudyView {
  id: number; name: string; outDir: string; state: string;
  /** The model the runs are of, and the steps each stops at (0: no limit). */
  model?: string; timeLimit?: number;
  /** Stop now was asked for: the runs in progress were abandoned. */
  stoppedNow?: boolean; total: number; done: number; failed: number;
  workers: number; elapsed: number; runs: RunRow[]; error?: string | null; parquet?: string | null; resumed: number;
  llm?: string | null; replayResult?: string | null; engine?: string; engineNote?: string | null;
  /** A run on the native engine stopped where NetLogo would not. */
  netlogoOffer?: NetLogoOffer | null;
  /** Parallel mode and the GPU on the native engine: how each runs, then what each did. */
  engineLog?: string[];
  /** Whether measuring changes a run, checked before the runs. */
  measuring?: { outcome: string } | null;
  measuringSentence?: string | null;
}
interface PastRun { dir: string; experiment: string; created: string; runCount: number; saved: number; complete: boolean }

export const experiments = signal<ExperimentView[] | null>(null);
export const past = signal<PastRun[]>([]);
/** Runs started in this session, by id: (experiment name, latest view). */
export const studies = signal<Record<number, StudyView>>({});

let listening = false;
function listenStudies() {
  guardClose();
  if (listening) return;
  listening = true;
  listen<{ id: number }>("study", async (e) => {
    try {
      const v = await invoke<StudyView>("study_status", { id: e.payload.id });
      const before = studies.value[v.id]?.state;
      studies.value = { ...studies.value, [v.id]: v };
      if (before && ["starting", "running", "stopping"].includes(before) && v.state === "finished") showToast(resultsReadyText(v.name || $t("experiments.the_sweep"), v.total, v.failed));
      if (v.state === "finished" || v.state === "stopped" || v.state === "failed") refreshExperiments();
    } catch { /* gone */ }
  });
}

const samePath = (a: string, b: string) => a.replace(/\\/g, "/").toLowerCase() === b.replace(/\\/g, "/").toLowerCase();
/** A model's name from its path: the file name without `.nlogox`. */
const modelName = (path: string) => (path.split(/[\\/]/).pop() ?? path).replace(/\.nlogox?(3d)?$/i, "");

/** The sweeps still going on `path`'s model. */
export function sweepsOn(path: string): StudyView[] {
  return Object.values(studies.value).filter((s) => ["starting", "running", "stopping"].includes(s.state) && (!s.model || samePath(s.model, path)));
}

// Closing a model with a sweep going asks first: the sweep goes on unless it is stopped.
// Not done at load: an import cycle with state.ts forbids it.
let guarded = false;
function guardClose() {
  if (guarded) return;
  guarded = true;
  closeGuards.push(closeWithSweeps);
}
async function closeWithSweeps(path: string): Promise<boolean> {
  const going = sweepsOn(path);
  if (!going.length) return true;
  const s = going[0];
  const r = await confirmDialog({
    title: "A sweep is running",
    message: `${going.length === 1 ? `"${s.name}" is still running` : `${going.length} sweeps are still running`} on this model (${s.done} of ${s.total} runs done).`,
    choices: [
      { value: "keep", label: "Keep it running", note: "Its run page stays in the Experiments panel." },
      { value: "stop", label: "Stop it", note: "The runs in progress stop after their step; the finished runs are kept." },
    ],
    okLabel: "Close the model", cancelLabel: "Keep the model open",
  });
  if (!r.ok) return false;
  if (r.choice === "stop") for (const g of going) await invoke("study_stop", { id: g.id }).catch(() => {});
  return true;
}

export async function refreshExperiments() {
  const m = model.value;
  if (!m) return;
  try {
    experiments.value = await invoke<ExperimentView[]>("experiments_list", { id: m.id });
    past.value = await invoke<PastRun[]>("results_past", { id: m.id });
  } catch (e) {
    experiments.value = [];
    showToast(`Experiments: ${errorText(e)}`);
  }
}

export function ResultsPanel() {
  const m = model.value;
  useEffect(() => { listenStudies(); refreshExperiments(); }, [m?.id]);
  if (!m) return <p class="empty-note">{$t("experiments.open_a_model_to_see_its")}</p>;
  if (past.value.length === 0) return <p class="empty-note">No results yet. Run an experiment from the Experiments panel; its results go in the results folder next to the model.</p>;
  return (
    <ul class="tree" aria-label={$t("experiments.results_folders")}>
      {past.value.map((p) => (
        <li><button title={p.dir} onClick={() => openDoc({ id: `res-${p.dir}`, kind: "dashboard", runId: -1, name: p.experiment, dir: p.dir })}>
          <span class="kind">{p.complete ? "done" : `${p.saved}/${p.runCount}`}</span>
          <span>{p.experiment}</span>
          <span class="detail">{p.created.slice(0, 16).replace("T", " ")}</span>
        </button></li>
      ))}
    </ul>
  );
}

export function ExperimentsPanel() {
  const m = model.value;
  useEffect(() => { listenStudies(); refreshExperiments(); }, [m?.id]);
  if (!m) return <p class="empty-note">{$t("experiments.open_a_model_to_see_its_2")}</p>;
  const list = experiments.value;
  const running = Object.values(studies.value).filter((s) => ["starting", "running", "stopping"].includes(s.state));
  // A student's assignment shows its card and the results; the model's own experiments, new
  // sweeps and the presets are an instructor's.
  const student = inAssignment() && !instructorMode.value;
  return (
    <div>
      <AssignmentPanel />
      {m.readOnly && !student && (
        <div class="empty-note" role="note" data-tour="experiments.read-only">
          {m.name} is in a read-only folder (NetLogo's Models Library), so experiments can't be saved in it or beside it.{" "}
          <button class="link-btn" onClick={() => void ensureWritable("work with its experiments")}>{$t("experiments.save_a_copy")}</button>
        </div>
      )}
      {running.length > 0 && (
        <>
          <div class="panel-head" style="padding: 4px 6px 0"><span>{$t("experiments.running")}</span></div>
          <ul class="tree">
            {running.map((s) => {
              const other = s.model && !samePath(s.model, m.path) ? modelName(s.model) : null;
              return (
                <li><button title={other ? `A sweep of ${other}, still running` : undefined}
                  onClick={() => openDoc({ id: `dash-${s.id}`, kind: "dashboard", runId: s.id, name: s.name })}>
                  <span class="kind">{s.done}/{s.total}</span><span>{s.name}</span>
                  {other && <span class="detail">{other}</span>}
                </button></li>
              );
            })}
          </ul>
        </>
      )}
      {!student && <>
      <div class="actions" style="padding: 6px 6px 0; gap: 4px">
        <button class="btn small" title={$t("experiments.vary_one_slider_over_a_few")}
          data-tour="experiments.new-sweep"
          onClick={() => openDoc({ id: `sweep-${Date.now()}`, kind: "sweep" })}>{$t("experiments.new_sweep")}</button>
        {instructorMode.value && <button class="btn small" title={$t("experiments.set_up_an_experiment_for_students")}
          data-tour="experiments.new-preset"
          onClick={() => openDoc({ id: `preset-new-${Date.now()}`, kind: "preset" })}>{$t("experiments.new_preset")}</button>}
      </div>
      <div class="panel-head" style="padding: 4px 6px 0"><span>{$t("experiments.in_the_model")}</span></div>
      {list === null ? <p class="empty-note">{$t("experiments.reading")}</p> : list.length === 0
        ? <p class="empty-note">{$t("experiments.this_model_has_no_behaviorspace_experiments")}</p>
        : (
          <ul class="tree" aria-label={$t("experiments.experiments")} data-tour="experiments.list">
            {list.map((e) => (
              <li><button onClick={() => openDoc({ id: `exp-${e.name}`, kind: "experiment", name: e.name })}>
                <span class="kind">{$t("experiments.runcount_runs", { runCount: e.runCount })}</span><span>{e.name}</span>
              </button></li>
            ))}
          </ul>
        )}
      </>}
      {past.value.length > 0 && (
        <>
          <div class="panel-head" style="padding: 8px 6px 0"><span>{$t("experiments.results")}</span></div>
          <ul class="tree" aria-label={$t("experiments.results_folders")}>
            {past.value.map((p) => (
              <li><button title={p.dir} onClick={() => openDoc({ id: `res-${p.dir}`, kind: "dashboard", runId: -1, name: p.experiment, dir: p.dir })}>
                <span class="kind">{p.complete ? "done" : `${p.saved}/${p.runCount}`}</span>
                <span>{p.experiment}</span>
                <span class="detail">{p.created.slice(0, 16).replace("T", " ")}</span>
              </button></li>
            ))}
          </ul>
        </>
      )}
      {!student && <PresetsList />}
    </div>
  );
}

// ---- the experiment document -------------------------------------------------

type ValueSet =
  | { kind: "enumerated"; variable: string; values: string[] }
  | { kind: "stepped"; variable: string; first: string; step: string; last: string };

type ExperimentOp =
  | { op: "attr"; name: string; attr: string; value: string }
  | { op: "text"; name: string; part: string; text: string }
  | { op: "timeLimit"; name: string; steps: number }
  | { op: "metrics"; name: string; metrics: string[] }
  | { op: "values"; name: string; variable: string; values: string[] }
  | { op: "stepped"; name: string; variable: string; first: string; step: string; last: string }
  | { op: "removeVariable"; name: string; variable: string }
  | { op: "duplicate"; name: string; newName: string }
  | { op: "delete"; name: string }
  | { op: "create"; spec: OneFactor };

/** Adds metrics to an experiment's list, keeping the ones it has. */
export async function addExperimentMetrics(name: string, add: string[]): Promise<boolean> {
  const e = experiments.value?.find((x) => x.name === name);
  if (!e) return false;
  const next = [...e.metrics, ...add.filter((a) => !e.metrics.includes(a))];
  if (next.length === e.metrics.length) return true;
  return editExperiment({ op: "metrics", name, metrics: next }, `Added ${add.join(", ")} to the metrics of ${name}`);
}

export async function editExperiment(op: ExperimentOp, what: string): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  try {
    applyResult(await invoke<WidgetEdit>("experiment_edit", { id: m.id, op }));
    addActivity(what);
    await refreshExperiments();
    return true;
  } catch (e) {
    showToast(`Can't change the experiment: ${errorText(e)}`);
    return false;
  }
}

/** A text field that commits when it loses focus or on Enter (Ctrl+Enter in a text area). */
function Field({ id, value, onCommit, area, mono = true, width, disabled, label }: {
  id: string; value: string; onCommit: (v: string) => void; area?: boolean; mono?: boolean; width?: string;
  disabled?: boolean; label?: string;
}) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  const commit = () => { if (v !== value) onCommit(v); };
  const cls = mono ? "mono" : undefined;
  return area
    ? <textarea id={id} class={cls} rows={Math.min(8, Math.max(2, v.split("\n").length))} value={v} disabled={disabled} aria-label={label}
        onInput={(e) => setV((e.target as HTMLTextAreaElement).value)} onBlur={commit}
        onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) commit(); }} />
    : <input id={id} type="text" class={cls} style={width ? `width: ${width}` : undefined} value={v} disabled={disabled} aria-label={label}
        onInput={(e) => setV((e.target as HTMLInputElement).value)} onBlur={commit}
        onKeyDown={(e) => { if (e.key === "Enter") commit(); }} />;
}

/** The values of the chooser or switch that sets `variable`, or null when no such widget does. */
function choicesOf(variable: string): { kind: string; choices: Literal[] } | null {
  const w = (model.value?.widgets ?? []).find((x) => "variable" in x.data && x.data.variable.toLowerCase() === variable.trim().toLowerCase());
  const choices = w ? literalChoices(w.data) : null;
  return w && choices ? { kind: w.data.kind, choices } : null;
}

/** A chooser's or switch's values as checkboxes; values typed that the widget doesn't have are
 * listed too, to uncheck. */
function ChoiceValues({ variable, kind, choices, values, onChange }: {
  variable: string; kind: string; choices: Literal[]; values: string[]; onChange: (v: string[]) => void;
}) {
  const extra = values.filter((v) => !choices.some((c) => sameLiteral(v, c.code)));
  return (
    <div class="choice-values" role="group" aria-label={`Values of ${variable}`}>
      {choices.map((c) => (
        <label><input type="checkbox" checked={values.some((v) => sameLiteral(v, c.code))}
          onChange={(e) => onChange(toggleLiteral(values, choices, c.code, (e.target as HTMLInputElement).checked))} /> {c.label}</label>
      ))}
      {extra.map((v) => (
        <label title={`Not one of the ${kind}'s values`}><input type="checkbox" checked onChange={() => onChange(values.filter((x) => x !== v))} />
          <span class="mono">{v}</span> <span class="muted">{$t("experiments.not_in_the_kind", { kind: kind })}</span></label>
      ))}
    </div>
  );
}

/** How many values a variable takes in an experiment (null: a stepped range that doesn't parse). */
function valueCount(vs: ValueSet): number | null {
  return vs.kind === "enumerated" ? vs.values.length : steppedCount(vs.first, vs.step, vs.last);
}

/** The one value of a held setting, as the summary line shows it. */
function heldValue(vs: ValueSet): string {
  return vs.kind === "enumerated" ? vs.values[0] ?? "" : String(vs.first);
}

function VariableRow({ exp, vs, structural, onStructural, lock, unlocked, outsideRange, student }: {
  exp: string; vs: ValueSet; structural?: boolean; onStructural?: (on: boolean) => void;
  /** A student's part: no structural mark and no Remove. */
  student?: boolean;
  /** Why the variable is locked: a preset holds it at a value. */
  lock?: string | null;
  /** When the person unlocked it, if they did. */
  unlocked?: string | null;
  /** The values a preset's allowed range leaves out, for a change to check first. */
  outsideRange?: (values: string[]) => string[];
}) {
  const [problem, setProblem] = useState<string | null>(null);
  const [asText, setAsText] = useState(false);
  const widget = choicesOf(vs.variable);
  const count = valueCount(vs);
  const commitValues = async (parts: string[]) => {
    if (parts.length === 0) { setProblem("A variable needs at least one value. Remove it instead."); return; }
    setProblem(null);
    const outside = unlocked ? [] : outsideRange?.(parts) ?? [];
    if (outside.length > 0 && !(await askUnlock(exp, vs.variable, `${outside.join(", ")} ${outside.length === 1 ? "is" : "are"} outside the values the assignment allows for ${vs.variable}.`))) return;
    editExperiment({ op: "values", name: exp, variable: vs.variable, values: parts }, `Changed the values of ${vs.variable} in ${exp}`);
  };
  const setValues = (line: string) => {
    const parts = splitLiterals(line);
    if (typeof parts === "string") { setProblem(parts); return; }
    commitValues(parts);
  };
  const setStepped = (k: "first" | "step" | "last", v: string) => {
    if (vs.kind !== "stepped") return;
    if (!Number.isFinite(Number(v))) { setProblem(`${k} must be a number.`); return; }
    setProblem(null);
    editExperiment({ op: "stepped", name: exp, variable: vs.variable, first: vs.first, step: vs.step, last: vs.last, [k]: v },
      `Changed the ${k} value of ${vs.variable} in ${exp}`);
  };
  if (lock && !unlocked) {
    // Greyed out, but usable on request: a click asks before it unlocks.
    const enable = () => void askUnlock(exp, vs.variable, lock);
    return (
      <tr class="locked-row" title={lock}>
        <td><span class="mono">{vs.variable}</span> <span class="lock-mark" aria-label={$t("experiments.locked")}>{$t("experiments.locked")}</span></td>
        <td><button class="locked-value mono" aria-label={`${vs.variable} is locked; change it anyway`} onClick={enable}>
            {vs.kind === "enumerated" ? joinLiterals(vs.values) : `[${vs.first} ${vs.step} ${vs.last}]`}</button>
          <div class="muted small">{lock}</div></td>
        <td>{count ?? "?"}</td>
        <td />
      </tr>
    );
  }
  return (
    <tr>
      <td><span class="mono">{vs.variable}</span>
        {unlocked && <span class="lock-mark unlocked" title={`Unlocked ${unlocked.replace("T", " ")}: outputs made from runs after this list the change`}>{$t("experiments.unlocked")}</span>}
        {widget && onStructural && !student && (
          <label class="structural-mark" title={$t("experiments.this_chooser_or_switch_changes_how")}>
            <input type="checkbox" checked={!!structural} onChange={(ev) => onStructural((ev.target as HTMLInputElement).checked)} /> {$t("experiments.structural")}</label>
        )}
      </td>
      <td>
        {vs.kind === "enumerated" && widget && !asText
          ? <ChoiceValues variable={vs.variable} kind={widget.kind} choices={widget.choices} values={vs.values} onChange={commitValues} />
          : vs.kind === "enumerated"
          ? <Field id={`v-${vs.variable}`} label={`Values of ${vs.variable}`} value={joinLiterals(vs.values)} onCommit={setValues} width="100%" />
          : <span class="stepped">
              <label>{$t("experiments.first")} <Field id={`f-${vs.variable}`} label={`First value of ${vs.variable}`} value={vs.first} onCommit={(v) => setStepped("first", v)} width="70px" /></label>
              <label>{$t("experiments.step")} <Field id={`s-${vs.variable}`} label={`Increment of ${vs.variable}`} value={vs.step} onCommit={(v) => setStepped("step", v)} width="70px" /></label>
              <label>{$t("experiments.last")} <Field id={`l-${vs.variable}`} label={`Last value of ${vs.variable}`} value={vs.last} onCommit={(v) => setStepped("last", v)} width="70px" /></label>
            </span>}
        {vs.kind === "enumerated" && widget && (
          <button class="link-btn small" onClick={() => setAsText(!asText)}>
            {asText ? `Choose from the ${widget.kind}'s values` : "Type the values as NetLogo code"}</button>
        )}
        {problem && <div class="err" style="font-size: 12px" role="alert">{problem}</div>}
      </td>
      <td>{count ?? "?"}</td>
      <td>{!student && <button class="icon-btn" aria-label={`Remove ${vs.variable} from the experiment`} title={$t("experiments.remove")}
        onClick={() => editExperiment({ op: "removeVariable", name: exp, variable: vs.variable }, `Removed ${vs.variable} from ${exp}`)}>
        <Icon name="close" /></button>}</td>
    </tr>
  );
}

function AddVariable({ exp, present }: { exp: string; present: string[] }) {
  const globals = (model.value?.widgets ?? [])
    .map((w) => ("variable" in w.data ? w.data.variable : ""))
    .filter((v) => v && !present.some((p) => p.toLowerCase() === v.toLowerCase()));
  const [variable, setVariable] = useState("");
  const [values, setValues] = useState("");
  // For a chooser or switch, its values checked: all of them to start.
  const [picked, setPicked] = useState<string[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const widget = choicesOf(variable);
  const chosen = widget ? picked ?? widget.choices.map((c) => c.code) : null;
  const add = () => {
    const name = variable.trim();
    if (!name) { setProblem("Choose or type a variable."); return; }
    const parts = chosen ?? splitLiterals(values);
    if (typeof parts === "string") { setProblem(parts); return; }
    if (parts.length === 0) { setProblem(chosen ? "Check at least one value." : "Type at least one value."); return; }
    setProblem(null);
    editExperiment({ op: "values", name: exp, variable: name, values: parts }, `Added ${name} to ${exp}`).then((ok) => {
      if (ok) { setVariable(""); setValues(""); setPicked(null); }
    });
  };
  return (
    <tr>
      <td>
        <input type="text" class="mono" list="exp-globals" placeholder={$t("experiments.variable")} aria-label={$t("experiments.variable_to_add")} value={variable}
          style="width: 100%" onInput={(e) => { setVariable((e.target as HTMLInputElement).value); setPicked(null); }} />
        <datalist id="exp-globals">{globals.map((g) => <option value={g} />)}</datalist>
      </td>
      <td>
        {widget && chosen
          ? <ChoiceValues variable={variable.trim()} kind={widget.kind} choices={widget.choices} values={chosen} onChange={setPicked} />
          : <input type="text" class="mono" placeholder='values, e.g. 0.1 0.2 0.3 or "a" "b"' aria-label={$t("experiments.values_of_the_new_variable")} value={values}
              style="width: 100%" onInput={(e) => setValues((e.target as HTMLInputElement).value)}
              onKeyDown={(e) => { if (e.key === "Enter") add(); }} />}
        {problem && <div class="err" style="font-size: 12px" role="alert">{problem}</div>}
      </td>
      <td />
      <td><button class="btn small" onClick={add}>{$t("experiments.add")}</button></td>
    </tr>
  );
}

export function ExperimentDoc({ name, docId }: { name: string; docId?: string }) {
  const m = model.value!;
  const e = experiments.value?.find((x) => x.name === name);
  const [s, setS] = useState<LogosSettings | null>(e?.settings ?? null);
  const [copyName, setCopyName] = useState<string | null>(null);
  // In a part: watch its first run on the Interface tab as the runs go.
  const [watch, setWatch] = useState(false);
  const [showHeld, setShowHeld] = useState(false);
  // A student's part shows the model's experiment and the answers, not Logos's settings.
  const student = useStudentView(e?.settings.preset);
  useEffect(() => { if (e) setS(e.settings); }, [e?.name]);
  // An assignment's part opened here is the one the Interface tab greys the locks of.
  useEffect(() => {
    if (!e?.settings.preset) return;
    openPart.value = name;
    observePart.value = null;
    rememberOpenWork(m.path, { kind: "experiment", name });
  }, [name, e?.settings.preset]);
  // The newest settings, so saves made one after another (answers as they are typed) build on
  // each other rather than on what the page last drew.
  const latest = useRef(s);
  latest.current = s;
  if (experiments.value && !e) return <div class="doc-page"><p class="muted">{$t("experiments.the_experiment_name_is_no_longer", { name: name })}</p></div>;
  if (!e || !s) return <div class="doc-page"><p class="muted">{$t("experiments.reading_the_experiment")}</p></div>;
  const previous = past.value.filter((p) => p.experiment === name && p.complete);
  const errors = findings.value.filter((f) => f.severity === "error");
  const has = (part: string) => e.parts.includes(part);
  // Marking a chooser or switch structural sweeps all its variants and adds analyses that set
  // them side by side.
  const markStructural = async (variable: string, on: boolean) => {
    const list = (s.structural ?? []).filter((v) => v !== variable);
    let analysis = s.analysis ?? DEFAULT_ANALYSIS;
    if (on) {
      const w = choicesOf(variable);
      const vs = e.valueSets.find((v) => v.variable === variable);
      if (w && vs?.kind === "enumerated" && vs.values.length < w.choices.length) {
        await editExperiment({ op: "values", name, variable, values: w.choices.map((c) => c.code) }, `Swept every variant of ${variable} in ${name}`);
      }
      const items = [...analysis.items];
      const metric = e.metrics[0];
      if (metric && !items.some((i) => i.kind === "summary_by_parameter" && i.bindings?.control_param === variable)) {
        items.push({ discipline: "General", kind: "summary_by_parameter", bindings: { target_metric: metric, control_param: variable } });
      }
      if (e.metrics.length && !items.some((i) => i.kind === "line_over_ticks" && i.bindings?.group_param === variable)) {
        items.push({ discipline: "General", kind: "line_over_ticks", bindings: { group_param: variable }, metrics: e.metrics.slice(0, 3) });
      }
      analysis = { ...analysis, items };
    }
    update({ structural: on ? [...list, variable] : list, analysis });
  };
  // Saves the settings; the promise settles once they are saved, so a refresh after it reads them.
  const update = (patch: Partial<LogosSettings>): Promise<void> => {
    const next = { ...(latest.current ?? s), ...patch };
    latest.current = next;
    setS(next);
    return invoke("experiment_save_settings", { id: m.id, name, settings: next }).then(() => {}, (er) => showToast(errorText(er)));
  };
  // The notes change as the student types; a failed save rejects, so the page says so.
  const updateNotes = (change: (n: Notes) => Notes): Promise<void> => {
    const next = { ...(latest.current ?? s), notes: change(latest.current?.notes ?? NO_NOTES) };
    latest.current = next;
    setS(next);
    return invoke<void>("experiment_save_settings", { id: m.id, name, settings: next });
  };
  const run = async () => {
    // A library model can't be saved where it is: a copy first, which opens in its place.
    if (!(await ensureWritable("run this experiment"))) return;
    // A failed save already said why; the run would only refuse the unsaved model.
    if (dirty.value && !(await saveModel())) return;
    try {
      const id = await invoke<number>("experiment_run", { id: model.value!.id, name, settings: s, resume: null, replay: null });
      addActivity(`Started experiment ${name} (${e.runCount} runs, ${s.workers} workers)`);
      openDoc({ id: `dash-${id}`, kind: "dashboard", runId: id, name });
      if (s.preset) void partRunStarted(name, id, watch);
    } catch (er) { showToast(errorText(er)); }
  };
  const rename = async (to: string) => {
    const next = to.trim();
    if (!next || next === name) return;
    if (await editExperiment({ op: "attr", name, attr: "name", value: next }, `Renamed experiment ${name} to ${next}`)) {
      // The Logos settings follow the name; the old entry stays until the model is saved.
      invoke("experiment_save_settings", { id: m.id, name: next, settings: s }).catch(() => {});
      if (docId) docs.value = docs.value.map((d) => (d.id === docId && d.kind === "experiment" ? { ...d, name: next } : d));
    }
  };
  const duplicate = async () => {
    const to = (copyName ?? "").trim();
    if (!to) return;
    if (await editExperiment({ op: "duplicate", name, newName: to }, `Copied experiment ${name} to ${to}`)) {
      invoke("experiment_save_settings", { id: m.id, name: to, settings: s }).catch(() => {});
      setCopyName(null);
      openDoc({ id: `exp-${to}-${Date.now()}`, kind: "experiment", name: to });
    }
  };
  const remove = async () => {
    const ok = await ask(`Delete the experiment ${name} from the model? Undo (Ctrl+Z) brings it back until you close the model.`,
      { title: "Delete experiment", kind: "warning", okLabel: "Delete", cancelLabel: "Cancel" });
    if (ok && (await editExperiment({ op: "delete", name }, `Deleted experiment ${name}`)) && docId) closeDoc(docId);
  };
  const runBar = (where: string) => (
    <div class="card run-bar" style={where === "top" ? "margin: 10px 0 4px" : "margin-top: 16px"} aria-label={where === "top" ? "Run the experiment" : undefined}>
      <span><strong>{e.runCount}</strong> {$t("experiments.runs")}</span>
      {previous.length > 0 && <span class="muted">Ran before: {previous.length} time{previous.length > 1 ? "s" : ""}</span>}
      {previous.length > 0 && (() => {
        // The newest results, beside the answers that need them.
        const last = [...previous].sort((a, b) => b.created.localeCompare(a.created))[0];
        return <button class="link-btn" onClick={() => openDoc({ id: `res-${last.dir}`, kind: "dashboard", runId: -1, name, dir: last.dir })}>{$t("experiments.see_the_results")}</button>;
      })()}
      {(errors.length > 0 || !student) && <span class={errors.length ? "err" : "ok"}>{errors.length ? `✕ The model check found ${errors.length} problem${errors.length > 1 ? "s" : ""}` : "✓ The model check found no errors"}</span>}
      {dirty.value && <span class="muted">{$t("experiments.the_model_is_saved_before_the")}</span>}
      <span style="flex:1" />
      {s.preset && where === "top" && <PartRunTools experiment={name} watch={watch} onWatch={setWatch} />}
      <button class="btn primary" data-tour="experiments.run" onClick={run}><Icon name="play" /> {$t("experiments.run")}</button>
    </div>
  );
  // Recording and budgets of language model calls, for a model that calls one, or one whose
  // settings already have them.
  const llm = s.llm ?? NO_LLM;
  const llmSet = llm.record || llm.cache || !!llm.maxTokens || !!llm.maxCost || Object.keys(llm.callsPerMinute).length > 0;
  const missing = (part: string, note = "") => <span class="muted" style="font-size: 12px">Not set in this experiment. Set it once in NetLogo's BehaviorSpace dialog; Logos can't add this element yet.{note}</span>;
  // BehaviorSpace's own fields: repetitions, order, metrics, commands and the limit.
  const bsGrid = (
    <div class="form-grid" data-tour="experiments.basics" style="margin-top: 12px; grid-template-columns: 200px 1fr">
      <label for="exp-reps">{$t("experiments.repetitions")}</label>
      <div><Field id="exp-reps" value={String(e.repetitions)} width="80px"
        onCommit={(v) => { const n = Math.floor(Number(v)); if (n >= 1) editExperiment({ op: "attr", name, attr: "repetitions", value: String(n) }, `Set repetitions of ${name} to ${n}`); else showToast($t("experiments.repetitions_must_be_1_or_more")); }} /></div>
      <label for="exp-seq">{$t("experiments.run_combinations_in_sequential_order")}</label>
      <div><input id="exp-seq" type="checkbox" checked={e.sequentialRunOrder}
        onChange={(ev) => editExperiment({ op: "attr", name, attr: "sequentialRunOrder", value: String((ev.target as HTMLInputElement).checked) }, `Changed the run order of ${name}`)} /></div>
      <label for="exp-metrics">{$t("experiments.measure_runs_using_these_reporters_one")}</label>
      <div data-tour="experiments.metrics"><Field id="exp-metrics" area value={e.metrics.join("\n")}
        onCommit={(v) => editExperiment({ op: "metrics", name, metrics: v.split("\n").map((x) => x.trim()).filter(Boolean) }, `Changed the metrics of ${name}`)} />
        <p class="muted small">{$t("experiments.a_reporter_that_returns_a_list")}</p></div>
      <label for="exp-every">{$t("experiments.measure_runs_at_every_step")}</label>
      <div><input id="exp-every" type="checkbox" checked={e.runMetricsEveryStep}
        onChange={(ev) => editExperiment({ op: "attr", name, attr: "runMetricsEveryStep", value: String((ev.target as HTMLInputElement).checked) }, `Changed when ${name} measures`)} /></div>
      <label for="exp-setup">{$t("experiments.setup_commands")}</label>
      <div>{has("setup") ? <Field id="exp-setup" area value={e.setup} onCommit={(v) => editExperiment({ op: "text", name, part: "setup", text: v }, `Changed the setup commands of ${name}`)} /> : missing("setup")}</div>
      <label for="exp-go">{$t("experiments.go_commands")}</label>
      <div>{has("go") ? <Field id="exp-go" area value={e.go} onCommit={(v) => editExperiment({ op: "text", name, part: "go", text: v }, `Changed the go commands of ${name}`)} /> : missing("go")}</div>
      <label for="exp-stop">{$t("experiments.stop_condition")}</label>
      <div>{has("exitCondition") ? <Field id="exp-stop" area value={e.exitCondition} onCommit={(v) => editExperiment({ op: "text", name, part: "exitCondition", text: v }, `Changed the stop condition of ${name}`)} /> : missing("exitCondition", has("timeLimit") && e.timeLimit > 0 ? ` Each run still ends at its time limit of ${e.timeLimit} steps, set below.` : "")}</div>
      <label for="exp-limit">{$t("experiments.time_limit_steps_0_for_none")}</label>
      {/* The limit can always be set: without one, it is written as NetLogo 7's attribute. */}
      <div><Field id="exp-limit" value={String(has("timeLimit") ? e.timeLimit : 0)} width="100px"
        onCommit={(v) => { const n = Math.floor(Number(v)); if (n >= 0) editExperiment({ op: "timeLimit", name, steps: n }, `Set the time limit of ${name} to ${n}`); }} /></div>
    </div>
  );
  return (
    <div class="doc-page experiment-editor">
      <div style="display: flex; align-items: center; gap: 8px; flex-wrap: wrap">
        <label for="exp-name" class="sr-only">{$t("experiments.experiment_name")}</label>
        <Field id="exp-name" value={e.name} onCommit={rename} mono={false} width="260px" />
        <span class="muted">{$t("experiments.runcount_runs", { runCount: e.runCount })}</span>
        <span style="flex: 1" />
        <button class="icon-btn" aria-label={$t("experiments.undo")} title={$t("experiments.undo_ctrl_z")} disabled={!canUndo.value} onClick={() => undoInterface(false)}>↶</button>
        <button class="icon-btn" aria-label={$t("experiments.redo")} title={$t("experiments.redo_ctrl_y")} disabled={!canRedo.value} onClick={() => undoInterface(true)}>↷</button>
        {student ? null : copyName === null
          ? <button class="btn small" onClick={() => setCopyName(`${name} copy`)}>{$t("experiments.duplicate")}</button>
          : <span style="display: flex; gap: 4px">
              <input type="text" aria-label={$t("experiments.name_of_the_copy")} value={copyName} autoFocus
                onInput={(ev) => setCopyName((ev.target as HTMLInputElement).value)}
                onKeyDown={(ev) => { if (ev.key === "Enter") duplicate(); if (ev.key === "Escape") setCopyName(null); }} />
              <button class="btn small" onClick={duplicate}>{$t("experiments.copy")}</button>
            </span>}
        {!student && <button class="btn small" onClick={remove}>{$t("experiments.delete")}</button>}
      </div>
      {runBar("top")}
      {s.preset && <PresetNote preset={s.preset} name={name} unlocked={e.settings.unlocked ?? []} chosen={s.chosen} />}
      {!student && <p class="muted" style="font-size: 12px">{$t("experiments.behaviorspace_settings_stored_in_the_model")}</p>}

      <h3>{$t("experiments.vary_variables_as_follows")}</h3>
      <table class="grid-table" data-tour="experiments.vary">
        <thead><tr><th style="width: 22%">{$t("experiments.variable_2")}</th><th>{$t("experiments.values")}</th><th style="width: 60px">{$t("experiments.count")}</th><th style="width: 60px" /></tr></thead>
        <tbody>
          {(() => {
            const row = (vs: ValueSet) => <VariableRow exp={e.name} vs={vs} structural={(s.structural ?? []).includes(vs.variable)}
              onStructural={(on) => void markStructural(vs.variable, on)} lock={presetLock(s.preset, vs.variable, s.chosen)}
              unlocked={e.settings.unlocked?.find((u) => u.name.toLowerCase() === vs.variable.toLowerCase())?.at ?? null}
              outsideRange={(values) => presetRange(s.preset, vs.variable, values, s.chosen)} student={student} />;
            // A setting held at one value (and not locked by a preset) folds into one line, so the
            // table shows what varies.
            const isHeld = (vs: ValueSet) => valueCount(vs) === 1 && !presetLock(s.preset, vs.variable, s.chosen)
              && !(s.structural ?? []).includes(vs.variable);
            const held = e.valueSets.filter(isHeld);
            const fold = held.length >= 3;
            return <>
              {e.valueSets.filter((vs) => !fold || !isHeld(vs)).map(row)}
              {fold && <tr class="held-row"><td colSpan={4}>
                <button class="link-btn" aria-expanded={showHeld} onClick={() => setShowHeld(!showHeld)}>
                  {showHeld ? "Hide" : "Show"} the {held.length} settings held at one value
                </button>
                {!showHeld && <span class="muted held-list"> {held.map((vs) => `${vs.variable} ${heldValue(vs)}`).join(" · ")}</span>}
              </td></tr>}
              {fold && showHeld && held.map(row)}
            </>;
          })()}
          {has("constants") && !student && <AddVariable exp={e.name} present={e.valueSets.map((v) => v.variable)} />}
        </tbody>
      </table>

      {!student && <>
        {(s.structural ?? []).length > 0 && <p class="muted small">Structural: {(s.structural ?? []).join(", ")}. Every variant is swept, and the run page and the notebook's analyses report them apart from the parameters.</p>}
        <IneffectiveNote exp={e} skip={!!s.skipIneffective} onSkip={(skipIneffective) => void update({ skipIneffective }).then(refreshExperiments)}
          recorded={(s.analysis ?? DEFAULT_ANALYSIS).items.some((i) => i.kind === "ineffective_values")}
          onRecord={() => { const a = s.analysis ?? DEFAULT_ANALYSIS; update({ analysis: { ...a, items: [...a.items, { discipline: "Simulation Diagnostics", kind: "ineffective_values", bindings: {} }] } }); }} />
      </>}

      {student ? <More>{bsGrid}</More> : bsGrid}

      <NotesSection name={name} notes={s.notes} preset={s.preset} student={student}
        onChange={(change) => updateNotes(change)} />

      {!student && <>
      <h3>{$t("experiments.logos_settings")}</h3>
      <p class="muted">{$t("experiments.saved_in")} <span class="mono">{m.name.replace(/\.nlogox$/i, "")}.experiments.toml</span> {$t("experiments.next_to_the_model_so_the")}</p>
      <div class="form-grid" data-tour="experiments.settings">
        <label for="workers">{$t("experiments.workers")}</label>
        <div><input id="workers" type="number" min={1} max={64} value={s.workers} style="width: 80px"
          onChange={(ev) => update({ workers: Math.max(1, Number((ev.target as HTMLInputElement).value) || 1) })} />
          <span class="muted"> {$t("experiments.parallel_runs")}</span></div>
        <label for="plots">{$t("experiments.plot_updates")}</label>
        <div><label><input id="plots" type="checkbox" checked={s.updatePlots} onChange={(ev) => update({ updatePlots: (ev.target as HTMLInputElement).checked })} /> {$t("experiments.update_plots_during_runs")} <span class="muted">{$t("experiments.off_in_headless_behaviorspace")}</span></label></div>
        <label>{$t("experiments.output")}</label><div>{$t("experiments.netlogo_s_table_table_csv_parquet")}</div>
      </div>
      <DesignSection exp={e} design={s.design ?? DEFAULT_DESIGN} onChange={(design) => {
        void update({ design }).then(refreshExperiments);
      }} />
      <AnalysisSection exp={e} analysis={s.analysis ?? DEFAULT_ANALYSIS} onChange={(analysis) => update({ analysis })} />
      <CalibrationSection exp={e} setValues={(variable, values) => editExperiment({ op: "values", name, variable, values }, `Set ${variable} in ${name}`)} />
      <CompareSection exp={e} />
      {gabmOn() && (modelUsesLlm() || llmSet) && <LlmSection llm={llm} onChange={(next) => update({ llm: next })} />}
      </>}
      {runBar("bottom")}
    </div>
  );
}

/** Swept values the code gives no effect under some settings of the others, and the choice to
 * leave out the runs that only repeat others. */
function IneffectiveNote({ exp, skip, onSkip, recorded, onRecord }: {
  exp: ExperimentView; skip: boolean; onSkip: (on: boolean) => void; recorded: boolean; onRecord: () => void;
}) {
  const found = exp.ineffective ?? [];
  if (found.length === 0) return null;
  const repeats = new Set(found.flatMap((f) => f.repeats)).size;
  const total = exp.variables.reduce((n, [, v]) => n * Math.max(1, v.length), 1) * Math.max(1, exp.repetitions);
  const where = (f: Ineffective) => (f.when.length
    ? `when ${f.when.map(([n, v]) => `${n} = ${v.replace(/^"|"$/g, "")}`).join(" and ")}`
    : "anywhere: the code never uses it");
  return (
    <div class="cal-note" role="note">
      <strong>{$t("experiments.some_runs_repeat_others")}</strong>
      <ul class="ineffective-list">
        {found.map((f) => (
          <li><span class="mono">{f.variable}</span> has no effect {where(f)}{f.code.length > 0 && <> (<span class="mono">{f.code.join("; ")}</span>)</>}:
            {" "}{f.repeats.length} run{f.repeats.length === 1 ? "" : "s"} differ only in its value.</li>
        ))}
      </ul>
      <label><input type="checkbox" checked={skip} onChange={(ev) => onSkip((ev.target as HTMLInputElement).checked)} />
        {" "}Leave out the {repeats} of {total} runs that repeat others (each such combination runs with the variable's first value); the results record what was left out.</label>
      {recorded
        ? <p class="small muted">{$t("experiments.the_notebook_s_analyses_include_swept")}</p>
        : <p class="small"><button class="btn small" onClick={onRecord}>{$t("experiments.record_it_in_the_notebook")}</button>
            <span class="muted"> {$t("experiments.adds_swept_values_with_no_effect")}</span></p>}
    </div>
  );
}

/** `name` in the model's folder, for a save dialog's starting point. */
function inModelFolder(modelPath: string, name: string): string {
  const cut = Math.max(modelPath.lastIndexOf("/"), modelPath.lastIndexOf("\\"));
  return cut < 0 ? name : modelPath.slice(0, cut + 1) + name;
}

function designRowCount(d: DesignSettings, baseRows: number): number {
  const k = d.ranges.length;
  if (d.method === "factorial" || k === 0) return baseRows;
  const n = Math.max(1, d.samples);
  if (d.method === "latin-hypercube") return n;
  if (d.method === "sobol") return n * (d.secondOrder ? 2 * k + 2 : k + 2);
  return n * (k + 1);
}

/** Sampling designs beyond BehaviorSpace. */
function DesignSection({ exp, design, onChange }: {
  exp: ExperimentView; design: DesignSettings; onChange: (d: DesignSettings) => void;
}) {
  const m = model.value!;
  const set = (patch: Partial<DesignSettings>) => onChange({ ...design, table: [], ...patch });
  const baseRows = Math.max(1, exp.variables.reduce((acc, [, v]) => acc * Math.max(1, v.length), 1));
  const rows = designRowCount(design, baseRows);
  // Each row runs as a sub-experiment with the values of the variables the design doesn't set.
  const crossed = design.method === "factorial" || design.ranges.length === 0 ? 1
    : exp.variables.filter(([n]) => !design.ranges.some((r) => r.name.toLowerCase() === n.toLowerCase())).reduce((acc, [, v]) => acc * Math.max(1, v.length), 1);
  const totalRuns = rows * crossed * Math.max(1, exp.repetitions);
  const globals = (m.widgets ?? [])
    .map((w) => ("variable" in w.data ? w.data.variable : ""))
    .filter((v) => v && !design.ranges.some((r) => r.name.toLowerCase() === v.toLowerCase()));
  const [newVar, setNewVar] = useState("");
  const [newMin, setNewMin] = useState("0");
  const [newMax, setNewMax] = useState("1");

  const addRange = () => {
    const name = newVar.trim();
    const min = Number(newMin), max = Number(newMax);
    if (!name || !Number.isFinite(min) || !Number.isFinite(max) || min >= max) {
      showToast($t("experiments.give_a_variable_name_and_finite"));
      return;
    }
    set({ ranges: [...design.ranges, { name, min, max }] });
    setNewVar("");
  };

  const exportBspace = async () => {
    const stem = m.name.replace(/\.nlogox$/i, "");
    const out = await saveDialog({
      defaultPath: inModelFolder(m.path, `${stem}-${exp.name}-design.nlogox`),
      filters: [{ name: "NetLogo model", extensions: ["nlogox"] }],
    });
    if (typeof out !== "string") return;
    try {
      const n = await invoke<number>("experiment_export_behaviorspace", {
        id: m.id, name: exp.name, design, output: out,
      });
      addActivity(`Exported ${exp.name} design (${n} rows) to ${out}`);
      showToast(`Exported ${n} sub-experiments to ${out}`);
    } catch (er) {
      showToast(errorText(er));
    }
  };

  return (
    <div data-tour="experiments.design">
      <h3>{$t("experiments.design")}</h3>
      <p class="muted">{$t("experiments.sampling_design_over_variable_ranges_stored")} <span class="mono">{m.name.replace(/\.nlogox$/i, "")}.experiments.toml</span> {$t("experiments.the_model_file_is_unchanged")}</p>
      <div class="form-grid">
        <label for="design-method">{$t("experiments.method")}</label>
        <div>
          <select id="design-method" value={design.method}
            onChange={(ev) => set({ method: (ev.target as HTMLSelectElement).value as DesignMethod })}>
            <option value="factorial">{$t("experiments.full_factorial_behaviorspace_s_value_sets")}</option>
            <option value="latin-hypercube">{$t("experiments.latin_hypercube")}</option>
            <option value="sobol">{$t("experiments.sobol_saltelli_s_scheme")}</option>
            <option value="morris">{$t("experiments.morris_trajectories")}</option>
          </select>
        </div>
        {design.method !== "factorial" && (
          <>
            <label for="design-samples">{design.method === "morris" ? "Trajectories (N)" : "Base sample size (N)"}</label>
            <div>
              <input id="design-samples" type="number" min={1} max={10000} value={design.samples} style="width: 90px"
                onChange={(ev) => set({ samples: Math.max(1, Math.floor(Number((ev.target as HTMLInputElement).value) || 1)) })} />
              {design.ranges.length === 0
                ? <span class="muted"> {$t("experiments.add_a_variable_range_below_until", { totalRuns: totalRuns })}</span>
                : <span class="muted"> → <b>{rows}</b> parameter sets{crossed > 1 ? ` × ${crossed} combinations of the other variables` : ""} × {exp.repetitions} repetition(s) = <b>{totalRuns}</b> {$t("experiments.runs")}</span>}
            </div>
            {(design.method === "latin-hypercube" || design.method === "morris") && (
              <>
                <label for="design-seed">{$t("experiments.random_seed")}</label>
                <div>
                  <input id="design-seed" type="number" value={design.seed} style="width: 110px"
                    onChange={(ev) => set({ seed: Math.floor(Number((ev.target as HTMLInputElement).value) || 0) })} />
                </div>
              </>
            )}
            {design.method === "sobol" && (
              <>
                <label for="design-sobol2">{$t("experiments.second_order_indices")}</label>
                <div>
                  <label><input id="design-sobol2" type="checkbox" checked={design.secondOrder}
                    onChange={(ev) => set({ secondOrder: (ev.target as HTMLInputElement).checked })} /> {$t("experiments.include_cross_sample_rows_for_second")}</label>
                </div>
              </>
            )}
            {design.method === "morris" && (
              <>
                <label for="design-levels">{$t("experiments.grid_levels_p")}</label>
                <div>
                  <input id="design-levels" type="number" min={2} step={2} value={design.levels} style="width: 80px"
                    onChange={(ev) => {
                      const v = Math.max(2, Math.floor(Number((ev.target as HTMLInputElement).value) || 4));
                      set({ levels: v % 2 === 0 ? v : v + 1 });
                    }} />
                  <span class="muted"> {$t("experiments.even_number_of_levels_default_4")}</span>
                </div>
              </>
            )}
          </>
        )}
      </div>
      {design.method !== "factorial" && (
        <>
          <table class="grid-table" style="margin-top: 8px">
            <thead><tr><th>{$t("experiments.variable_2")}</th><th>{$t("experiments.minimum")}</th><th>{$t("experiments.maximum")}</th><th style="width: 60px" /></tr></thead>
            <tbody>
              {design.ranges.map((r, idx) => (
                <tr>
                  <td class="mono">{r.name}</td>
                  <td><input type="number" step="any" value={r.min} style="width: 100px" aria-label={`Minimum of ${r.name}`}
                    onChange={(ev) => {
                      const v = Number((ev.target as HTMLInputElement).value);
                      if (Number.isFinite(v)) set({ ranges: design.ranges.map((x, j) => j === idx ? { ...x, min: v } : x) });
                    }} /></td>
                  <td><input type="number" step="any" value={r.max} style="width: 100px" aria-label={`Maximum of ${r.name}`}
                    onChange={(ev) => {
                      const v = Number((ev.target as HTMLInputElement).value);
                      if (Number.isFinite(v)) set({ ranges: design.ranges.map((x, j) => j === idx ? { ...x, max: v } : x) });
                    }} /></td>
                  <td><button class="icon-btn" aria-label={`Remove ${r.name} range`}
                    onClick={() => set({ ranges: design.ranges.filter((_, j) => j !== idx) })}><Icon name="close" /></button></td>
                </tr>
              ))}
              <tr>
                <td>
                  <input type="text" class="mono" list="exp-globals" placeholder={$t("experiments.variable")} aria-label={$t("experiments.design_variable_to_add")}
                    value={newVar} onInput={(ev) => setNewVar((ev.target as HTMLInputElement).value)} />
                  <datalist id="exp-globals">{globals.map((g) => <option value={g} />)}</datalist>
                </td>
                <td><input type="number" step="any" value={newMin} style="width: 100px" aria-label={$t("experiments.minimum_of_new_variable")}
                  onInput={(ev) => setNewMin((ev.target as HTMLInputElement).value)} /></td>
                <td><input type="number" step="any" value={newMax} style="width: 100px" aria-label={$t("experiments.maximum_of_new_variable")}
                  onInput={(ev) => setNewMax((ev.target as HTMLInputElement).value)} /></td>
                <td><button class="btn small" onClick={addRange}>{$t("experiments.add")}</button></td>
              </tr>
            </tbody>
          </table>
          <div style="margin-top: 8px">
            <button class="btn small" onClick={exportBspace} disabled={design.ranges.length === 0}>
              {$t("experiments.export_to_behaviorspace")}
            </button>
            <span class="muted small" style="margin-inline-start: 8px">{$t("experiments.writes_each_row_as_an_experiment")}</span>
          </div>
        </>
      )}
    </div>
  );
}

/** The analyses a notebook of this experiment's results draws, with the ones suited to the model's decision rules offered first. */
function AnalysisSection({ exp, analysis, onChange }: {
  exp: ExperimentView; analysis: AnalysisConfig; onChange: (a: AnalysisConfig) => void;
}) {
  const m = model.value!;
  const [picking, setPicking] = useState(false);
  const [catalog, setCatalog] = useState<AnalysisCatalogOutput | null>(null);
  const [recs, setRecs] = useState<Recommendation[]>([]);
  useEffect(() => {
    loadCatalog().then(setCatalog).catch(() => {});
    invoke<AnalysisContextView>("analysis_context", { id: m.id }).then((c) => setRecs(c.recommendations)).catch(() => {});
  }, [m.id, exp.name]);
  const set = (patch: Partial<AnalysisConfig>) => onChange({ ...analysis, ...patch });
  const same = (a: AnalysisItem, b: AnalysisItem) =>
    a.kind === b.kind && JSON.stringify(a.bindings ?? {}) === JSON.stringify(b.bindings ?? {}) && JSON.stringify(a.metrics ?? []) === JSON.stringify(b.metrics ?? []);
  const add = async (item: AnalysisItem, missing: string[]) => {
    if (missing.length > 0) await addExperimentMetrics(exp.name, missing);
    if (!analysis.items.some((x) => same(x, item))) set({ items: [...analysis.items, item] });
  };
  const missingOf = (it: AnalysisItem) => {
    const slots = catalog?.templates.find((t) => t.kind === it.kind)?.slots ?? [];
    const metricSlot = (k: string) => slots.some((s) => s.name === k && s.kind === "metric");
    const used = [...Object.entries(it.bindings ?? {}).filter(([k]) => metricSlot(k)).map(([, v]) => v), ...(it.metrics ?? [])];
    return [...new Set(used.filter((u) => u && !exp.metrics.includes(u)))];
  };
  const unsweptOf = (it: AnalysisItem) => {
    const slots = catalog?.templates.find((t) => t.kind === it.kind)?.slots ?? [];
    return slots.filter((s) => s.kind === "parameter" && s.name !== "paradigm_param")
      .map((s) => it.bindings?.[s.name] ?? "")
      .filter((p) => p && !exp.variables.some(([n, v]) => n === p && v.length >= 2));
  };
  const suggested = recs.filter((r) => !analysis.items.some((x) => same(x, r))).slice(0, 4);
  return (
    <div data-tour="experiments.analysis">
      <h3>{$t("experiments.analysis")}</h3>
      <p class="muted">{$t("experiments.what_a_notebook_of_this_experiment")}</p>
      <div class="form-grid">
        <label for="an-fmt">{$t("experiments.read_results_from")}</label>
        <div>
          <select id="an-fmt" value={analysis.sourceFormat}
            onChange={(ev) => set({ sourceFormat: (ev.target as HTMLSelectElement).value })}>
            <option value="parquet">{$t("experiments.results_parquet_parquet")}</option>
            <option value="csv">{$t("experiments.table_csv_behaviorspace_csv")}</option>
          </select>
        </div>
      </div>
      {analysis.items.length > 0 ? (
        <ul class="an-chosen">
          {analysis.items.map((it, idx) => (
            <li>
              <span class="an-chosen-title">{titleOf(catalog, it.kind)}</span>
              <span class="mono muted">{bindingSummary(it)}</span>
              <button class="icon-btn" aria-label={`Remove ${titleOf(catalog, it.kind)}`} title={$t("experiments.remove")}
                onClick={() => set({ items: analysis.items.filter((_, j) => j !== idx) })}><Icon name="close" /></button>
            </li>
          ))}
        </ul>
      ) : <p class="muted small">{$t("experiments.none_chosen_the_notebook_shows_a")}</p>}
      {suggested.length > 0 && (
        <div class="an-suggest">
          <h4>{$t("experiments.suggested_for_this_model")}</h4>
          {suggested.map((r) => {
            const missing = missingOf(r);
            return (
              <div class="an-suggest-row">
                <div>
                  <strong>{titleOf(catalog, r.kind)}</strong>
                  <span class="muted small">{r.reason}</span>
                  {missing.length > 0 && <span class="small an-adds">Adds {missing.join(", ")} to the metrics</span>}
                  {unsweptOf(r).length > 0 && <span class="small an-adds">Needs {unsweptOf(r).join(", ")} swept in the experiment's variables</span>}
                </div>
                <button class="btn small" onClick={() => void add(r, missing)}>{$t("experiments.add")}</button>
              </div>
            );
          })}
        </div>
      )}
      <button class="btn small" onClick={() => setPicking(true)}><Icon name="add" /> {$t("experiments.add_an_analysis")}</button>
      {picking && (
        <AnalysisPicker mode="experiment" fixedExperiment={exp.name}
          onPick={async (p) => { await add(p.item, p.missing); setPicking(false); }}
          onClose={() => setPicking(false)} />
      )}
    </div>
  );
}

/** Recording, budgets and caching of the runs' language model calls. */
function LlmSection({ llm, onChange }: { llm: LlmSettings; onChange: (l: LlmSettings) => void }) {
  const set = (patch: Partial<LlmSettings>) => onChange({ ...llm, ...patch });
  const num = (v: string) => { const n = Number(v); return v.trim() && n > 0 ? n : null; };
  const providers = ["anthropic", "openai", "google", "ollama"];
  return (
    <>
      <h3>{$t("experiments.language_model_calls")}</h3>
      <p class="muted">For models whose agents call a language model. Recorded calls can be replayed exactly, without network access; each worker then runs in its own NetLogo process.</p>
      <div class="form-grid">
        <label for="llm-record">{$t("experiments.recording")}</label>
        <div><label><input id="llm-record" type="checkbox" checked={llm.record} onChange={(e) => set({ record: (e.target as HTMLInputElement).checked })} /> {$t("experiments.record_every_call_with_its_run")}</label></div>
        <label for="llm-tokens">{$t("experiments.token_budget")}</label>
        <div><input id="llm-tokens" type="number" min={1} value={llm.maxTokens ?? ""} style="width: 120px" placeholder={$t("experiments.none")}
          onChange={(e) => set({ maxTokens: num((e.target as HTMLInputElement).value) })} />
          <span class="muted"> tokens; no further runs start once they are used</span></div>
        <label for="llm-cost">{$t("experiments.cost_budget")}</label>
        <div><input id="llm-cost" type="number" min={0} step="0.01" value={llm.maxCost ?? ""} style="width: 120px" placeholder={$t("experiments.none")}
          onChange={(e) => set({ maxCost: num((e.target as HTMLInputElement).value) })} />
          <span class="muted"> estimated from your price table (llm-prices.toml in Logos's configuration folder); not your bill</span></div>
        <label>{$t("experiments.calls_per_minute")}</label>
        <div style="display: flex; gap: 10px; flex-wrap: wrap">
          {providers.map((p) => (
            <label>{p} <input type="number" min={1} value={llm.callsPerMinute[p] ?? ""} style="width: 70px" placeholder={$t("experiments.any")}
              onChange={(e) => {
                const n = num((e.target as HTMLInputElement).value);
                const next = { ...llm.callsPerMinute };
                if (n) next[p] = Math.floor(n); else delete next[p];
                set({ callsPerMinute: next });
              }} /></label>
          ))}
        </div>
        <label for="llm-cache">{$t("experiments.cache")}</label>
        <div><label><input id="llm-cache" type="checkbox" checked={llm.cache} onChange={(e) => set({ cache: (e.target as HTMLInputElement).checked })} /> {$t("experiments.answer_identical_requests_within_the_experiment")}</label>
          <span class="muted"> (for development runs; off by default, and noted in each run record)</span></div>
      </div>
      {(llm.cache || llm.maxTokens || llm.maxCost || Object.keys(llm.callsPerMinute).length > 0) && !llm.record &&
        <p class="muted">{$t("experiments.budgets_the_cache_and_the_calls")}</p>}
    </>
  );
}

// ---- the run dashboard and results -------------------------------------------

/** After a run on the native engine stopped where NetLogo would not: why, and the
 *  experiment again on NetLogo, or that NetLogo is needed. */
function NetLogoRunOffer({ offer, name }: { offer: NetLogoOffer; name: string }) {
  const { text, canReopen } = offerText(offer, "experiment");
  return (
    <div class="disk-banner" role="alert">
      <span class="msg">{text}</span>
      {!canReopen && <span class="actions"><GetNetLogo note={false} /></span>}
      {canReopen && model.value && (
        <span class="actions">
          <button class="btn primary" onClick={async () => {
            const m = model.value!;
            const e = experiments.value?.find((x) => x.name === name);
            try {
              const id = await invoke<number>("experiment_run", {
                id: m.id, name, settings: e?.settings ?? { workers: 4, updatePlots: false, outputs: [] }, resume: null, replay: null, onNetlogo: true,
              });
              addActivity(`Ran ${name} on NetLogo after the native engine stopped`);
              openDoc({ id: `dash-${id}`, kind: "dashboard", runId: id, name });
            } catch (er) { showToast(errorText(er)); }
          }}>{$t("experiments.run_on_netlogo")}</button>
        </span>
      )}
    </div>
  );
}

/** The host's own line naming the engine, which the page says once in its own words. */
const isEngineLine = (line: string) => /^Runs on (the native engine|NetLogo)\b/.test(line);

function fmtTime(s: number): string {
  if (!Number.isFinite(s) || s < 0) return "–";
  const m = Math.floor(s / 60), sec = Math.round(s % 60);
  return m ? `${m} min ${sec} s` : `${sec} s`;
}

export function DashboardDoc({ runId, dir }: { runId: number; dir?: string }) {
  const [tab, setTab] = useState<"runs" | "results">("runs");
  const [v, setV] = useState<StudyView | null>(runId >= 0 ? studies.value[runId] ?? null : null);
  const [results, setResults] = useState<ResultsData | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const resultDir = runId < 0 ? dir : v?.outDir;
  // The clock between reports, so elapsed time and each run's time keep moving during a long
  // step.
  const [now, setNow] = useState(Date.now());
  const polledAt = useRef(Date.now());
  const seen = useRef(new Map<number, { reported: number; at: number }>());
  const lastStep = useRef({ sig: "", at: Date.now() });
  const [stoppingSince, setStoppingSince] = useState<number | null>(null);
  const going = !!v && ["starting", "running", "stopping"].includes(v.state);
  useEffect(() => {
    if (!going) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [going]);
  useEffect(() => {
    if (v?.state === "stopping") setStoppingSince((was) => was ?? Date.now());
    else setStoppingSince(null);
  }, [v?.state]);
  useEffect(() => {
    if (runId < 0) return;
    guardClose();
    let stop = false;
    const tick = async () => {
      try {
        const s = await invoke<StudyView>("study_status", { id: runId });
        if (stop) return;
        polledAt.current = Date.now();
        const sig = s.runs.filter((r) => r.status === "running").map((r) => `${r.run}:${r.steps}`).join(",");
        if (sig !== lastStep.current.sig) lastStep.current = { sig, at: Date.now() };
        setV(s);
        studies.value = { ...studies.value, [s.id]: s };
        if (["starting", "running", "stopping"].includes(s.state)) setTimeout(tick, 500);
      } catch { /* gone */ }
    };
    tick();
    return () => { stop = true; };
  }, [runId]);
  // The finished runs' results, read again as each run finishes while the sweep goes on.
  const finishedNow = v?.done ?? 0;
  useEffect(() => {
    if (!resultDir) return;
    if (runId >= 0 && v && !["finished", "stopped", "failed"].includes(v.state) && v.done === 0) return;
    invoke<ResultsData>("results_read", { dir: resultDir }).then(setResults).catch(() => setResults(null));
  }, [resultDir, v?.state, finishedNow]);

  // Estimated cost per run from the recorded calls and the price table.
  const [costs, setCosts] = useState<Record<number, number | null>>({});
  // A student's part: the runs and results, without Logos's engine, notebooks and folders.
  const student = useStudentView(experiments.value?.find((x) => x.name === (v?.name ?? results?.meta.experiment))?.settings.preset);
  useEffect(() => {
    if (!resultDir) return;
    invoke<{ runs: { run: number; cost: number | null }[] }>("llm_runs", { dir: resultDir })
      .then((r) => setCosts(Object.fromEntries(r.runs.map((x) => [x.run, x.cost]))))
      .catch(() => setCosts({}));
  }, [resultDir, v?.done]);
  if (runId >= 0 && !v) return <div class="doc-page"><p class="muted">{$t("experiments.starting")}</p></div>;
  const live = runId >= 0 && v ? v : null;
  const sinceReport = live && going ? Math.max(0, now - polledAt.current) / 1000 : 0;
  const rows: RunRow[] = live ? live.runs.map((r) => r.status === "running"
    ? { ...r, seconds: liveSeconds(r.run, r.seconds, now, seen.current) } : r) : (results?.runs ?? []).map((r) => ({
    run: r.run, settings: r.settings, status: r.reason === "Failed" || r.errors.length ? "failed" : "done",
    steps: r.steps, seconds: r.seconds, worker: r.record?.worker ?? null, errors: r.errors,
    llmCalls: r.record?.llm?.calls ?? null,
    llmTokens: r.record?.llm ? r.record.llm.inputTokens + r.record.llm.outputTokens : null, llmCost: costs[r.run] ?? null,
  }));
  const hasLlm = rows.some((r) => r.llmCalls != null) || !!live?.llm;
  // Calls are stored (to read in the call log and to replay) unless the run only counted tokens.
  const storesLlm = (results?.runs ?? []).some((r) => r.record?.llm && r.record.llm.mode !== "count")
    || (!!live?.llm && live.llm !== "count");
  const total = live ? live.total : results?.meta.run_count ?? rows.length;
  const done = live ? live.done : rows.length;
  const failed = live ? live.failed : rows.filter((r) => r.status === "failed").length;
  const elapsed = live ? live.elapsed + sinceReport : 0;
  const timeLimit = live?.timeLimit ?? 0;
  // From the steps the runs have made, the ones in progress too.
  const estimate = live && ["running", "starting"].includes(live.state)
    ? estimateLeft(rows, live.workers, timeLimit) : { seconds: NaN, atLeast: false };
  const remaining = estimate.seconds;
  const stopNow = live?.state === "stopping" && offerStopNow(stoppingSince, lastStep.current.at, now);
  const state = live ? live.state : results ? (rows.length >= total ? "finished" : "stopped") : "reading";
  const name = live?.name ?? results?.meta.experiment ?? "";
  // Show the variables that change between runs; the others are in each run's record.
  const allParams = rows[0]?.settings.map(([n]) => n) ?? [];
  const variedIdx = allParams.map((_, i) => i).filter((i) => new Set(rows.map((r) => r.settings[i]?.[1])).size > 1);
  const shownIdx = variedIdx.length ? variedIdx : allParams.map((_, i) => i).slice(0, 4);
  // Structural variants first, marked, then the parameters.
  const structural = experiments.value?.find((x) => x.name === name)?.settings.structural ?? [];
  shownIdx.sort((a, b) => Number(structural.includes(allParams[b])) - Number(structural.includes(allParams[a])));
  const params = shownIdx.map((i) => allParams[i]);
  const pick = (r: RunRow) => shownIdx.map((i) => r.settings[i] ?? ["", ""]);
  const running = rows.filter((r) => r.status === "running");
  // Steps are known once a run has reported some or ended.
  const showSteps = rows.some((r) => r.steps > 0 || r.status === "done" || r.status === "failed");
  const sel = rows.find((r) => r.run === selected);
  return (
    <div class="doc-page">
      <h2>{name} <span class="muted" style="font-weight: 400; font-size: 14px">{state}</span></h2>
      {params.some((p) => structural.includes(p)) && (
        <p class="small" role="note">Structural variants: {params.filter((p) => structural.includes(p)).map((p) => {
          const values = [...new Set(rows.map((r) => r.settings.find(([n]) => n === p)?.[1] ?? ""))];
          return `${p} (${values.map((v) => v.replace(/^"|"$/g, "")).join(", ")})`;
        }).join("; ")}. The other columns are parameters.</p>
      )}
      <div role="status" data-tour="run.progress">
        <span class="stat"><b>{done}</b><span>{$t("experiments.of_total_runs_done", { total: total })}</span></span>
        <span class="stat"><b class={failed ? "err" : ""}>{failed}</b><span>{$t("experiments.with_errors")}</span></span>
        <span class="stat"><b>{Math.max(0, total - done)}</b><span>{$t("experiments.remaining")}</span></span>
        {live && <span class="stat"><b>{fmtTime(elapsed)}</b><span>{$t("experiments.elapsed")}</span></span>}
        {live && estimate.overdue && <span class="stat" title={$t("experiments.a_run_in_progress_has_taken")}>
          <b>?</b><span>{$t("experiments.a_run_is_taking_longer")}</span></span>}
        {live && Number.isFinite(remaining) && <span class="stat" title={estimate.atLeast ? "The runs end on a stop condition, so a run in progress may take longer" : "From the steps the runs have made so far"}>
          <b>{estimate.atLeast ? "≥ " : ""}{fmtTime(remaining)}</b><span>{$t("experiments.estimated_left")}</span></span>}
      </div>
      <div class="bar" role="progressbar" aria-valuemin={0} aria-valuemax={total} aria-valuenow={done} aria-label={$t("experiments.runs_done")}>
        <span style={{ width: `${total ? (100 * done) / total : 0}%` }} />
      </div>
      <div class="actions" style="margin: 10px 0">
        {live && ["running", "starting"].includes(live.state) && (
          <button class="btn" onClick={() => invoke("study_stop", { id: live.id }).catch((e) => showToast(errorText(e)))}>
            <Icon name="stop" /> {$t("experiments.stop")}
          </button>
        )}
        {live?.state === "stopping" && <span class="muted small" role="status">
          {live.stoppedNow ? "Stopping now…" : "Stopping: the runs in progress stop at the end of their step."}</span>}
        {stopNow && !live?.stoppedNow && (
          <button class="btn danger" data-tour="run.stop-now"
            title={$t("experiments.ends_the_runs_in_progress_at")}
            onClick={() => invoke("study_stop_now", { id: live!.id }).catch((e) => showToast(errorText(e)))}>
            {$t("experiments.stop_now_the_runs_in_progress")}
          </button>
        )}
        {live?.stoppedNow && state === "stopped" && <span class="muted small" role="status">{$t("experiments.stopped_now_the_runs_that_were")}</span>}
        {state === "stopped" && resultDir && model.value && (
          <button class="btn primary" onClick={async () => {
            const m = model.value!;
            const e = experiments.value?.find((x) => x.name === name);
            try {
              const id = await invoke<number>("experiment_run", { id: m.id, name, settings: e?.settings ?? { workers: 4, updatePlots: false, outputs: [] }, resume: resultDir, replay: null });
              openDoc({ id: `dash-${id}`, kind: "dashboard", runId: id, name });
            } catch (er) { showToast(errorText(er)); }
          }}>{$t("experiments.resume")}</button>
        )}
        {resultDir && storesLlm && !student && (
          <button class="btn" onClick={() => openDoc({ id: `calls-${resultDir}`, kind: "calllog", dir: resultDir, run: selected ?? rows[0]?.run ?? 1, name })}>
            {$t("experiments.llm_call_log")}
          </button>
        )}
        {resultDir && storesLlm && state !== "running" && state !== "starting" && model.value && !student && (
          <button class="btn" title={$t("experiments.run_the_recorded_runs_again_answering")}
            onClick={async () => {
              const m = model.value!;
              try {
                const id = await invoke<number>("experiment_run", { id: m.id, name, settings: { workers: live?.workers ?? 1, updatePlots: false, outputs: [], llm: NO_LLM }, resume: null, replay: resultDir });
                openDoc({ id: `dash-${id}`, kind: "dashboard", runId: id, name });
              } catch (er) { showToast(errorText(er)); }
            }}>{$t("experiments.replay")}</button>
        )}
        {resultDir && model.value && !student && (
          <>
            {/* A new notebook beside the model, named after the experiment: no Save As first. */}
            <button class="btn" data-tour="run.notebook" title={$t("experiments.makes_a_notebook_beside_the_model")} onClick={async () => {
              const m = model.value!;
              try {
                const st = await invoke<{ view: { path: string } }>("notebook_from_results", {
                  id: m.id, resultsDir: resultDir, notebookPath: inModelFolder(m.path, `${name || "results"} analysis.ipynb`),
                  append: false, kernel: "python", fresh: true,
                });
                openDoc({ id: `nb-${st.view.path}`, kind: "notebook", path: st.view.path });
                showToast(`Made ${st.view.path.split(/[\\/]/).pop()} beside the model`);
              } catch (er) { showToast(errorText(er)); }
            }}>{$t("experiments.open_in_new_notebook")}</button>
            <button class="btn" onClick={async () => {
              const m = model.value!;
              const picked = await openDialog({
                multiple: false,
                defaultPath: inModelFolder(m.path, ""),
                filters: [{ name: "Jupyter notebook", extensions: ["ipynb"] }],
              });
              if (typeof picked !== "string") return;
              try {
                const st = await invoke<{ view: { path: string } }>("notebook_from_results", {
                  id: m.id, resultsDir: resultDir, notebookPath: picked, append: true, kernel: "python",
                });
                openDoc({ id: `nb-${st.view.path}`, kind: "notebook", path: st.view.path });
              } catch (er) { showToast(errorText(er)); }
            }}>{$t("experiments.append_to_notebook")}</button>
          </>
        )}
        {resultDir && !student && <>
          <button class="btn" onClick={() => revealItemInDir(resultDir).catch(() => {})}>{$t("experiments.open_results_folder")}</button>
          <span class="muted mono" style="font-size: 12px">{resultDir}</span>
        </>}
      </div>
      {live?.replayResult && <p class={live.replayResult === "identical" ? "ok" : "err"} role="status">
        Replay: {live.replayResult === "identical" ? "every run gave the recorded results (identical)" : live.replayResult}</p>}
      {live?.engine && !student && (
        <p class="muted small" role="status">
          {runsOnText(live.engine, live.engineNote, project.value?.engineLabel)}
        </p>
      )}
      {live?.netlogoOffer && !student && <NetLogoRunOffer offer={live.netlogoOffer} name={name} />}
      {!student && live?.engineLog?.filter((line) => !isEngineLine(line)).map((line) => <p class="muted small" role="status">{line}</p>)}
      {!student && <MeasuringLine view={live} results={results} />}
      {live?.error && <p class="err" style="white-space: pre-wrap">{live.error}</p>}
      {live && running.length > 0 && (
        <>
          <h3>{student ? "Running" : "Workers"}</h3>
          <p class="muted" style="margin: 0 0 4px; font-size: 12px">Runs in progress{showSteps ? ", with the steps each has made" : ""}.</p>
          <table class="grid-table">
            <thead><tr><th>{$t("experiments.run")}</th>{params.map((p) => <th>{p}</th>)}{showSteps && <th>{$t("experiments.steps")}</th>}<th>{$t("experiments.time")}</th></tr></thead>
            <tbody>{running.map((r) => <tr><td>{r.run}</td>{pick(r).map(([, x]) => <td class="mono">{x}</td>)}
              {showSteps && <td>{r.steps || ""}{timeLimit > 0 && r.steps > 0 ? ` of ${timeLimit}` : ""}</td>}<td>{fmtTime(r.seconds)}</td></tr>)}</tbody>
          </table>
        </>
      )}
      {state === "finished" && !going && results?.runs.length && tab === "runs" && (
        <div class="card" role="status" style="margin-top: 10px; display: flex; gap: 10px; align-items: center">
          <span style="flex: 1">{resultsReadyText(name, results.runs.length, results.runs.filter((r) => r.reason === "Failed" || r.errors.length).length)}</span>
          <button class="btn primary" onClick={() => setTab("results")}>{$t("experiments.show_the_results")}</button>
        </div>
      )}
      <div class="subtabs" role="tablist" style="margin-top: 14px; padding: 0">
        <button role="tab" aria-selected={tab === "runs"} onClick={() => setTab("runs")}>{$t("experiments.runs_2")}</button>
        <button role="tab" data-tour="run.results" aria-selected={tab === "results"} onClick={() => setTab("results")} disabled={!results?.runs.length}
          title={results?.runs.length && going ? "The runs finished so far" : undefined}>Results{going && results?.runs.length ? ` (${results.runs.length} so far)` : ""}</button>
      </div>
      {tab === "runs" ? (
        <div style="display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 1fr); gap: 14px; margin-top: 8px">
          <div style="overflow: auto; max-height: 460px" data-tour="run.runs">
            <table class="grid-table" aria-label={$t("experiments.runs_2")}>
              <thead><tr><th>{$t("experiments.run")}</th>{params.map((p) => <th class={structural.includes(p) ? "structural-col" : undefined} title={structural.includes(p) ? "Structural variant" : undefined}>{p}</th>)}<th>{$t("experiments.status")}</th>{showSteps && <th>{$t("experiments.steps")}</th>}<th>{$t("experiments.time")}</th>
                {hasLlm && <><th>{$t("experiments.llm_calls")}</th><th>{$t("experiments.tokens")}</th><th>{$t("experiments.cost")}</th></>}</tr></thead>
              <tbody>
                {rows.map((r) => (
                  <tr class={`clickable${selected === r.run ? " selected" : ""}`} onClick={() => setSelected(r.run)} tabIndex={0}
                    onKeyDown={(e) => { if (e.key === "Enter") setSelected(r.run); }}>
                    <td>{r.run}</td>
                    {pick(r).map(([, x]) => <td class="mono">{x}</td>)}
                    <td class={r.status === "failed" ? "err" : r.status === "running" ? "" : r.status === "done" ? "ok" : "muted"}>
                      {r.status === "failed" ? "✕ errors" : r.status === "running" ? "● running" : r.status}
                    </td>
                    {showSteps && <td>{r.steps || (r.status === "done" ? "0" : "")}</td>}
                    <td>{r.seconds ? (r.status === "running" ? fmtTime(r.seconds) : `${r.seconds.toFixed(1)} s`) : ""}</td>
                    {hasLlm && <><td>{r.llmCalls ?? ""}</td><td>{r.llmTokens ?? ""}</td><td>{r.llmCost != null ? `≈${r.llmCost.toFixed(r.llmCost < 0.01 ? 4 : 2)}` : ""}</td></>}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <RunRecord row={sel} results={results} dir={resultDir} name={name} />
        </div>
      ) : results && <>
        {going && <p class="muted small" role="status">{$t("experiments.the_count_of_total_runs_finished", { count: results.runs.length, total: total })}</p>}
        {resultDir && !going && <SummaryView dir={resultDir} name={name} />}
        {state === "finished" && !student && <NextStep data={results} name={name} />}
        <ResultsView data={results} varied={params} structural={structural} />
      </>}
    </div>
  );
}

/** Whether measuring changes a run, from the run in progress or the results' record. */
function MeasuringLine({ view, results }: { view: StudyView | null | undefined; results: ResultsData | null }) {
  const sentence = view?.measuringSentence ?? results?.measuringSentence;
  const outcome = view?.measuring?.outcome ?? results?.meta.measuring?.outcome;
  if (!sentence) return null;
  return <p class={outcome === "failed" ? "err" : "muted small"} role="status">{sentence}</p>;
}

interface ResultsData {
  meta: { experiment: string; run_count: number; variables: string[]; metrics: string[]; created: string; measuring?: { outcome: string } | null };
  /** The rows are the finished runs', read before the Parquet file is written. */
  partial?: boolean;
  /** Whether measuring changes a run, as a sentence, when it was checked. */
  measuringSentence?: string | null;
  columns: string[];
  rows: (number | string | null)[][];
  /** Each run's last row, from every row. */
  finals?: (number | string | null)[][];
  /** Every run's rows for the chart, thinned to `chartPerRun` steps a run when there are many. */
  chartRows?: (number | string | null)[][];
  chartPerRun?: number | null;
  totalRows: number;
  /** The data check of the input files these runs read, when it flags something. */
  inputChecks?: InputCheck[];
  runs: { run: number; steps: number; seconds: number; reason: string; settings: [string, string][]; errors: string[];
    record?: { worker?: number; random_seed?: string | null; started?: string; ended?: string; provenance?: unknown;
      seed?: number | null; llm?: { mode: string; calls: number; inputTokens: number; outputTokens: number; caching: boolean;
        cachedCalls?: number; replayOf?: string | null } | null } | null }[];
  /** How often the language model agents' decisions agreed with a baseline, once the notebook
   * analysis has measured it: the experiment's lines and each run's. */
  llmAgreement?: { agentType?: string | null; decisions: number; lines: string[]; byRun: Record<string, string[]> } | null;
}

function RunRecord({ row, results, dir, name }: { row?: RunRow; results: ResultsData | null; dir?: string; name: string }) {
  if (!row) return <div class="card"><p class="muted" style="margin: 0">{$t("experiments.select_a_run_to_see_its")}</p></div>;
  const saved = results?.runs.find((r) => r.run === row.run);
  const rec = saved?.record;
  const llm = rec?.llm;
  const agreement = results?.llmAgreement?.byRun[String(row.run)] ?? [];
  return (
    <div class="card" aria-label={`Run ${row.run}`}>
      <h3 style="margin-top: 0">{$t("experiments.run_run", { run: row.run })}</h3>
      <dl class="kv">
        {row.settings.map(([n, v]) => <><dt>{n}</dt><dd>{v}</dd></>)}
        <dt>{$t("experiments.steps")}</dt><dd>{row.steps}</dd>
        <dt>{$t("experiments.time")}</dt><dd>{row.seconds.toFixed(2)} s</dd>
        {row.worker != null && <><dt>{$t("experiments.worker")}</dt><dd>{row.worker}</dd></>}
        {rec?.random_seed && <><dt>random-seed</dt><dd>{rec.random_seed}</dd></>}
        {rec?.started && <><dt>{$t("experiments.started")}</dt><dd>{rec.started}</dd></>}
        {rec?.ended && <><dt>{$t("experiments.ended")}</dt><dd>{rec.ended}</dd></>}
      </dl>
      {row.errors.length > 0 && (
        <>
          <h3>{$t("experiments.errors")}</h3>
          <ul class="findings err">{row.errors.map((e) => <li>{e}</li>)}</ul>
        </>
      )}
      {llm && llm.calls > 0 && (
        // The three problems of generative ABM, answered for this run: replication (the
        // recording), the black box (each prompt and answer) and validation (agreement).
        <>
          <h3>{$t("experiments.language_model_calls")}</h3>
          <dl class="kv">
            <dt>{$t("experiments.calls")}</dt><dd>{llm.calls}, {llm.inputTokens + llm.outputTokens} tokens{llm.cachedCalls ? `, ${llm.cachedCalls} from the cache` : ""}</dd>
            <dt>{$t("experiments.replication")}</dt><dd>{llm.mode === "replay"
              ? `Answered from the recording${llm.replayOf ? ` in ${llm.replayOf}` : ""}, without network access`
              : llm.mode === "count"
                ? "Calls and tokens counted, not stored: this run can't be replayed. Record it to replay or publish it"
                : "Every call and its answer recorded: the run can be replayed without network access"}</dd>
            <dt>{$t("experiments.agreement")}</dt><dd>{agreement.length
              ? agreement.map((l) => <div>{l}</div>)
              : <span class="muted">{$t("experiments.not_measured_the_notebook_analysis_agents")}</span>}</dd>
          </dl>
          {dir && (
            <button class="btn small" title={$t("experiments.each_call_s_prompt_and_answer")}
              onClick={() => openDoc({ id: `calls-${dir}`, kind: "calllog", dir, run: row.run, name })}>{$t("experiments.its_prompts_and_answers")}</button>
          )}
        </>
      )}
      {rec?.provenance != null && (
        <details style="margin-top: 8px"><summary>{$t("experiments.provenance")}</summary>
          <pre class="log">{JSON.stringify(rec.provenance, null, 2)}</pre></details>
      )}
    </div>
  );
}

/** The chart's palette, as theme tokens; a value's color is `PALETTE[i % length]`. */
const PALETTE = ["--syn-number", "--syn-string", "--syn-keyword", "--syn-procedure", "--accent", "--ok", "--warning", "--error"];
/** A color on the low-to-high scale, blue to orange, readable on light and dark themes. */
const scaleColor = (t: number) => `hsl(${Math.round(225 - 195 * Math.min(1, Math.max(0, t)))} 70% 52%)`;

function drawChart(c: HTMLCanvasElement, plan: ChartPlan) {
  const rect = c.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  c.width = Math.floor(rect.width * dpr); c.height = Math.floor(rect.height * dpr);
  const ctx = c.getContext("2d")!;
  ctx.scale(dpr, dpr);
  const css = getComputedStyle(document.documentElement);
  const tok = (n: string) => css.getPropertyValue(n).trim();
  const palette = PALETTE.map(tok);
  ctx.clearRect(0, 0, rect.width, rect.height);
  ctx.font = "12px sans-serif";
  if (plan.kind === "empty") {
    ctx.fillStyle = tok("--text-muted");
    ctx.fillText(plan.why, 50, 30);
    return;
  }
  const colorOf = (group: string) => {
    const at = colorIndex(plan.coloring, group);
    return "scale" in at ? scaleColor(at.scale) : palette[at.palette % palette.length];
  };
  const ys = plan.kind === "boxes" ? plan.boxes.flatMap((b) => b.values) : plan.series.flatMap((s) => s.points.map((p) => p[1]));
  const yTicks = niceTicks(Math.min(...ys), Math.max(...ys));
  const [y0, y1] = [Math.min(yTicks[0], ...ys), Math.max(yTicks[yTicks.length - 1], ...ys)];
  // The x axis: numbers for lines and points, a slot per value for boxes.
  const xs = plan.kind === "boxes" ? [] : plan.series.flatMap((s) => s.points.map((p) => p[0]));
  const xTicks = plan.kind === "boxes" ? [] : niceTicks(Math.min(...xs), Math.max(...xs), 6);
  const [x0, x1] = plan.kind === "boxes" ? [0, 1] : [Math.min(...xs), Math.max(...xs)];
  const labels = plan.kind === "boxes" ? plan.boxes.map((b) => b.label) : [];
  const widest = Math.max(0, ...labels.map((l) => ctx.measureText(l).width));
  const yTickWidth = Math.max(...yTicks.map((v) => ctx.measureText(String(v)).width));
  const L = Math.ceil(yTickWidth) + 30, R = 14, T = 10;
  const slot = labels.length ? (rect.width - L - R) / labels.length : 0;
  const turned = widest > slot - 6;
  const B = turned ? Math.min(110, 34 + widest * 0.7) : 40;
  const W = rect.width - L - R, H = rect.height - T - B;
  const sx = (v: number) => L + (x1 === x0 ? W / 2 : ((v - x0) / (x1 - x0)) * W);
  const sy = (v: number) => T + H - (y1 === y0 ? H / 2 : ((v - y0) / (y1 - y0)) * H);
  // Grid lines and ticks.
  ctx.fillStyle = tok("--text-muted"); ctx.strokeStyle = tok("--border"); ctx.lineWidth = 1;
  ctx.textBaseline = "middle"; ctx.textAlign = "right";
  for (const v of yTicks) {
    ctx.globalAlpha = 0.6; ctx.beginPath(); ctx.moveTo(L, sy(v)); ctx.lineTo(L + W, sy(v)); ctx.stroke(); ctx.globalAlpha = 1;
    ctx.fillText(String(v), L - 5, sy(v));
  }
  ctx.textBaseline = "top"; ctx.textAlign = "center";
  for (const v of xTicks) if (v >= x0 && v <= x1) ctx.fillText(String(v), sx(v), T + H + 5);
  ctx.strokeStyle = tok("--control-border");
  ctx.beginPath(); ctx.moveTo(L, T); ctx.lineTo(L, T + H); ctx.lineTo(L + W, T + H); ctx.stroke();
  // Axis titles: the x variable below, the metric along the y axis.
  const fit = (s: string, room: number) => {
    if (ctx.measureText(s).width <= room) return s;
    let t = s;
    while (t.length > 1 && ctx.measureText(t + "…").width > room) t = t.slice(0, -1);
    return t + "…";
  };
  ctx.textBaseline = "bottom";
  ctx.fillText(fit(plan.xLabel, W), L + W / 2, rect.height - 2);
  ctx.save(); ctx.translate(12, T + H / 2); ctx.rotate(-Math.PI / 2); ctx.textBaseline = "middle";
  ctx.fillText(fit(plan.yLabel, H), 0, 0); ctx.restore();
  if (plan.kind === "boxes") {
    plan.boxes.forEach((b, i) => {
      const cx = L + slot * (i + 0.5), half = Math.min(28, slot * 0.3);
      const color = colorOf(b.label);
      const s = b.stats;
      ctx.strokeStyle = color; ctx.lineWidth = 1.5;
      ctx.beginPath(); ctx.moveTo(cx, sy(s.min)); ctx.lineTo(cx, sy(s.q1)); ctx.moveTo(cx, sy(s.q3)); ctx.lineTo(cx, sy(s.max));
      ctx.moveTo(cx - half / 2, sy(s.min)); ctx.lineTo(cx + half / 2, sy(s.min)); ctx.moveTo(cx - half / 2, sy(s.max)); ctx.lineTo(cx + half / 2, sy(s.max));
      ctx.stroke();
      ctx.fillStyle = color; ctx.globalAlpha = 0.25;
      ctx.fillRect(cx - half, sy(s.q3), 2 * half, Math.max(1, sy(s.q1) - sy(s.q3)));
      ctx.globalAlpha = 1;
      ctx.strokeRect(cx - half, sy(s.q3), 2 * half, Math.max(1, sy(s.q1) - sy(s.q3)));
      ctx.lineWidth = 2.5; ctx.beginPath(); ctx.moveTo(cx - half, sy(s.median)); ctx.lineTo(cx + half, sy(s.median)); ctx.stroke();
      ctx.fillStyle = tok("--text-muted");
      if (turned) {
        ctx.save(); ctx.translate(cx, T + H + 6); ctx.rotate(-Math.PI / 5); ctx.textAlign = "right"; ctx.textBaseline = "middle";
        ctx.fillText(fit(b.label, B / 0.6), 0, 0); ctx.restore();
      } else { ctx.textAlign = "center"; ctx.textBaseline = "top"; ctx.fillText(b.label, cx, T + H + 5); }
    });
    return;
  }
  ctx.globalAlpha = plan.series.length > 12 ? 0.6 : 1;
  for (const s of plan.series) {
    ctx.strokeStyle = ctx.fillStyle = colorOf(s.group);
    if (plan.kind === "lines" && s.points.length > 1) {
      ctx.beginPath();
      s.points.forEach(([a, b], j) => (j ? ctx.lineTo(sx(a), sy(b)) : ctx.moveTo(sx(a), sy(b))));
      ctx.lineWidth = 1.5; ctx.stroke();
    } else {
      for (const [a, b] of s.points) { ctx.beginPath(); ctx.arc(sx(a), sy(b), 3, 0, Math.PI * 2); ctx.fill(); }
    }
  }
  ctx.globalAlpha = 1;
}

function ChartLegend({ plan }: { plan: ChartPlan }) {
  if (plan.kind === "empty" || plan.coloring.kind === "none") return null;
  const c = plan.coloring;
  if (c.kind === "scale") {
    return (
      <div class="chart-legend" aria-label={`Colors: ${c.variable} from ${c.min} to ${c.max}`}>
        <span class="mono">{c.variable}</span>
        <span>{+c.min.toPrecision(6)}</span>
        <span class="chart-scale" style={{ background: `linear-gradient(to right, ${[0, 0.25, 0.5, 0.75, 1].map(scaleColor).join(", ")})` }} />
        <span>{+c.max.toPrecision(6)}</span>
      </div>
    );
  }
  const counts = new Map<string, number>();
  if (plan.kind === "boxes") for (const b of plan.boxes) counts.set(b.label, b.values.length);
  else for (const s of plan.series) counts.set(s.group, (counts.get(s.group) ?? 0) + 1);
  const unit = plan.kind === "lines" && !plan.yLabel.endsWith("(mean of the runs)") ? "run" : plan.kind === "boxes" ? "run" : "";
  return (
    <div class="chart-legend" aria-label={`Colors by ${c.variable}`}>
      <span class="mono">{c.variable}</span>
      {c.values.map((v, i) => (
        <span class="chart-key">
          <span class="chart-swatch" style={{ background: `var(${PALETTE[i % PALETTE.length]})` }} />
          {v}{unit && counts.get(v) ? <span class="muted"> ({counts.get(v)} {unit}{counts.get(v) === 1 ? "" : "s"})</span> : null}
        </span>
      ))}
    </div>
  );
}

/** After a one-at-a-time or grid experiment: a Sobol or Morris experiment over the variables it
 * varied, as a copy of it, with the runs per setting these runs say a setting needs. */
function NextStep({ data, name }: { data: ResultsData; name: string }) {
  const [busy, setBusy] = useState(false);
  const e = experiments.value?.find((x) => x.name === name);
  if (!e || (e.settings.design && e.settings.design.method !== "factorial")) return null;
  const swept = e.variables.filter(([, v]) => v.length > 1);
  const vars = oatOrGrid(swept.map(([n, v]) => ({ name: n, values: v })));
  if (!vars) return null;
  const replicate = swept.find(([n]) => isReplicate(n));
  const k = replicate?.[1].length ?? 1;
  const others = swept.filter(([n]) => !isReplicate(n) && !vars.some((v) => v.name === n)).reduce((a, [, v]) => a * v.length, 1);
  // The runs a setting needs, from the metric that needs the most.
  const finals = data.finals ?? [];
  const needs = data.meta.metrics.map((m) => replicatesNeeded(finalsByCombination(data.columns, finals, m, swept.map(([n]) => n))));
  const need = needs.reduce((a, b) => (b.runs > a.runs ? b : a), { runs: 0, settled: true, had: 0 });
  const perSetting = need.runs || 10;
  const unsettled = needs.some((n) => !n.settled);
  const names = vars.map((v) => v.name).join(" and ");
  const create = async (method: Next) => {
    const plan = planNext(method, vars.length, perSetting, k, others);
    const taken = new Set((experiments.value ?? []).map((x) => x.name));
    let to = `${name} ${method}`;
    for (let i = 2; taken.has(to); i++) to = `${name} ${method} ${i}`;
    setBusy(true);
    try {
      if (!(await editExperiment({ op: "duplicate", name, newName: to }, `Copied experiment ${name} to ${to} for a ${method === "sobol" ? "Sobol" : "Morris"} design`))) return;
      await editExperiment({ op: "attr", name: to, attr: "repetitions", value: String(plan.repetitions) }, `Set repetitions of ${to} to ${plan.repetitions}`);
      const design: DesignSettings = {
        method, samples: plan.samples, seed: 42, secondOrder: false, levels: 4, table: [],
        ranges: vars.map((v) => ({ name: v.name, min: v.min, max: v.max })),
      };
      await invoke("experiment_save_settings", { id: model.value!.id, name: to, settings: { ...e.settings, design } });
      await refreshExperiments();
      openDoc({ id: `exp-${to}-${Date.now()}`, kind: "experiment", name: to });
    } catch (er) { showToast(errorText(er)); } finally { setBusy(false); }
  };
  const sobol = planNext("sobol", vars.length, perSetting, k, others);
  const morris = planNext("morris", vars.length, perSetting, k, others);
  return (
    <div class="card next-step" role="note" data-tour="run.next">
      <strong>{$t("experiments.next_how_much_each_variable_matters")}</strong>
      <p class="small">
        This experiment varied {names} over a {vars.length === 1 ? "range, one value at a time" : "grid"}. A Sobol design
        says how much of each metric's variance each variable explains, interactions included; Morris screens which
        variables matter at all, in fewer runs. Either is made as a copy of this experiment, over the same ranges; add
        other variables' ranges under Design.
      </p>
      <p class="small">
        {need.runs
          ? <>From these runs, a setting needs about <strong>{perSetting}</strong> runs: the coefficient of variation of every metric's
              final value settles within 0.01 by then{unsettled ? `, though in some combinations only near their last run (of ${need.had}), so more runs would confirm it` : ""}.</>
          : <>These runs don't say how many runs a setting needs (fewer than 3 per combination), so the copy uses {perSetting}.</>}
      </p>
      <div class="actions">
        <button class="btn small" disabled={busy} onClick={() => void create("sobol")}>{$t("experiments.set_up_a_sobol_experiment_tolocalestring", { n: sobol.runs.toLocaleString() })}</button>
        <button class="btn small" disabled={busy} onClick={() => void create("morris")}>{$t("experiments.set_up_a_morris_experiment_tolocalestring", { n: morris.runs.toLocaleString() })}</button>
      </div>
    </div>
  );
}

function ResultsView({ data, varied, structural = [] }: { data: ResultsData; varied: string[]; structural?: string[] }) {
  const metrics = data.meta.metrics;
  const [metric, setMetric] = useState(metrics[0] ?? "");
  // The chart draws every run: the host's rows for it, else the table's first rows.
  const chart = { columns: data.columns, rows: data.chartRows?.length ? data.chartRows : data.rows, finals: data.finals };
  // With measurements only at the end of each run, a varied variable is the useful x axis.
  const steps = new Set(chart.rows.map((r) => r[data.columns.indexOf("[step]")])).size;
  const [x, setX] = useState(steps > data.runs.length || varied.length === 0 ? "[step]" : varied[0]);
  const swept = data.meta.variables.filter((v) => varied.includes(v));
  // A structural variant colors the runs first.
  const [colorBy, setColorBy] = useState<string>(() => swept.find((v) => structural.includes(v)) ?? defaultColorBy(chart, swept) ?? "");
  const [mean, setMean] = useState(false);
  const ref = useRef<HTMLCanvasElement>(null);
  // A monitor's label names the metric, as the summary does.
  const label = (r: string) => monitorsOf(model.value?.widgets ?? []).find((w) => sameCode(w.reporter, r))?.label || r;
  const plan = planChart(chart, metric, x, colorBy || null, mean, label(metric));
  useEffect(() => {
    if (ref.current) drawChart(ref.current, plan);
  }, [data, metric, x, colorBy, mean]);
  const note = chartNote(chart, x, data.runs.length, data.chartPerRun ?? null);
  const xs = ["[step]", ...data.meta.variables];
  return (
    <div style="margin-top: 8px">
      <InputChecksNote checks={data.inputChecks ?? []} />
      <div class="actions">
        <label>{$t("experiments.metric")} <select value={metric} onChange={(e) => setMetric((e.target as HTMLSelectElement).value)}>
          {metrics.map((m) => <option value={m} title={m}>{label(m)}</option>)}</select></label>
        <label>{$t("experiments.against")} <select value={x} onChange={(e) => setX((e.target as HTMLSelectElement).value)}>
          {xs.map((m) => <option value={m}>{m === "[step]" ? "step (a line per run)" : `${m} (final values)`}</option>)}</select></label>
        {plan.kind !== "boxes" && (
          <label>{$t("experiments.color_by")} <select value={colorBy} onChange={(e) => setColorBy((e.target as HTMLSelectElement).value)}>
            <option value="">{$t("experiments.nothing")}</option>
            {swept.map((v) => <option value={v}>{v}</option>)}</select></label>
        )}
        {x === "[step]" && (
          <label><input type="checkbox" checked={mean} onChange={(e) => setMean((e.target as HTMLInputElement).checked)} />
            {colorBy ? ` one line per ${colorBy} value (mean of its runs)` : " one line, the mean of the runs"}</label>
        )}
      </div>
      <canvas ref={ref} style="width: 100%; height: 320px; margin-top: 8px" role="img"
        aria-label={`${label(metric)} against ${x === "[step]" ? "step" : x}, ${data.runs.length} runs`} />
      <ChartLegend plan={plan} />
      {note && <p class="muted small" role="note">{note}</p>}
      <h3>{$t("experiments.table")} <span class="muted" style="font-weight: 400">({data.totalRows} rows{data.totalRows > data.rows.length ? `, first ${data.rows.length} shown` : ""}; {data.partial ? "the finished runs" : "results.parquet"})</span></h3>
      <div style="overflow: auto; max-height: 360px">
        <table class="grid-table">
          <thead><tr>{data.columns.map((c) => <th class="mono">{c}</th>)}</tr></thead>
          <tbody>{data.rows.slice(0, 300).map((r) => <tr>{r.map((v) => <td class="mono">{v === null ? "" : typeof v === "number" ? +v.toPrecision(8) : v}</td>)}</tr>)}</tbody>
        </table>
      </div>
    </div>
  );
}
