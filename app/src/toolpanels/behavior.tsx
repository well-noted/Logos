// The Agent behavior editor: choose a decision rule from the behavioral
// literature for a breed, how agents find their peers, and the options they choose between;
// preview the generated NetLogo and the model change; apply it as one undo step; add the
// calls to setup and go; set up a tournament that compares rules on the same seeds; and rename
// a model's `logos-` library names.
//
// The settings types follow `behavior.toml`, whose keys are snake_case.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { Icon } from "../icons";
import { ElementList, LineDiff } from "../editor/diffview";
import type { Change, DiffLine } from "../assistant/approvals";
import { addActivity, applyCode, behaviorDrafts, model, notApplied, openDoc, saveCopyThenRetry } from "../state";
import { applyNote, applySummary, breedVariables, suggestPayoff, wiringPlan, type Place } from "./behaviordefaults";
import { PanelError } from "./writedenied";
import { reloadFromDisk } from "../project/recovery";
import { refreshExperiments } from "../experiments/panel";
import { LearnMore, PickBanner, usePick } from "../library/pick";

interface SliderSpec { name: string; min: number; max: number; default: number; step: number }

interface ParadigmDesc {
  id: string;
  label: string;
  reference: string;
  description: string;
  breedOwnVars: string[];
  sliders: SliderSpec[];
}

interface TopologyDesc { id: string; label: string; description: string; sliders: SliderSpec[] }

interface Catalog { paradigms: ParadigmDesc[]; topologies: TopologyDesc[] }

interface ActionOption {
  name: string;
  utility: string;
  probability?: string;
  attitude?: string;
  norm?: string;
  control?: string;
}

interface BreedBehavior {
  paradigm: string;
  topology: string;
  options: ActionOption[];
  payoff_reporter: string;
  satisfaction_reporter?: string;
  uncertainty_reporter?: string;
  reference_adaptation?: number;
  parameters?: Record<string, number>;
  enabled_paradigms?: string[];
  heterogeneous_shares?: Record<string, number>;
  paradigm_switch_rate?: number | null;
  /** Further decisions, each with its own options, decided by the same paradigm. */
  decisions?: Decision[];
}

/** A further decision of a breed: its own options and payoff, decided by the breed's paradigm
 * with its own memory. */
interface Decision { name: string; options: ActionOption[]; payoff_reporter?: string | null }

/** A decision's name as the generated code writes it, as the generator's `sanitize_ident`. */
export function decisionSlug(name: string): string {
  const out = [...name].map((c) => (/[A-Za-z0-9_?-]/.test(c) ? c.toLowerCase() : /\s/.test(c) ? "-" : "")).join("");
  return out || "opt";
}

interface Settings { breeds: Record<string, BreedBehavior> }

interface Wiring { initIn: string[]; decideIn: string[]; observeIn: string[]; hasSetup: boolean; hasGo: boolean }

/** The names the model calls a breed's decision by. */
interface BreedNames { init: string; decide: string; observe: string; paradigm: string; action: string }

interface EditorState {
  present: boolean;
  included: boolean;
  settings: Settings;
  wiring: Wiring;
  requiredSliders: SliderSpec[];
  observerReporters: string[];
  breeds: string[];
  /** The model uses the library's `logos-...` names. */
  legacy: boolean;
  /** The libraries whose `logos-...` names the model has ("behavior", "ecology"), renamed together. */
  renamable: string[];
  /** The settings file and the generated code's file. */
  files: [string, string];
  names: Record<string, BreedNames>;
  replicate: string;
  /** Whether the model's library names have been renamed and can be undone. */
  renamed: boolean;
}

interface RenamePreview {
  names: Record<string, string>;
  change: Change;
  files: { path: string; added: boolean; lines: DiffLine[] }[];
  skipped: string[];
  left: string[];
}

/** A breed's names: the model's, or for a breed with no rule yet the ones it will get. */
function namesOf(st: EditorState, breed: string): BreedNames {
  const p = st.legacy ? "logos-" : "";
  return st.names[breed] ?? {
    init: `${p}init-${breed}-behavior`, decide: `${p}decide-${breed}`, observe: `${p}observe-${breed}-outcome`,
    paradigm: `${p}${breed}-paradigm`, action: `${p}action`,
  };
}

interface Preview { nls: string; change: Change; addedWidgets: string[] }

interface TournamentResult {
  experiment: string;
  sweptParadigms: string[];
  metrics: string[];
  analyses: { kind: string; reason?: string }[];
  runs: number;
}

const NEW_BREED: BreedBehavior = {
  paradigm: "random-utility",
  topology: "moore-radius",
  options: [{ name: "cooperate", utility: "1.0" }, { name: "defect", utility: "0.5" }],
  payoff_reporter: "0",
};

/** The settings a breed with no rule yet starts from: the example options, and a payoff taken from the
 *  breed's own variables in the model's code when one looks like a gain (otherwise 0). */
function startingConfig(code: string | undefined, breed: string): BreedBehavior {
  const pay = suggestPayoff(breedVariables(code ?? "", breed));
  return pay ? { ...NEW_BREED, payoff_reporter: pay } : NEW_BREED;
}

/** The short name of a paradigm: its label without the citation. */
function shortLabel(p: ParadigmDesc): string {
  return p.label.replace(/\s*\([^)]*\d{4}[^)]*\)\s*$/, "");
}

function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function BehaviorDoc() {
  const m = model.value;
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [st, setSt] = useState<EditorState | null>(null);
  const [breed, setBreed] = useState<string>("");
  const [cfg, setCfg] = useState<BreedBehavior>(NEW_BREED);
  const [tab, setTab] = useState<"rule" | "code" | "tournament">("rule");
  const [preview, setPreview] = useState<Preview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  /** What an Apply that worked could not do, or did besides (not an error: shown plainly, not in red). */
  const [note, setNote] = useState<string | null>(null);
  /** Counts loads, so an older answer never replaces a newer one (the copy's load races the Apply there). */
  const loads = useRef(0);
  const [rename, setRename] = useState<RenamePreview | null>(null);
  /** Apply also adds the calls to setup and go, and applies the model's code. */
  const [alsoWire, setAlsoWire] = useState(true);

  /** Reads the open model's state (the model open when it is called: after a Save As that is the copy). */
  const load = async (keepBreed?: string) => {
    const mm = model.value;
    if (!mm) return;
    const seq = ++loads.current;
    try {
      const s = await invoke<EditorState>("behavior_state", { id: mm.id });
      if (seq !== loads.current) return;
      setSt(s);
      const configured = Object.keys(s.settings.breeds);
      // What was typed and not applied comes back (after a Save As, say), not the saved rule.
      const draft = keepBreed ? undefined : behaviorDrafts.get(mm.id);
      const b = keepBreed ?? draft?.breed ?? configured[0] ?? s.breeds.find((x) => x !== "turtles") ?? "turtles";
      setBreed(b);
      setCfg(draft ? (draft.cfg as BreedBehavior) : s.settings.breeds[b] ?? startingConfig(mm.code, b));
      // A fresh state clears what went wrong before (the refused write on the model this replaced).
      setError(null);
      setNote(null);
    } catch (e) { if (seq === loads.current) setError(errorText(e)); }
  };

  useEffect(() => {
    invoke<Catalog>("behavior_catalog").then(setCatalog).catch((e) => setCatalogError(errorText(e)));
    void load();
  }, [m?.id]);

  // A module picked in the Module Library: chosen here when the panel has loaded (nothing changes until Apply).
  const [pick, dismissPick] = usePick("behavior", !!(catalog && st), (id) => {
    if (catalog?.topologies.some((t) => t.id === id)) setCfg((c) => ({ ...c, topology: id }));
    else setCfg((c) => ({ ...c, paradigm: id }));
    setTab("rule");
  });

  // An edit not yet applied is kept by model, so it outlives a Save As.
  useEffect(() => {
    if (!m || !st || !breed) return;
    const saved = st.settings.breeds[breed];
    if (saved && same(saved, cfg)) behaviorDrafts.forget(m.id);
    else if (!saved && same(startingConfig(m.code, breed), cfg)) behaviorDrafts.forget(m.id);
    else behaviorDrafts.set(m.id, { breed, cfg });
  }, [m?.id, st, breed, cfg]);

  const settingsWith = (c: BreedBehavior): Settings => ({ breeds: { ...(st?.settings.breeds ?? {}), [breed]: c } });

  // The preview follows the settings being edited.
  useEffect(() => {
    if (!m || !st || !breed || tab !== "code") return;
    const t = setTimeout(() => {
      invoke<Preview>("behavior_preview", { id: m.id, settings: settingsWith(cfg), addWidgets: true })
        .then((p) => { setPreview(p); setError(null); })
        .catch((e) => setError(errorText(e)));
    }, 250);
    return () => clearTimeout(t);
  }, [m?.id, st, breed, cfg, tab]);

  if (!m) return <div class="doc-page"><p class="muted">Open a model to give its agents a decision rule.</p></div>;
  if (!catalog || !st) return <div class="doc-page"><p class="muted">{catalogError ?? error ?? "Loading…"}</p></div>;

  const saved = st.settings.breeds[breed];
  const changed = !saved || !same(saved, cfg) || !st.included;
  const para = catalog.paradigms.find((p) => p.id === cfg.paradigm) ?? catalog.paradigms[0];
  const topo = catalog.topologies.find((t) => t.id === cfg.topology) ?? catalog.topologies[0];
  const vars = breedVariables(m.code, breed);
  const breedChoices = [...new Set([...st.breeds, ...Object.keys(st.settings.breeds)])];

  /** The one Apply: writes the rule, then (unless turned off) adds the calls to setup and go that
   *  the model lacks, then applies the model's code so the rule runs. Returns what to tell the user
   *  when a step could not be done. */
  const applyAll = async (modelId: number, settings: Settings): Promise<{ state: EditorState; notes: string[]; added: Place[] }> => {
    let state = await invoke<EditorState>("behavior_apply", { id: modelId, settings, addWidgets: true });
    const notes: string[] = [];
    const added: Place[] = [];
    if (alsoWire) {
      const plan = wiringPlan(state.wiring, settings.breeds[breed]?.payoff_reporter ?? "0");
      for (const place of plan.places) {
        try { state = await invoke<EditorState>("behavior_wire", { id: modelId, breed, place }); added.push(place); }
        catch (e) { notes.push(errorText(e)); }
      }
      if (plan.skipped.length) notes.push(`Not added: ${plan.skipped.join("; ")}.`);
    }
    return { state, notes, added };
  };

  const apply = async () => {
    setBusy(true);
    try {
      // Applying the model's code also applies any other code edits waiting; the note says so.
      const others = alsoWire && notApplied.value;
      const { state: s, notes, added } = await applyAll(m.id, settingsWith(cfg));
      setSt(s);
      setCfg(s.settings.breeds[breed] ?? cfg);
      setError(null);
      setNote(applyNote(notes, others, applySummary(shortLabel(para), breed, added)));
      addActivity(`Applied ${shortLabel(para)} to ${breed}`);
      if (alsoWire) await applyCode();
    } catch (e) { setNote(null); setError(errorText(e)); }
    setBusy(false);
  };

  /** The write was refused (a read-only place): a copy of the model in the user's folder, then
   *  the same Apply there. The copy replaces this model, so the tab is opened again. */
  const applyThere = async () => {
    const settings = settingsWith(cfg);
    const label = `Applied ${shortLabel(para)} to ${breed}`;
    setBusy(true);
    let notes: string[] = [];
    let added: Place[] = [];
    const others = alsoWire && notApplied.value;
    const made = await saveCopyThenRetry(async () => {
      const nm = model.value;
      if (!nm) return;
      const r = await applyAll(nm.id, settings);
      notes = r.notes;
      added = r.added;
      addActivity(`${label}, in the copy`);
      if (alsoWire) await applyCode();
    }, { id: "behavior", kind: "behavior" });
    if (made) {
      // The panel shows the copy as it is now (applied), without the refusal that was about the original.
      setError(null);
      await load(breed);
      setNote(applyNote(notes, others, applySummary(shortLabel(para), breed, added)));
    }
    setBusy(false);
  };

  const reviewRename = async () => {
    setBusy(true);
    try {
      setRename(await invoke<RenamePreview>("behavior_rename_preview", { id: m.id }));
      setError(null);
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };

  const doRename = async (undo: boolean) => {
    setBusy(true);
    try {
      const s = await invoke<EditorState>(undo ? "behavior_rename_undo" : "behavior_rename", { id: m.id });
      setSt(s);
      setCfg(s.settings.breeds[breed] ?? cfg);
      setRename(null);
      setError(null);
      addActivity(undo ? "Undid the rename of the library names" : "Renamed the library names");
      // The host saved the model with the files beside it; the running model takes its new code
      // from the file (the renamed variables start afresh: press setup).
      await reloadFromDisk();
      void refreshExperiments();
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };

  const wire = async (place: "init" | "decide" | "observe") => {
    setBusy(true);
    try {
      setSt(await invoke<EditorState>("behavior_wire", { id: m.id, breed, place }));
      setError(null);
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };

  return (
    <div class="doc-page bh" data-tour="behavior.page">
      <header class="bh-head">
        <div>
          <h2>Agent behavior</h2>
          <p class="muted small">
            Decision models from the Module Library, drawn from the behavioral literature and written as plain NetLogo in <code>{st.files[1]}</code>.
            The model still runs in NetLogo without Logos.
          </p>
        </div>
        <label class="bh-breed" data-tour="behavior.breed">
          <span>Breed</span>
          <select value={breed} onChange={(e) => {
            const b = (e.target as HTMLSelectElement).value;
            setBreed(b);
            setCfg(st.settings.breeds[b] ?? startingConfig(m.code, b));
            setPreview(null);
          }}>
            {breedChoices.map((b) => <option value={b}>{b}{st.settings.breeds[b] ? "" : " (no rule yet)"}</option>)}
          </select>
        </label>
      </header>

      <div class="subtabs bh-tabs" role="tablist">
        <button role="tab" data-tour="behavior.tab-rule" aria-selected={tab === "rule"} onClick={() => setTab("rule")}>Decision rule</button>
        <button role="tab" data-tour="behavior.tab-code" aria-selected={tab === "code"} onClick={() => setTab("code")}>Changes to the model</button>
        <button role="tab" data-tour="behavior.tab-tournament" aria-selected={tab === "tournament"} onClick={() => setTab("tournament")}>Tournament</button>
      </div>

      {error && <PanelError error={error} busy={busy} onCopy={() => void applyThere()} />}
      {note && !error && <p class="muted small" role="status">{note}</p>}
      {pick && <PickBanner pick={pick} onDismiss={dismissPick} note={saved && saved.paradigm !== cfg.paradigm && catalog.paradigms.some((p) => p.id === pick.id) ? `${breed} use ${shortLabel(catalog.paradigms.find((p) => p.id === saved.paradigm) ?? para)} now. Apply replaces it for ${breed}; pick another breed to keep it.` : null} />}

      {st.renamable.length > 0 && !rename && (
        <div class="card bh-rename">
          <p>
            This model has the {libraries(st.renamable)} old names, which start <code>logos-</code> (such as
            {" "}<code>{st.renamable.includes("behavior") ? "logos-epsilon" : "logos-wind-bins"}</code>). The libraries now name
            what they add by what it is: <code>q-epsilon</code>, <code>{breed}-paradigm</code>, <code>wind-bins</code>.
          </p>
          <button class="btn" disabled={busy} onClick={() => void reviewRename()}>Rename the {libraries(st.renamable)} names…</button>
        </div>
      )}
      {st.renamed && st.renamable.length === 0 && (
        <div class="card bh-rename">
          <p class="small">The library's names were renamed. Results saved before keep their old column names, which notebooks read under the new ones.</p>
          <button class="btn" disabled={busy} onClick={() => void doRename(true)}>Undo the rename</button>
        </div>
      )}
      {rename && <RenameReview plan={rename} busy={busy} onApply={() => void doRename(false)} onCancel={() => setRename(null)} />}

      {!rename && tab === "rule" && (
        <div class="bh-rule">
          <section class="bh-paradigms" aria-label="Decision rules" data-tour="behavior.paradigms">
            {catalog.paradigms.map((p) => (
              <button class={"bh-paradigm" + (p.id === cfg.paradigm ? " selected" : "")} aria-pressed={p.id === cfg.paradigm}
                onClick={() => setCfg({ ...cfg, paradigm: p.id })}>
                <strong>{shortLabel(p)}</strong>
                <span>{p.description}</span>
              </button>
            ))}
          </section>

          <section class="bh-details">
            <div class="bh-section">
              <h3>{para.label}</h3>
              <p>{para.description}</p>
              <p class="muted small">{para.reference}<LearnMore id={para.id} /></p>
            </div>

            {!saved && same(cfg.options, NEW_BREED.options) && (
              <p class="bh-example small" data-tour="behavior.example-note">
                These options are examples, not read from your model. Replace them with what your {breed} choose between, and give each the utility it should have.
              </p>
            )}
            <OptionsEditor paradigm={cfg.paradigm} options={cfg.options} onChange={(options) => setCfg({ ...cfg, options })} />

            <Decisions breed={breed} prefix={st.legacy ? "logos-" : ""} paradigm={cfg.paradigm} decisions={cfg.decisions ?? []}
              onChange={(decisions) => setCfg({ ...cfg, decisions: decisions.length ? decisions : undefined })} />

            <div class="bh-section" data-tour="behavior.payoff">
              <h4>Payoff</h4>
              <p class="muted small">
                A reporter, run by each agent after it acts, for what its action earned this tick. It is what the
                rule learns from, passed to <code>{namesOf(st, breed).observe}</code>.
              </p>
              <input type="text" class="mono" data-tour="behavior.payoff-reporter" value={cfg.payoff_reporter} aria-label="Payoff reporter"
                onInput={(e) => setCfg({ ...cfg, payoff_reporter: (e.target as HTMLInputElement).value })} />
              {vars.length > 0 && (
                <p class="small bh-vars">
                  <span class="muted">Variables of the {breed}:</span>{" "}
                  {vars.map((v) => (
                    <button class="btn small" aria-pressed={cfg.payoff_reporter.trim() === v} onClick={() => setCfg({ ...cfg, payoff_reporter: v })}>{v}</button>
                  ))}
                </p>
              )}
              {!saved && cfg.payoff_reporter.trim() !== "0" && cfg.payoff_reporter === startingConfig(m.code, breed).payoff_reporter && (
                <p class="muted small">Starting value taken from the {breed}' variables. Change it to what an action earns each tick (a variable's value is a stock, not a gain).</p>
              )}
              {cfg.payoff_reporter.trim() === "0" && <p class="bh-warn small">With a payoff of 0 the rule has nothing to learn from.</p>}
            </div>

            {cfg.paradigm === "consumat" && (
              <div class="bh-section">
                <h4>Satisfaction and uncertainty</h4>
                <p class="muted small">Reporters between 0 and 1. Left empty, satisfaction is the last payoff and uncertainty is the share of peers that chose differently.</p>
                <div class="bh-grid2">
                  <label>Satisfaction<input type="text" class="mono" value={cfg.satisfaction_reporter ?? ""}
                    onInput={(e) => setCfg({ ...cfg, satisfaction_reporter: (e.target as HTMLInputElement).value || undefined })} /></label>
                  <label>Uncertainty<input type="text" class="mono" value={cfg.uncertainty_reporter ?? ""}
                    onInput={(e) => setCfg({ ...cfg, uncertainty_reporter: (e.target as HTMLInputElement).value || undefined })} /></label>
                </div>
              </div>
            )}

            <div class="bh-section">
              <h4>Peers</h4>
              <select value={cfg.topology} aria-label="How agents find their peers"
                onChange={(e) => setCfg({ ...cfg, topology: (e.target as HTMLSelectElement).value })}>
                {catalog.topologies.map((t) => <option value={t.id}>{t.label}</option>)}
              </select>
              <p class="muted small">{topo.description}</p>
            </div>

            <Parameters sliders={[...para.sliders, ...topo.sliders]} values={cfg.parameters ?? {}}
              onChange={(parameters) => setCfg({ ...cfg, parameters })} />

            <MixedPopulation catalog={catalog} chooser={namesOf(st, breed).paradigm} cfg={cfg} onChange={setCfg} />

            <Wiring st={st} breed={breed} applied={!!saved && st.included && !changed} busy={busy} onWire={wire}
              payoffSet={(saved?.payoff_reporter ?? "0").trim() !== "0"} />
          </section>
        </div>
      )}

      {!rename && tab === "code" && (
        <div class="bh-code">
          {!preview ? <p class="muted">Working out the changes…</p> : (
            <>
              <h4>The model</h4>
              {preview.addedWidgets.length > 0 && (
                <p class="small">New sliders and choosers: <span class="mono">{preview.addedWidgets.join(", ")}</span></p>
              )}
              {preview.change.unchanged ? <p class="muted small">No changes to the model file.</p>
                : <ElementList elements={preview.change.elements ?? []} />}
              <h4>{st.files[1]}</h4>
              <pre class="bh-nls mono">{preview.nls}</pre>
            </>
          )}
        </div>
      )}

      {!rename && tab === "tournament" && <Tournament catalog={catalog} breed={breed} cfg={cfg}
        chooser={namesOf(st, breed).paradigm} replicate={st.replicate} onDone={() => void load(breed)} />}

      {!rename && tab !== "tournament" && (
        <footer class="bh-foot">
          <span class="muted small" data-tour="behavior.state">
            {changed
              ? alsoWire
                ? "Not applied yet. Apply writes the two files, adds the include, the breed's variables and the sliders, adds the calls to setup and go, and applies the model's code, so the rule runs."
                : "Not applied yet. Applying writes the two files and adds the include, the breed's variables and the sliders to the model as one undo step."
              : notApplied.value ? "Written to the model, but the model's code isn't applied yet: Apply does it."
              : "Applied."}
          </span>
          {tab === "rule" && <button class="btn" onClick={() => setTab("code")}>Review changes</button>}
          {(changed || notApplied.value) && (
            <label class="small bh-wire-opt" title="Off: Apply only writes the files, and the three calls are added below, one at a time">
              <input type="checkbox" checked={alsoWire} onChange={(e) => setAlsoWire((e.target as HTMLInputElement).checked)} /> Also add the calls to setup and go
            </label>
          )}
          <button class="btn primary" data-tour="behavior.apply" disabled={busy || (!changed && !notApplied.value)} onClick={() => void (changed ? apply() : applyCode())}>
            {busy ? "Applying…" : "Apply"}
          </button>
        </footer>
      )}
    </div>
  );
}

/** A breed's further decisions: each its own options and payoff, decided by the same decision model,
 * with its own procedures and reporters. */
/** "behavior library's", "ecology library's" or "behavior and ecology libraries'". */
function libraries(kinds: string[]): string {
  return kinds.length > 1 ? `${kinds.join(" and ")} libraries'` : `${kinds[0] ?? "behavior"} library's`;
}

/** What renaming the library's names changes, as one diff, to apply or leave. */
function RenameReview({ plan, busy, onApply, onCancel }: {
  plan: RenamePreview; busy: boolean; onApply: () => void; onCancel: () => void;
}) {
  const names = Object.entries(plan.names).filter(([old]) => !old.endsWith(".nls") && !old.endsWith(".toml"));
  return (
    <div class="bh-code bh-rename-review" style={{ display: "block", minWidth: 0 }}>
      <h3>Rename the libraries' names</h3>
      <p class="muted small">
        {names.length} names change, in the model's code and <code>-own</code> lists, its Interface and experiments, and the
        files below. Variables of decision models the model doesn't use are left out. Past results keep their column names; the map
        written beside the model reads them under the new ones. Nothing changes until you rename; the model is then saved with
        the files, and the rename can be undone.
      </p>
      <details>
        <summary>The names, old and new</summary>
        <table class="bh-options"><tbody>
          {names.map(([o, n]) => <tr><td class="mono">{o}</td><td class="mono">{n}</td></tr>)}
        </tbody></table>
      </details>
      <h4>The model</h4>
      {/* Long lines (an -own list) scroll in their box, not the page. */}
      <div style={{ overflowX: "auto" }}>
        {plan.change.unchanged ? <p class="muted small">No changes to the model file.</p>
          : <ElementList elements={plan.change.elements ?? []} />}
      </div>
      {plan.files.map((f) => (
        <details open={!f.added}>
          <summary><span class="mono">{f.path}</span>{f.added ? " (new)" : ""}</summary>
          <div style={{ overflowX: "auto" }}><LineDiff lines={f.lines} label={`Changes to ${f.path}`} /></div>
        </details>
      ))}
      {plan.skipped.length > 0 && <p class="small">Left as they are: {plan.skipped.join("; ")}.</p>}
      {plan.left.length > 0 && <p class="bh-warn small">Names starting logos- that stay, as the library didn't make them: <span class="mono">{plan.left.join(", ")}</span></p>}
      <div class="bh-foot">
        <button class="btn" disabled={busy} onClick={onCancel}>Cancel</button>
        <button class="btn primary" disabled={busy} onClick={onApply}>{busy ? "Renaming…" : "Rename"}</button>
      </div>
    </div>
  );
}

function Decisions({ breed, prefix, paradigm, decisions, onChange }: {
  breed: string; prefix: string; paradigm: string; decisions: Decision[]; onChange: (d: Decision[]) => void;
}) {
  const set = (i: number, patch: Partial<Decision>) => onChange(decisions.map((d, k) => (k === i ? { ...d, ...patch } : d)));
  const taken = (name: string, i: number) => decisions.some((d, k) => k !== i && decisionSlug(d.name) === decisionSlug(name));
  return (
    <div class="bh-section">
      <h4>More decisions</h4>
      <p class="muted small">
        The options above are the {breed}' first decision. Another choice they make apart from it (sign a contract or not, once)
        gets its own options and payoff here. The same decision model decides it, with its own memory (aspirations, Q-values, what
        imitation copies), through its own procedures.
      </p>
      {decisions.map((d, i) => {
        const slug = decisionSlug(d.name);
        return (
          <div class="bh-decision">
            <div class="bh-decision-head">
              <label>Decision <input type="text" class="mono" value={d.name} aria-label={`Name of decision ${i + 2}`}
                onInput={(e) => set(i, { name: (e.target as HTMLInputElement).value })} /></label>
              <button class="icon-btn" aria-label={`Remove the decision ${d.name}`} title="Remove" onClick={() => onChange(decisions.filter((_, k) => k !== i))}><Icon name="trash" /></button>
            </div>
            {taken(d.name, i) && <p class="bh-warn small">Another decision has this name.</p>}
            <OptionsEditor paradigm={paradigm} options={d.options} onChange={(options) => set(i, { options })} />
            <label class="small">Payoff <input type="text" class="mono" value={d.payoff_reporter ?? ""} placeholder="0" aria-label={`Payoff of ${d.name}`}
              onInput={(e) => set(i, { payoff_reporter: (e.target as HTMLInputElement).value || null })} /></label>
            <p class="muted small">
              The model calls <code>{prefix}decide-{breed}-{slug}</code> when the {breed} decide it, and
              {" "}<code>{prefix}observe-{breed}-{slug}-outcome</code> with the payoff; the choice is <code>{prefix}{slug}-action</code>,
              and the shares are <code>{prefix}{breed}-{slug}-share-...</code>.
            </p>
          </div>
        );
      })}
      <button class="btn small" onClick={() => onChange([...decisions, {
        name: `decision-${decisions.length + 2}`,
        options: [{ name: "yes", utility: "1.0" }, { name: "no", utility: "0.5" }],
      }])}><Icon name="add" /> Decision</button>
    </div>
  );
}

function OptionsEditor({ paradigm, options, onChange }: {
  paradigm: string; options: ActionOption[]; onChange: (o: ActionOption[]) => void;
}) {
  const set = (i: number, patch: Partial<ActionOption>) => onChange(options.map((o, k) => (k === i ? { ...o, ...patch } : o)));
  const tpb = paradigm === "planned-behavior";
  const pt = paradigm === "prospect-theory";
  const opinion = paradigm === "bounded-confidence";
  return (
    <div class="bh-section">
      <h4>Options</h4>
      <p class="muted small">
        {opinion ? "Opinions from 0 to 1 are split evenly between the options, in this order."
          : tpb ? "Attitude defaults to the utility, the norm to the share of peers choosing the option, and control to 1."
          : pt ? "The outcome is the utility reporter; probability defaults to an equal share."
          : "Each option's utility is a reporter the agent runs when it decides."}
      </p>
      <table class="bh-options">
        <thead>
          <tr>
            <th>Option</th>
            {!opinion && <th>{pt ? "Outcome" : tpb ? "Attitude" : "Utility"}</th>}
            {pt && <th>Probability</th>}
            {tpb && <><th>Norm</th><th>Control</th></>}
            <th><span class="sr-only">Remove</span></th>
          </tr>
        </thead>
        <tbody>
          {options.map((o, i) => (
            <tr>
              <td><input type="text" value={o.name} aria-label={`Option ${i + 1} name`} onInput={(e) => set(i, { name: (e.target as HTMLInputElement).value })} /></td>
              {!opinion && <td><input type="text" class="mono" value={tpb ? (o.attitude ?? o.utility) : o.utility} aria-label={`Option ${i + 1} ${tpb ? "attitude" : "utility"}`}
                onInput={(e) => set(i, tpb ? { attitude: (e.target as HTMLInputElement).value } : { utility: (e.target as HTMLInputElement).value })} /></td>}
              {pt && <td><input type="text" class="mono" placeholder="equal" value={o.probability ?? ""} aria-label={`Option ${i + 1} probability`}
                onInput={(e) => set(i, { probability: (e.target as HTMLInputElement).value || undefined })} /></td>}
              {tpb && <>
                <td><input type="text" class="mono" placeholder="peer share" value={o.norm ?? ""} aria-label={`Option ${i + 1} norm`}
                  onInput={(e) => set(i, { norm: (e.target as HTMLInputElement).value || undefined })} /></td>
                <td><input type="text" class="mono" placeholder="1" value={o.control ?? ""} aria-label={`Option ${i + 1} control`}
                  onInput={(e) => set(i, { control: (e.target as HTMLInputElement).value || undefined })} /></td>
              </>}
              <td><button class="icon-btn" aria-label={`Remove option ${o.name}`} title="Remove" disabled={options.length <= 2}
                onClick={() => onChange(options.filter((_, k) => k !== i))}><Icon name="trash" /></button></td>
            </tr>
          ))}
        </tbody>
      </table>
      <button class="btn small" onClick={() => onChange([...options, { name: `option-${options.length + 1}`, utility: "0" }])}>
        <Icon name="add" /> Add option
      </button>
    </div>
  );
}

function Parameters({ sliders, values, onChange }: {
  sliders: SliderSpec[]; values: Record<string, number>; onChange: (v: Record<string, number>) => void;
}) {
  if (sliders.length === 0) return null;
  return (
    <div class="bh-section">
      <h4>Parameters</h4>
      <p class="muted small">Each becomes a slider on the Interface, with this starting value, so experiments can sweep it.</p>
      <div class="bh-params">
        {sliders.map((s) => (
          <label>
            <span class="mono">{s.name}</span>
            <input type="number" min={s.min} max={s.max} step={s.step} value={values[s.name] ?? s.default}
              onInput={(e) => {
                const v = Number((e.target as HTMLInputElement).value);
                const next = { ...values };
                if (Number.isNaN(v) || v === s.default) delete next[s.name]; else next[s.name] = v;
                onChange(next);
              }} />
            <span class="muted small">{s.min} to {s.max}</span>
          </label>
        ))}
      </div>
    </div>
  );
}

function MixedPopulation({ catalog, chooser, cfg, onChange }: {
  catalog: Catalog; chooser: string; cfg: BreedBehavior; onChange: (c: BreedBehavior) => void;
}) {
  const shares = cfg.heterogeneous_shares ?? {};
  const on = Object.keys(shares).length > 0;
  const [open, setOpen] = useState(on);
  const toggle = (id: string, checked: boolean) => {
    const next = { ...shares };
    if (checked) next[id] = next[id] ?? 0.5; else delete next[id];
    onChange({ ...cfg, heterogeneous_shares: next });
  };
  return (
    <div class="bh-section">
      <button class="bh-disclosure" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name={open ? "chevronDown" : "chevronRight"} /> Mixed population {on && <span class="muted">({Object.keys(shares).length} rules)</span>}
      </button>
      {open && (
        <>
          <p class="muted small">
            Agents draw one rule each at setup, in these proportions, when <code>{chooser}</code> is set to
            "heterogeneous-mix". Leave all unchecked for one rule for every agent.
          </p>
          <div class="bh-shares">
            {catalog.paradigms.map((p) => (
              <label>
                <input type="checkbox" checked={p.id in shares} onChange={(e) => toggle(p.id, (e.target as HTMLInputElement).checked)} />
                <span>{shortLabel(p)}</span>
                {p.id in shares && <input type="number" min={0} max={1} step={0.05} value={shares[p.id]} aria-label={`Share of ${shortLabel(p)}`}
                  onInput={(e) => onChange({ ...cfg, heterogeneous_shares: { ...shares, [p.id]: Number((e.target as HTMLInputElement).value) } })} />}
              </label>
            ))}
          </div>
          {on && (
            <label class="bh-inline">
              <input type="checkbox" checked={cfg.paradigm_switch_rate != null}
                onChange={(e) => onChange({ ...cfg, paradigm_switch_rate: (e.target as HTMLInputElement).checked ? 0.05 : null })} />
              Agents may switch to a better-paid peer's rule, with probability per tick
              {cfg.paradigm_switch_rate != null && <input type="number" min={0} max={1} step={0.01} value={cfg.paradigm_switch_rate} aria-label="Switch probability per tick"
                onInput={(e) => onChange({ ...cfg, paradigm_switch_rate: Number((e.target as HTMLInputElement).value) })} />}
            </label>
          )}
        </>
      )}
    </div>
  );
}

function Wiring({ st, breed, applied, busy, onWire, payoffSet }: {
  st: EditorState; breed: string; applied: boolean; busy: boolean; onWire: (p: "init" | "decide" | "observe") => void; payoffSet: boolean;
}) {
  const w = st.wiring;
  const n = namesOf(st, breed);
  const rows: { place: "init" | "decide" | "observe"; label: string; where: string[]; proc: string }[] = [
    { place: "init", label: n.init, where: w.initIn, proc: "setup" },
    { place: "decide", label: `ask ${breed} [ ${n.decide} ]`, where: w.decideIn, proc: "go" },
    { place: "observe", label: `ask ${breed} [ ${n.observe} … ]`, where: w.observeIn, proc: "go" },
  ];
  return (
    <div class="bh-section" data-tour="behavior.wiring">
      <h4>In the model</h4>
      <p class="muted small">The rule acts only where the model calls it: once at setup after the agents exist, then each tick to decide and to learn from the payoff. Apply adds these calls; the buttons are for one left out (the checkbox next to Apply was off, or the payoff was 0).</p>
      <ul class="bh-wiring">
        {rows.map((r) => (
          <li>
            <Icon name={r.where.length > 0 ? "check" : "minus"} />
            <code>{r.label}</code>
            {r.where.length > 0 ? <span class="muted small">in {r.where.join(", ")}</span>
              : <button class="btn small" disabled={busy || !applied || !(r.proc === "setup" ? w.hasSetup : w.hasGo) || (r.place === "observe" && !payoffSet)}
                  title={!applied ? "Apply the settings first" : r.place === "observe" && !payoffSet ? "Set a payoff and apply first" : undefined}
                  onClick={() => onWire(r.place)}>Add to {r.proc}</button>}
          </li>
        ))}
      </ul>
    </div>
  );
}

function Tournament({ catalog, breed, cfg, chooser, replicate, onDone }: {
  catalog: Catalog; breed: string; cfg: BreedBehavior; chooser: string; replicate: string; onDone: () => void;
}) {
  const m = model.value!;
  const [picked, setPicked] = useState<string[]>(() => [cfg.paradigm, ...catalog.paradigms.map((p) => p.id).filter((p) => p !== cfg.paradigm).slice(0, 2)]);
  const [mix, setMix] = useState(false);
  const [reps, setReps] = useState(10);
  const [steps, setSteps] = useState(200);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<TournamentResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const runs = (picked.length + (mix ? 1 : 0)) * reps;

  const setUp = async () => {
    setBusy(true);
    try {
      const r = await invoke<TournamentResult>("behavior_tournament", {
        id: m.id,
        params: { breed, paradigms: picked, include_heterogeneous_mix: mix, repetitions: reps, time_limit: steps },
      });
      setDone(r);
      setError(null);
      addActivity(`Set up the tournament ${r.experiment}`);
      void refreshExperiments();
      onDone();
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };

  return (
    <div class="bh-tournament">
      <p class="muted">
        Runs the same model with each rule on the same random seeds, so differences in the results come from the rule.
        Logos adds a BehaviorSpace experiment that sweeps <code>{chooser}</code> and <code>{replicate}</code>,
        and records every reporter the rules provide.
      </p>
      <div class="bh-shares" data-tour="behavior.tournament-rules">
        {catalog.paradigms.map((p) => (
          <label>
            <input type="checkbox" checked={picked.includes(p.id)}
              onChange={(e) => setPicked((e.target as HTMLInputElement).checked ? [...picked, p.id] : picked.filter((x) => x !== p.id))} />
            <span>{shortLabel(p)}</span>
          </label>
        ))}
        <label><input type="checkbox" checked={mix} onChange={(e) => setMix((e.target as HTMLInputElement).checked)} /><span>A mixed population of the checked rules</span></label>
      </div>
      <div class="bh-grid2" data-tour="behavior.tournament-size">
        <label>Replicates per rule<input type="number" min={1} value={reps} onInput={(e) => setReps(Math.max(1, Number((e.target as HTMLInputElement).value) || 1))} /></label>
        <label>Steps per run<input type="number" min={1} value={steps} onInput={(e) => setSteps(Math.max(1, Number((e.target as HTMLInputElement).value) || 1))} /></label>
      </div>
      {error && <p class="bh-error" role="alert">{error}</p>}
      <div class="bh-foot">
        <span class="muted small">{runs} runs</span>
        <button class="btn primary" data-tour="behavior.tournament-setup" disabled={busy || picked.length + (mix ? 1 : 0) < 2} onClick={() => void setUp()}>
          {busy ? "Setting up…" : "Set up tournament"}
        </button>
      </div>
      {done && (
        <div class="card bh-done" data-tour="behavior.tournament-done">
          <p><strong>{done.experiment}</strong>: {done.runs} runs of {done.sweptParadigms.join(", ")}, recording {done.metrics.length} reporters.</p>
          <p class="muted small">Suggested analyses, saved with the experiment: {done.analyses.map((a) => a.kind.replace(/_/g, " ")).join(", ")}.</p>
          <button class="btn" onClick={() => openDoc({ id: `exp-${done.experiment}`, kind: "experiment", name: done.experiment })}>Open experiment</button>
        </div>
      )}
    </div>
  );
}
