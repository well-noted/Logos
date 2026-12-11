// Adding to the model from the Flowchart. A new agent type,
// variable, parameter, procedure or step is either written into the model at once (after a
// preview, as one step the model's undo takes back) or kept in the diagram as planned, with
// dashed lines, until its code is written. Logos only adds code; it never changes what is
// there.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import type { Change } from "../assistant/approvals";
import { ElementList } from "../editor/diffview";
import { errorText } from "../ipc";
import { addActivity, showToast } from "../state";
import { onChart } from "./charts";
import type { Block, Diagram } from "./types";
import { $t } from "../i18n";

/** What `logos_project::flow::generate` takes. */
export type Addition =
  | { add: "agent"; plural: string; singular: string }
  | { add: "variable"; owner: string; name: string }
  | { add: "parameter"; name: string; widget: string }
  | { add: "procedure"; name: string; reporter: boolean; owner?: string | null }
  /** `when`: a condition in NetLogo; `to` runs only where it holds. */
  | { add: "call"; from: string; to: string; after?: number | null; when?: string | null }
  /** `procedure` sets `name`, a variable of `owner`, to `value` (a drag from setup). */
  | { add: "set"; procedure: string; owner: string; name: string; value: string };

export interface PlannedBlock {
  id: string; kind: Block["kind"]; name: string; owner?: string | null; detail?: string | null; x: number; y: number; note?: string | null;
  /** For a planned variable: its starting value comes from a slider. */
  slider?: boolean;
}
interface PlannedEdge { from: string; to: string; kind: "calls"; after?: number | null }
interface GenerateView { change: Change; summary: string[] }

const up = (s: string) => s.toUpperCase();

/** The id the block of an addition has once its code exists. */
function blockId(a: Addition): string | null {
  switch (a.add) {
    case "agent": return `agent:${up(a.plural)}`;
    case "variable": return `var:${a.owner.replace(/^agent:/, "")}:${up(a.name)}`;
    case "parameter": return `param:${up(a.name)}`;
    case "procedure": return `proc:${up(a.name)}`;
    default: return null;
  }
}

/** A variable whose starting value comes from a slider.
 * A new global is the slider itself, as NetLogo models usually have it.
 * NetLogo lets only a global be a slider, so a patch or agent variable, or a global already in
 * the code, gets a slider `initial-<name>` that `setup` sets it from. */
export function sliderAdditions(owner: string, name: string, isNew: boolean): Addition[] {
  if (isNew && owner === "agent:OBSERVER") return [{ add: "parameter", name, widget: "slider" }];
  const initial = `initial-${name}`;
  return [
    ...(isNew ? [{ add: "variable", owner, name } as Addition] : []),
    { add: "parameter", name: initial, widget: "slider" },
    { add: "set", procedure: "proc:SETUP", owner, name, value: initial },
  ];
}

/** The additions that write a planned block's code. */
export function fromPlanned(b: Block): Addition[] {
  switch (b.kind) {
    case "agent": return [{ add: "agent", plural: b.name, singular: b.detail || b.name }];
    case "variable":
      if (!b.owner) return [];
      return b.slider ? sliderAdditions(b.owner, b.name, true) : [{ add: "variable", owner: b.owner, name: b.name }];
    case "parameter": return [{ add: "parameter", name: b.name, widget: b.detail || "slider" }];
    case "process": return [{ add: "procedure", name: b.name, reporter: false, owner: b.owner ?? null }];
    case "reporter": return [{ add: "procedure", name: b.name, reporter: true, owner: b.owner ?? null }];
    default: return [];
  }
}

/** A planned variable with its slider choice changed. A global marked as a slider is planned as
 * the slider itself (a parameter); the others keep the choice on the variable. */
export function plannedWithSlider(b: Block, slider: boolean): PlannedBlock {
  const base = { name: b.name, x: b.x, y: b.y, note: b.note ?? null };
  if (slider && b.owner === "agent:OBSERVER") return { ...base, id: `param:${up(b.name)}`, kind: "parameter", detail: "slider" };
  return { ...base, id: b.id, kind: "variable", owner: b.owner ?? null, slider };
}

/** The additions for some planned blocks, with the planned blocks they need (an owner, a
 * caller) and the planned calls between blocks that will all have code. */
export function plannedAdditions(d: Diagram, ids: string[]): Addition[] {
  const byId = new Map(d.blocks.map((b) => [b.id, b]));
  const planned = (id?: string | null) => !!id && byId.get(id)?.state === "planned";
  const want = new Set<string>();
  const need = (id: string) => {
    if (want.has(id) || !planned(id)) return;
    want.add(id);
    const b = byId.get(id)!;
    if (b.owner) need(b.owner);
  };
  ids.forEach(need);
  // The planned calls of these blocks, and the planned callers they need.
  const calls = d.edges.filter((e) => e.planned && e.kind === "calls" && (want.has(e.from) || want.has(e.to)));
  for (const e of calls) { need(e.from); need(e.to); }
  const out: Addition[] = [];
  for (const id of want) out.push(...fromPlanned(byId.get(id)!));
  for (const e of calls) out.push({ add: "call", from: e.from, to: e.to, after: e.after ?? null });
  return out;
}

/** Everything planned in the diagram, except a concept chart, whose code is built
 * from the chart as a whole. */
export function allPlanned(d: Diagram): Addition[] {
  const concept = (id: string) => id.startsWith("concept:");
  return plannedAdditions(d, d.blocks.filter((b) => b.state === "planned" && !concept(b.id)).map((b) => b.id).concat(
    d.edges.filter((e) => e.planned && e.kind === "calls").flatMap((e) => [e.from, e.to]),
  ));
}

export type AddKind = "agent" | "variable" | "parameter" | "process" | "reporter" | "step";

const KIND_TITLE: Record<AddKind, string> = {
  agent: "Agent type", variable: "Variable", parameter: "Parameter", process: "Procedure",
  reporter: "Reporter", step: "Step",
};

export interface AddRequest {
  kind: AddKind;
  /** For a variable, its agent type; for a procedure, the agents it runs as. */
  owner?: string;
  /** For a procedure or a step, the procedure that runs it. */
  caller?: string;
  /** Additions to preview straight away (writing the code of planned blocks). */
  additions?: Addition[];
  /** Where planned blocks go in the diagram. */
  at: { x: number; y: number };
}

/** The dialog for adding to the model. `onDone` reads the diagram again. */
export function AddDialog({ req, diagram, modelId, onClose, onDone }: {
  req: AddRequest; diagram: Diagram; modelId: number; onClose: () => void; onDone: () => void;
}) {
  const [kind, setKind] = useState<AddKind>(req.kind);
  const [name, setName] = useState("");
  const [singular, setSingular] = useState("");
  const [owner, setOwner] = useState(req.owner ?? "");
  const [widget, setWidget] = useState("slider");
  const [caller, setCaller] = useState(req.caller ?? "");
  const [after, setAfter] = useState<string>("");
  const [target, setTarget] = useState<string>("new");
  const [slider, setSlider] = useState(false);
  const [preview, setPreview] = useState<{ additions: Addition[]; view: GenerateView } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const first = useRef<HTMLInputElement>(null);

  const agents = diagram.blocks.filter((b) => b.kind === "agent");
  const commands = diagram.blocks.filter((b) => b.kind === "process");
  const label = (id: string) => diagram.blocks.find((b) => b.id === id)?.name ?? id;
  const steps = diagram.schedules.find((s) => s.entry === caller)?.steps ?? [];
  const isPlanned = (id: string) => diagram.blocks.find((b) => b.id === id)?.state === "planned";

  useEffect(() => { first.current?.focus(); }, [kind]);
  useEffect(() => {
    if (req.additions) void show(req.additions);
  }, []);

  /** What the form asks for, with the planned blocks it needs. */
  const additions = (): Addition[] => {
    const n = name.trim();
    const a: Addition[] = [];
    const callTo = (to: string): Addition[] => caller
      ? [{ add: "call", from: caller, to, after: after === "" ? null : Number(after) }]
      : [];
    switch (kind) {
      case "agent": a.push({ add: "agent", plural: n, singular: singular.trim() || n }); break;
      case "variable":
        if (slider) a.push(...sliderAdditions(owner || "agent:OBSERVER", n, true));
        else a.push({ add: "variable", owner: owner || "agent:OBSERVER", name: n });
        break;
      case "parameter": a.push({ add: "parameter", name: n, widget }); break;
      case "process":
        a.push({ add: "procedure", name: n, reporter: false, owner: owner || null }, ...callTo(`proc:${up(n)}`));
        break;
      case "reporter": a.push({ add: "procedure", name: n, reporter: true, owner: owner || null }); break;
      case "step":
        if (target === "new") a.push({ add: "procedure", name: n, reporter: false, owner: owner || null }, ...callTo(`proc:${up(n)}`));
        else a.push(...callTo(target));
        break;
    }
    // Planned blocks these depend on get their code too.
    const deps = [owner, caller, kind === "step" && target !== "new" ? target : ""].filter((id) => id && isPlanned(id));
    return [...plannedAdditions(diagram, deps), ...a];
  };

  const show = async (adds: Addition[]) => {
    setBusy(true);
    try {
      setPreview({ additions: adds, view: await invoke<GenerateView>("flow_preview", { ...onChart(modelId), additions: adds }) });
      setError(null);
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };

  const write = async () => {
    if (!preview) return;
    setBusy(true);
    try {
      const lines = await invoke<string[]>("flow_apply", { ...onChart(modelId), additions: preview.additions });
      addActivity(lines.join("; "));
      showToast($t("flowplan.added_to_the_model_undo_ctrl"));
      onDone();
      onClose();
    } catch (e) { setError(errorText(e)); setBusy(false); }
  };

  /** Keeps the form's blocks and calls in the diagram, without code. */
  const planOnly = async () => {
    // A patch or agent variable with a slider is planned as one block that keeps the choice;
    // its slider and the line in setup are written with its code.
    const own = owner || "agent:OBSERVER";
    const sliderVar = kind === "variable" && slider && own !== "agent:OBSERVER";
    const adds = (sliderVar ? [{ add: "variable", owner: own, name: name.trim() } as Addition] : additions())
      .filter((a) => !(a.add !== "call" && isPlanned(blockId(a) ?? "")));
    let dx = 0;
    const blocks: PlannedBlock[] = [];
    const edges: PlannedEdge[] = [];
    for (const a of adds) {
      const id = blockId(a);
      if (a.add === "call") { edges.push({ from: a.from, to: a.to, kind: "calls", after: a.after ?? null }); continue; }
      if (!id || a.add === "set") continue;
      const kindOf: Block["kind"] = a.add === "agent" ? "agent" : a.add === "variable" ? "variable" : a.add === "parameter" ? "parameter"
        : a.reporter ? "reporter" : "process";
      blocks.push({
        id, kind: kindOf, name: a.add === "agent" ? a.plural : a.name,
        owner: a.add === "variable" ? a.owner : a.add === "procedure" ? a.owner ?? null : null,
        detail: a.add === "agent" ? a.singular : a.add === "parameter" ? a.widget : null,
        x: req.at.x + dx, y: req.at.y,
        ...(sliderVar && a.add === "variable" ? { slider: true } : {}),
      });
      dx += 200;
    }
    setBusy(true);
    try {
      await invoke("flow_plan", { ...onChart(modelId), blocks, edges });
      onDone();
      onClose();
    } catch (e) { setError(errorText(e)); setBusy(false); }
  };

  const nameOk = kind === "step" && target !== "new" ? true : name.trim().length > 0;
  const ready = nameOk && (kind !== "step" || !!caller);

  return (
    <div class="dialog-backdrop" role="dialog" aria-modal="true" aria-label="Add to the model"
      onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div class="dialog fp-dialog">
        {req.additions && !preview ? (
          <>
            <h2>Add to the model</h2>
            {error ? <p class="err">{error}</p> : <p class="muted">Working out the code…</p>}
            <div class="dialog-actions"><button class="btn" onClick={onClose}>Cancel</button></div>
          </>
        ) : preview ? (
          <>
            <h2>Add to the model</h2>
            <ul class="fp-summary">{preview.view.summary.map((s) => <li>{s}</li>)}</ul>
            <p class="muted small">Only new lines are added; nothing in the code changes. This is one step: Undo takes all of it back.</p>
            <ElementList elements={preview.view.change.elements ?? []} />
            {error && <p class="err">{error}</p>}
            <div class="dialog-actions">
              {!req.additions && <button class="btn" onClick={() => setPreview(null)} disabled={busy}>Back</button>}
              <button class="btn" onClick={onClose} disabled={busy}>Cancel</button>
              <button class="btn primary" onClick={() => void write()} disabled={busy}>Add to the model</button>
            </div>
          </>
        ) : (
          <>
            <h2>Add {KIND_TITLE[kind].toLowerCase()}</h2>
            <div class="subtabs fp-kinds" role="tablist" aria-label="What to add">
              {(Object.keys(KIND_TITLE) as AddKind[]).map((k) => (
                <button role="tab" aria-selected={kind === k} onClick={() => { setKind(k); setError(null); }}>{KIND_TITLE[k]}</button>
              ))}
            </div>
            <div class="form-grid fp-form">
              {kind === "step" && (
                <>
                  <label for="fp-target">Step</label>
                  <select id="fp-target" value={target} onChange={(e) => setTarget((e.target as HTMLSelectElement).value)}>
                    <option value="new">A new procedure</option>
                    {commands.map((b) => <option value={b.id}>{b.name}{b.state === "planned" ? " (planned)" : ""}</option>)}
                  </select>
                </>
              )}
              {(kind !== "step" || target === "new") && (
                <>
                  <label for="fp-name">{kind === "agent" ? "Name (plural)" : "Name"}</label>
                  <input id="fp-name" ref={first} type="text" class="mono" value={name} spellcheck={false}
                    placeholder={{ agent: "wolves", variable: "energy", parameter: "initial-number", process: "eat-grass", reporter: "mean-energy", step: "eat-grass" }[kind]}
                    onInput={(e) => setName((e.target as HTMLInputElement).value)} />
                </>
              )}
              {kind === "agent" && (
                <>
                  <label for="fp-singular">One of them</label>
                  <input id="fp-singular" type="text" class="mono" value={singular} placeholder="wolf" spellcheck={false}
                    onInput={(e) => setSingular((e.target as HTMLInputElement).value)} />
                </>
              )}
              {kind === "parameter" && (
                <>
                  <label for="fp-widget">Widget</label>
                  <select id="fp-widget" value={widget} onChange={(e) => setWidget((e.target as HTMLSelectElement).value)}>
                    <option value="slider">Slider</option><option value="switch">Switch</option>
                    <option value="chooser">Chooser</option><option value="input">Input box</option>
                  </select>
                </>
              )}
              {(kind === "variable" || kind === "process" || kind === "reporter" || (kind === "step" && target === "new")) && (
                <>
                  <label for="fp-owner">{kind === "variable" ? "Belongs to" : "Runs as"}</label>
                  <select id="fp-owner" value={owner} onChange={(e) => setOwner((e.target as HTMLSelectElement).value)}>
                    {kind !== "variable" && <option value="">Not stated</option>}
                    {!agents.some((a) => a.id === "agent:OBSERVER") && <option value="agent:OBSERVER">{kind === "variable" ? "globals" : "observer"}</option>}
                    {agents.map((a) => <option value={a.id}>{a.id === "agent:OBSERVER" ? (kind === "variable" ? "globals" : "observer") : a.name}{a.state === "planned" ? " (planned)" : ""}</option>)}
                    {!agents.some((a) => a.id === "agent:TURTLES") && <option value="agent:TURTLES">turtles</option>}
                    {!agents.some((a) => a.id === "agent:PATCHES") && <option value="agent:PATCHES">patches</option>}
                  </select>
                </>
              )}
              {(kind === "process" || kind === "step") && (
                <>
                  <label for="fp-caller">{kind === "step" ? "A step of" : "Run by"}</label>
                  <select id="fp-caller" value={caller} onChange={(e) => { setCaller((e.target as HTMLSelectElement).value); setAfter(""); }}>
                    {kind === "process" && <option value="">Nothing yet</option>}
                    {kind === "step" && !caller && <option value="">Choose a procedure</option>}
                    {commands.map((b) => <option value={b.id}>{b.name}{b.state === "planned" ? " (planned)" : ""}</option>)}
                  </select>
                  {caller && (
                    <>
                      <label for="fp-after">Where</label>
                      <select id="fp-after" value={after} onChange={(e) => setAfter((e.target as HTMLSelectElement).value)}>
                        <option value="">As the last step</option>
                        {steps.map((s, i) => <option value={String(i)}>After step {i + 1}, {label(s.block)}{s.context ? ` (${label(s.context)})` : ""}</option>)}
                      </select>
                    </>
                  )}
                </>
              )}
            </div>
            {kind === "variable" && (
              <label class="fp-check">
                <input type="checkbox" checked={slider} onChange={(e) => setSlider((e.target as HTMLInputElement).checked)} />
                Starting value from a slider
                <span class="muted small">
                  {(owner || "agent:OBSERVER") === "agent:OBSERVER"
                    ? " (the global is the slider)"
                    : ` (a slider initial-${name.trim() || "…"} that setup sets it from)`}
                </span>
              </label>
            )}
            {kind === "reporter" && <p class="muted small">A reporter gives a value, so it is used in other code rather than run as a step.</p>}
            {error && <p class="err">{error}</p>}
            <div class="dialog-actions">
              <button class="btn" onClick={onClose}>Cancel</button>
              <button class="btn" onClick={() => void planOnly()} disabled={!ready || busy}
                title="Keep it in the diagram, drawn with dashed lines, without code for now">Plan only</button>
              <button class="btn primary" onClick={() => void show(additions())} disabled={!ready || busy}>Preview the code…</button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

/** Removes planned blocks from the diagram. */
export async function unplan(modelId: number, ids: string[]) {
  try {
    await invoke("flow_unplan", { ...onChart(modelId), blocks: ids, edges: [] });
  } catch (e) { showToast(errorText(e)); }
}
