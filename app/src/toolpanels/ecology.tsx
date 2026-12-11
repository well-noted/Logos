// The environmental modules editor: choose a process kind (wind erosion, soil quality) and
// the model it runs from the ecology library, map its inputs to the model's patch reporters,
// preview what applying adds to the model, and apply it as one undo step. It is the
// counterpart of the Agent behavior editor (behavior.tsx), whose styles it shares, and it
// follows the host commands in crates/logos-app/src/ecology.rs.
//
// The settings types follow `ecology.toml`: kebab-case ids and snake-free keys, with every
// field after `kind` and `model` optional (the host leaves empty ones out).

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { noteMissing, userErrorText } from "../ipc";
import { ElementList } from "../editor/diffview";
import type { Change } from "../assistant/approvals";
import { addActivity, model, saveCopyThenRetry } from "../state";
import { PanelError } from "./writedenied";
import { LearnMore, PickBanner, usePick } from "../library/pick";

interface SliderSpec { name: string; min: number; max: number; default: number; step: number }

interface InputSpec { name: string; unit: string; description: string; default: string }

interface ParameterSpec extends SliderSpec { description: string; source: string }

interface ModelDesc {
  id: string;
  kind: string;
  label: string;
  reference: string;
  description: string;
  assumptions: string[];
  inputs: string[];
  parameters: ParameterSpec[];
}

interface KindDesc {
  kind: string;
  label: string;
  description: string;
  quantity: string;
  unit: string;
  inputs: InputSpec[];
  models: ModelDesc[];
}

interface Catalog { kinds: KindDesc[] }

interface OutputMapping { variable: string; scale: string; min?: number | null; max?: number | null }

interface ProcessConfig {
  kind: string;
  model: string;
  models?: string[];
  inputs?: Record<string, string>;
  output?: OutputMapping | null;
  parameters?: Record<string, number>;
}

interface Settings { processes: Record<string, ProcessConfig>; names?: Record<string, string> }

interface EditorState {
  present: boolean;
  included: boolean;
  settings: Settings;
  wiring: { calledIn: Record<string, string[]> };
  requiredSliders: SliderSpec[];
  observerReporters: string[];
  unmappedInputs: Record<string, string[]>;
  /** Whether the model's library names have been renamed (by the Agent behavior editor). */
  renamed: boolean;
}

interface Preview { nls: string; change: Change; addedWidgets: string[] }

/** A configuration with its optional parts filled in, for comparing and for editing. */
function norm(c: ProcessConfig): Required<Omit<ProcessConfig, "output">> & { output: OutputMapping | null } {
  return {
    kind: c.kind, model: c.model, models: c.models ?? [], inputs: c.inputs ?? {},
    output: c.output ?? null, parameters: c.parameters ?? {},
  };
}

/** What goes to the host: the filled form without an empty output. */
function wire(c: ProcessConfig): ProcessConfig {
  const n = norm(c);
  return { ...n, output: n.output ?? undefined };
}

function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The short name of a model: its label without the citation. */
function shortLabel(m: ModelDesc): string {
  return m.label.replace(/\s*\([^)]*\d{4}[^)]*\)\s*$/, "");
}

/** An error's words for this panel: a host without the ecology commands says so in plain words. */
function ecoError(e: unknown): string {
  noteMissing(e);
  return userErrorText(e, "environmental modules");
}

export function EcologyDoc() {
  const m = model.value;
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [st, setSt] = useState<EditorState | null>(null);
  const [proc, setProc] = useState("");
  const [cfg, setCfg] = useState<ProcessConfig | null>(null);
  const [tab, setTab] = useState<"process" | "changes">("process");
  const [preview, setPreview] = useState<Preview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  /** Counts loads, so an older answer never replaces a newer one (the copy's load races the Apply there). */
  const loads = useRef(0);

  /** A starting configuration from the host, so the shape is never guessed here. */
  const starter = async (process: string, modelId: string): Promise<ProcessConfig> => {
    const s = await invoke<Settings>("ecology_starter", { process, model: modelId });
    return s.processes[process];
  };

  /** Reads the open model's state (the model open when it is called: after a Save As that is the copy). */
  const load = async (keep?: string) => {
    const mm = model.value;
    if (!mm) return;
    const seq = ++loads.current;
    try {
      const s = await invoke<EditorState>("ecology_state", { id: mm.id });
      if (seq !== loads.current) return;
      setSt(s);
      const configured = Object.keys(s.settings.processes);
      const p = keep && configured.includes(keep) ? keep : configured[0] ?? "wind-erosion";
      setProc(p);
      setCfg(s.settings.processes[p] ?? await starter(p, "owen-1964"));
      setError(null);
    } catch (e) { if (seq === loads.current) setError(ecoError(e)); }
  };

  useEffect(() => {
    invoke<Catalog>("ecology_catalog").then(setCatalog).catch((e) => setCatalogError(ecoError(e)));
    void load();
  }, [m?.id]);

  // A module picked in the Module Library: chosen here when the panel has loaded (nothing changes until Apply).
  const [pick, dismissPick] = usePick("ecology", !!(catalog && st && cfg), (id) => {
    const md = catalog?.kinds.flatMap((k) => k.models).find((x) => x.id === id);
    if (md) pickModel(md);
  });

  const settingsWith = (c: ProcessConfig): Settings => ({
    processes: { ...(st?.settings.processes ?? {}), [proc]: wire(c) },
    names: st?.settings.names ?? {},
  });

  // The preview follows the settings being edited.
  useEffect(() => {
    if (!m || !st || !cfg || tab !== "changes") return;
    const t = setTimeout(() => {
      invoke<Preview>("ecology_preview", { id: m.id, settings: settingsWith(cfg), addWidgets: true })
        .then((p) => { setPreview(p); setError(null); })
        .catch((e) => setError(ecoError(e)));
    }, 250);
    return () => clearTimeout(t);
  }, [m?.id, st, proc, cfg, tab]);

  if (!m) return <div class="doc-page"><p class="muted">Open a model to add environmental processes to it.</p></div>;
  if (!catalog || !st || !cfg) return <div class="doc-page"><p class="muted">{catalogError ?? error ?? "Loading…"}</p></div>;

  const kind = catalog.kinds.find((k) => k.kind === cfg.kind) ?? catalog.kinds[0];
  const desc = kind.models.find((x) => x.id === cfg.model) ?? kind.models[0];
  const c = norm(cfg);
  const saved = st.settings.processes[proc];
  const changed = !saved || !same(norm(saved), c) || !st.included;
  const active = [desc, ...kind.models.filter((x) => c.models.includes(x.id) && x.id !== desc.id)];
  const inputs = kind.inputs.filter((i) => active.some((x) => x.inputs.includes(i.name)));
  const params = [...new Map(active.flatMap((x) => x.parameters).map((p) => [p.name, p])).values()];
  const processChoices = [...new Set([...Object.keys(st.settings.processes), ...catalog.kinds.map((k) => k.kind)])];
  const set = (patch: Partial<ProcessConfig>) => setCfg({ ...cfg, ...patch });

  /** Another process: a configured one as saved, or a new one with the host's starting values. */
  const pickProcess = async (p: string, modelId?: string) => {
    try {
      const k = catalog.kinds.find((x) => x.kind === p);
      const existing = st.settings.processes[p];
      setProc(p);
      setCfg(existing ?? await starter(p, modelId ?? k?.models[0]?.id ?? "owen-1964"));
      setPreview(null);
      setError(null);
    } catch (e) { setError(ecoError(e)); }
  };

  /** A model from the list: the same process when it is of the process's kind, else that kind's. */
  const pickModel = (md: ModelDesc) => {
    if (md.kind === cfg.kind) {
      setCfg({ ...cfg, model: md.id, models: c.models.filter((x) => x !== md.id) });
      setPreview(null);
    } else {
      const own = Object.entries(st.settings.processes).find(([, v]) => v.kind === md.kind)?.[0] ?? md.kind;
      void pickProcess(own, md.id);
    }
  };

  /** The write was refused (a read-only place): a copy in the user's folder, then Apply there. */
  const applyThere = async () => {
    const settings = settingsWith(cfg);
    setBusy(true);
    const made = await saveCopyThenRetry(async () => {
      const nm = model.value;
      if (!nm) return;
      await invoke<EditorState>("ecology_apply", { id: nm.id, settings, addWidgets: true });
      addActivity(`Applied ${shortLabel(desc)} as ${proc}, in the copy`);
    }, { id: "ecology", kind: "ecology" });
    if (made) {
      // The panel shows the copy as it is now, without the refusal that was about the original.
      setError(null);
      await load(proc);
    }
    setBusy(false);
  };

  const apply = async () => {
    setBusy(true);
    try {
      const s = await invoke<EditorState>("ecology_apply", { id: m.id, settings: settingsWith(cfg), addWidgets: true });
      setSt(s);
      setCfg(s.settings.processes[proc] ?? cfg);
      setError(null);
      addActivity(`Applied ${shortLabel(desc)} as ${proc}`);
    } catch (e) { setError(ecoError(e)); }
    setBusy(false);
  };

  const unmapped = st.unmappedInputs[proc] ?? [];
  const calledIn = st.wiring.calledIn[proc] ?? [];
  const step = `${proc}-step`;

  return (
    <div class="doc-page bh eco" data-tour="ecology.page">
      <header class="bh-head">
        <div>
          <h2>Environmental modules</h2>
          <p class="muted small">
            Processes from the Module Library, written as plain NetLogo in <code>ecology.nls</code> with
            their settings in <code>ecology.toml</code>. The model still runs in NetLogo without Logos.
          </p>
        </div>
        <label class="bh-breed" data-tour="ecology.process">
          <span>Process</span>
          <select value={proc} onChange={(e) => void pickProcess((e.target as HTMLSelectElement).value)}>
            {processChoices.map((p) => <option value={p}>{p}{st.settings.processes[p] ? "" : " (new)"}</option>)}
          </select>
        </label>
      </header>

      <div class="subtabs bh-tabs" role="tablist">
        <button role="tab" data-tour="ecology.tab-process" aria-selected={tab === "process"} onClick={() => setTab("process")}>Process and model</button>
        <button role="tab" data-tour="ecology.tab-changes" aria-selected={tab === "changes"} onClick={() => setTab("changes")}>Changes to the model</button>
      </div>

      {error && <PanelError error={error} busy={busy} onCopy={() => void applyThere()} />}
      {pick && <PickBanner pick={pick} onDismiss={dismissPick} />}

      {tab === "process" && (
        <div class="bh-rule">
          <section class="bh-paradigms" aria-label="Process kinds and their models" data-tour="ecology.models">
            {catalog.kinds.map((k) => (
              <div class="eco-kind">
                <h4>{k.label}</h4>
                {k.models.map((md) => {
                  const on = md.kind === cfg.kind && md.id === cfg.model;
                  return (
                    <button class={"bh-paradigm" + (on ? " selected" : "")} aria-pressed={on} onClick={() => pickModel(md)}>
                      <strong>{shortLabel(md)}</strong>
                      <span>{md.description}</span>
                    </button>
                  );
                })}
              </div>
            ))}
          </section>

          <section class="bh-details">
            <div class="bh-section">
              <h3>{desc.label}</h3>
              <p>{desc.description}</p>
              <p class="muted small">{desc.reference}<LearnMore id={desc.id} /></p>
              <p class="muted small">Reports the {kind.quantity} each step, in {kind.unit}.</p>
            </div>

            {desc.assumptions.length > 0 && (
              <div class="bh-section">
                <h4>Assumptions</h4>
                <ul class="eco-list small">{desc.assumptions.map((a) => <li>{a}</li>)}</ul>
              </div>
            )}

            <div class="bh-section" data-tour="ecology.inputs">
              <h4>Inputs</h4>
              <p class="muted small">
                Each input is a NetLogo patch reporter, run in the input's units. One left empty runs on the placeholder shown,
                which is not a fact about any place.
              </p>
              <table class="bh-options">
                <thead><tr><th>Input</th><th>Reporter</th></tr></thead>
                <tbody>
                  {inputs.map((i) => (
                    <tr>
                      <td>
                        <span class="mono">{i.name}</span> <span class="muted small">({i.unit})</span>
                        <div class="muted small">{i.description}</div>
                      </td>
                      <td><input type="text" class="mono" placeholder={i.default} value={c.inputs[i.name] ?? ""} aria-label={`Reporter for ${i.name}`}
                        onInput={(e) => {
                          const v = (e.target as HTMLInputElement).value;
                          const next = { ...c.inputs };
                          if (v.trim() === "") delete next[i.name]; else next[i.name] = v;
                          set({ inputs: next });
                        }} /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>

            <OutputEditor kind={kind} output={c.output} onChange={(output) => set({ output })} />

            {kind.models.length > 1 && (
              <div class="bh-section">
                <h4>Compare models</h4>
                <p class="muted small">
                  Models checked here are compiled in too, to switch between with the chooser <code>{proc}-model</code> or to
                  compare on the same seeds.
                </p>
                <div class="bh-shares">
                  {kind.models.filter((x) => x.id !== desc.id).map((x) => (
                    <label>
                      <input type="checkbox" checked={c.models.includes(x.id)}
                        onChange={(e) => set({ models: (e.target as HTMLInputElement).checked ? [...c.models, x.id] : c.models.filter((y) => y !== x.id) })} />
                      <span>{shortLabel(x)}</span>
                    </label>
                  ))}
                </div>
              </div>
            )}

            {params.length > 0 && (
              <div class="bh-section" data-tour="ecology.parameters">
                <h4>Parameters</h4>
                <p class="muted small">Each becomes a slider on the Interface, with this starting value, so experiments can sweep it.</p>
                <div class="bh-params">
                  {params.map((s) => (
                    <label title={`${s.description}. ${s.source}`}>
                      <span class="mono">{s.name}</span>
                      <input type="number" min={s.min} max={s.max} step={s.step} value={c.parameters[s.name] ?? s.default}
                        onInput={(e) => {
                          const v = Number((e.target as HTMLInputElement).value);
                          const next = { ...c.parameters };
                          if (Number.isNaN(v) || v === s.default) delete next[s.name]; else next[s.name] = v;
                          set({ parameters: next });
                        }} />
                      <span class="muted small">{s.description}</span>
                    </label>
                  ))}
                </div>
              </div>
            )}

            <div class="bh-section" data-tour="ecology.wiring">
              <h4>In the model</h4>
              <p class="muted small">
                The process acts only where the model calls it: <code>ask patches [ {step} ]</code> once a step, in <code>go</code>.
              </p>
              <ul class="bh-wiring">
                <li>
                  <code>{step}</code>
                  {calledIn.length > 0 ? <span class="muted small">called in {calledIn.join(", ")}</span>
                    : <span class="muted small">not called yet; add the call to the model's code after applying</span>}
                </li>
              </ul>
              {saved && unmapped.length > 0 && (
                <p class="bh-warn small">Inputs still on their placeholders: <span class="mono">{unmapped.join(", ")}</span></p>
              )}
            </div>
          </section>
        </div>
      )}

      {tab === "changes" && (
        <div class="bh-code">
          {!preview ? <p class="muted">Working out the changes…</p> : (
            <>
              <h4>The model</h4>
              {preview.addedWidgets.length > 0 && (
                <p class="small">New sliders and choosers: <span class="mono">{preview.addedWidgets.join(", ")}</span></p>
              )}
              {preview.change.unchanged ? <p class="muted small">No changes to the model file.</p>
                : <ElementList elements={preview.change.elements ?? []} />}
              <h4>ecology.nls</h4>
              <pre class="bh-nls mono">{preview.nls}</pre>
            </>
          )}
        </div>
      )}

      <footer class="bh-foot">
        <span class="muted small" data-tour="ecology.state">
          {changed ? "Not applied yet. Applying writes the two files and adds the include, the patch variables and the sliders to the model as one undo step."
            : "Applied."}
        </span>
        {tab === "process" && <button class="btn" onClick={() => setTab("changes")}>Review changes</button>}
        <button class="btn primary" data-tour="ecology.apply" disabled={busy || !changed} onClick={() => void apply()}>
          {busy ? "Applying…" : "Apply"}
        </button>
      </footer>
    </div>
  );
}

/** What the result does to one of the model's patch variables: a loss is subtracted, a change added. */
function OutputEditor({ kind, output, onChange }: {
  kind: KindDesc; output: OutputMapping | null; onChange: (o: OutputMapping | null) => void;
}) {
  const loss = kind.quantity === "loss";
  const num = (v: string): number | null => (v.trim() === "" || Number.isNaN(Number(v)) ? null : Number(v));
  return (
    <div class="bh-section" data-tour="ecology.output">
      <h4>Result</h4>
      <label class="bh-inline">
        <input type="checkbox" checked={output != null} onChange={(e) => onChange((e.target as HTMLInputElement).checked ? { variable: "", scale: "1" } : null)} />
        Change a patch variable with the result
      </label>
      {output == null
        ? <p class="muted small">Left off, the result is kept in <code>{kind.kind}</code>'s patch variable for the model's own code to use.</p>
        : (
          <>
            <p class="muted small">The variable's change per unit of the result, in {kind.unit}; a {kind.quantity} is {loss ? "subtracted" : "added"} each step.</p>
            <div class="bh-grid2">
              <label>Patch variable<input type="text" class="mono" value={output.variable} placeholder="topsoil" aria-label="Patch variable"
                onInput={(e) => onChange({ ...output, variable: (e.target as HTMLInputElement).value })} /></label>
              <label>Scale (a patch reporter)<input type="text" class="mono" value={output.scale} aria-label="Scale"
                onInput={(e) => onChange({ ...output, scale: (e.target as HTMLInputElement).value })} /></label>
              <label>Lowest value<input type="number" value={output.min ?? ""} placeholder="none" aria-label="Lowest value"
                onInput={(e) => onChange({ ...output, min: num((e.target as HTMLInputElement).value) })} /></label>
              <label>Highest value<input type="number" value={output.max ?? ""} placeholder="none" aria-label="Highest value"
                onInput={(e) => onChange({ ...output, max: num((e.target as HTMLInputElement).value) })} /></label>
            </div>
            {output.variable.trim() === "" && <p class="bh-warn small">Name the variable, or turn the result off.</p>}
          </>
        )}
    </div>
  );
}
