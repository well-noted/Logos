// The Logos LLM bridge in the app: the LLM panel, adding the
// bridge as a reviewed edit, and the bridge editor with agent types, prompts with model
// variables, memory, messages, responses, decisions, the procedures to call and "Test one call".

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { signal } from "@preact/signals";
import { errorText, ipc, type OutlineEntry } from "../ipc";
import { addActivity, applyCode, model, neverAskAddress, notApplied, openDoc, settings, settingsOpen, showToast } from "../state";
import { ChangePreview, type Change } from "./approvals";
import { usage } from "./calllog";
import { $t } from "../i18n";

interface ProviderSettings { kind: string; model: string; address: string; addressInput: string; key: string; maxTokens?: number | null; temperature?: number | null }
interface AgentType {
  system: string; prompt: string; memory: number; response: string; options: string[]; range?: [number, number] | null;
  fields: string[]; onFailure: string; retries: number; default?: string | null; provider?: ProviderSettings | null;
}
interface DecisionOption { name: string; description: string }
interface Decision { kind: string; instructions: string; situation: string; options: DecisionOption[]; agents: string[]; provider: string; model: string; address: string; pick: string }
export interface BridgeSettings { provider: ProviderSettings; agents: Record<string, AgentType>; messages: Record<string, string[]>; decisions: Record<string, Decision> }
interface BridgeState {
  present: boolean; included: boolean; settings: BridgeSettings; keys: { name: string; set: boolean }[];
  addressInput?: { name: string; present: boolean; value: string } | null;
  wiring: { startedIn: string[]; calledIn: string[]; hasSetup: boolean; hasGo: boolean };
}
interface LogosProvider { kind: string; model?: string | null; endpoint?: string | null; keyName?: string | null }

const CHAT_KINDS: [string, string][] = [["anthropic", "Anthropic"], ["openai", "OpenAI or a compatible endpoint"], ["ollama", "Ollama"]];
const DECISION_PROVIDERS: [string, string][] = [["jev", "Jev (TypeSafe AI)"], ["openai-decisions", "OpenAI Decisions API"], ["microsoft-decision", "Microsoft-Decision-1"], ["chat", "The agent type's chat model"]];
const NO_PROVIDER: ProviderSettings = { kind: "anthropic", model: "", address: "", addressInput: "", key: "", maxTokens: null, temperature: null };
const NEW_AGENT: AgentType = { system: "", prompt: "", memory: 0, response: "text", options: [], range: null, fields: [], onFailure: "retry", retries: 2, default: null, provider: null };

export const bridgeState = signal<BridgeState | null>(null);

export async function refreshBridge() {
  const m = model.value;
  if (!m) { bridgeState.value = null; return; }
  try { bridgeState.value = await invoke<BridgeState>("bridge_state", { id: m.id }); } catch { bridgeState.value = null; }
}

function logosProviders(): LogosProvider[] {
  return ((settings.value.providers as LogosProvider[] | undefined) ?? []).filter((p) => p && typeof p.kind === "string");
}

/** Agent types the model has: its breeds, then turtles, links, patches and the observer. */
function agentTypes(outline: OutlineEntry[]): string[] {
  const breeds = outline.filter((e) => e.kind === "breed").map((e) => e.name);
  return [...breeds, "turtles", "patches", "observer"];
}

/** Model variables a prompt can use for an agent type: its own, its kind's, and globals. */
function variablesFor(outline: OutlineEntry[], type: string): string[] {
  const own = outline.filter((e) => e.kind === "variables" && (e.group === `${type}-own` || (type !== "patches" && type !== "observer" && e.group === "turtles-own") || (type === "patches" && e.group === "patches-own")));
  const globals = outline.filter((e) => e.kind === "globals");
  return [...new Set([...own.map((e) => e.name), ...globals.map((e) => e.name)])];
}

/** Starts the bridge in the running model (`llm-setup`), applying the code first when it
 * changed, so nothing has to be typed in the Command Center or a terminal. */
export async function startBridge(): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  if (notApplied.value) {
    await applyCode();
    if (notApplied.value) return false;
  }
  try {
    await invoke("bridge_start", { id: m.id });
    addActivity("Started the LLM bridge");
    showToast($t("bridge.the_llm_bridge_is_running"));
    return true;
  } catch (e) {
    showToast(errorText(e));
    return false;
  }
}

// ---- the LLM panel ---------------------------------------------------------------------

export const hasRecordedLlmRuns = signal(false);

export function LlmPanel() {
  const m = model.value;
  const [adding, setAdding] = useState(false);
  const [pastLlm, setPastLlm] = useState<{ experiment: string; dir: string; started: string }[]>([]);
  useEffect(() => {
    void refreshBridge();
    if (!m) { setPastLlm([]); hasRecordedLlmRuns.value = false; return; }
    invoke<{ experiment: string; dir: string; started: string }[]>("results_past", { id: m.id })
      .then(async (list) => {
        const withCalls: { experiment: string; dir: string; started: string }[] = [];
        for (const r of list.slice(0, 15)) {
          try {
            const runs = await invoke<{ runs: { run: number; calls: number }[] }>("llm_runs", { dir: r.dir });
            if (runs.runs.some((x) => x.calls > 0)) withCalls.push(r);
          } catch {}
        }
        setPastLlm(withCalls);
        hasRecordedLlmRuns.value = withCalls.length > 0;
      })
      .catch(() => {});
  }, [m?.id]);
  if (!m) return <p class="empty-note">Open a model to add the Logos LLM bridge or see its calls.</p>;
  const st = bridgeState.value;
  const interactive = Object.values(usage.value).length > 0;
  return (
    <div class="llm-panel">
      {!st?.present ? (
        <>
          <p class="muted">The Logos LLM bridge lets agents call language models and decision APIs from NetLogo code, and runs the same in NetLogo with the py extension.</p>
          <button class="btn primary" data-tour="llm.add" onClick={() => setAdding(true)}>Add LLM bridge…</button>
        </>
      ) : (
        <>
          <button class="btn primary" onClick={() => openDoc({ id: "bridge", kind: "bridge" })}>Open the bridge editor</button>
          {st.included && <button class="btn" onClick={() => void startBridge()}>Start the bridge</button>}
          {!st.included && <p class="err small">The code doesn't include the bridge. <button class="link-btn" onClick={() => setAdding(true)}>Include it…</button></p>}
          <h4>Agent types</h4>
          <ul class="plain">{Object.keys(st.settings.agents).map((a) => <li>{a} <span class="muted small">{st.settings.agents[a].response}</span></li>)}</ul>
          {Object.keys(st.settings.decisions).length > 0 && <>
            <h4>Decisions</h4>
            <ul class="plain">{Object.keys(st.settings.decisions).map((d) => <li>{d} <span class="muted small">{st.settings.decisions[d].provider}</span></li>)}</ul>
          </>}
          <KeysNeeded keys={st.keys} />
        </>
      )}
      {pastLlm.length > 0 && (<><h4>Recorded LLM runs</h4><ul class="plain selectable">{pastLlm.map((r) => (<li><button class="link-btn" onClick={() => openDoc({ id: 'calllog-' + r.dir, kind: 'calllog', dir: r.dir, run: 1, name: r.experiment })}>{r.experiment} <span class="muted small">{r.started}</span></button></li>))}</ul></>)}
      {interactive && <p class="muted small">Calls made in this session are recorded next to the model in results/interactive-…; open them from the call log of a run, or the results folder.</p>}
      {adding && <AddDialog onClose={() => { setAdding(false); void refreshBridge(); }} />}
    </div>
  );
}

function KeysNeeded({ keys }: { keys: { name: string; set: boolean }[] }) {
  if (!keys.length) return null;
  return (
    <div class="keys-needed" role="status">
      {keys.map((k) => (
        <div><span class={k.set ? "ok" : "err"}>{k.set ? "✓" : "✕"}</span> {k.name} {k.set ? "is set" : "isn't set"}
          {!k.set && <> <button class="link-btn" onClick={() => { settingsOpen.value = "providers"; }}>Set it in Settings</button></>}</div>
      ))}
    </div>
  );
}

/** Adding the bridge: the files and the code change, reviewed before anything is written. */
function AddDialog({ onClose }: { onClose: () => void }) {
  const m = model.value!;
  const [preview, setPreview] = useState<{ change: Change; files: { name: string; exists: boolean }[]; project: boolean } | null>(null);
  const [outline, setOutline] = useState<OutlineEntry[]>([]);
  const configured = logosProviders().filter((p) => CHAT_KINDS.some(([k]) => k === p.kind));
  const [provider, setProvider] = useState<ProviderSettings>({
    ...NO_PROVIDER, kind: configured[0]?.kind ?? "anthropic", model: configured[0]?.model ?? "",
  });
  const [agent, setAgent] = useState("");
  useEffect(() => {
    invoke<typeof preview>("bridge_preview_add", { id: m.id }).then(setPreview).catch((e) => showToast(errorText(e)));
    ipc.outline(m.id).then((o) => { setOutline(o); setAgent(agentTypes(o)[0] ?? "turtles"); }).catch(() => {});
  }, []);
  const add = async () => {
    try {
      await invoke("bridge_add", { id: m.id, provider, agentType: agent || "turtles" });
      addActivity("Added the Logos LLM bridge");
      onClose();
      openDoc({ id: "bridge", kind: "bridge" });
    } catch (e) { showToast(errorText(e)); }
  };
  return (
    <div class="dialog-backdrop" role="dialog" aria-modal="true" aria-label="Add the Logos LLM bridge">
      <div class="dialog" style="width: min(760px, 92vw)">
        <h2>Add the Logos LLM bridge</h2>
        <p>Logos writes these files next to the model{preview?.project ? " and lists them in logos.toml" : ""}:</p>
        <ul>{preview?.files.map((f) => <li class="mono">{f.name}{f.exists ? <span class="muted"> (there already: {f.name === "logos-llm.toml" ? "kept" : "replaced with this version"})</span> : ""}</li>)}</ul>
        <p>and changes the code as shown. The change is one step you can undo.</p>
        {preview?.change && (preview.change.unchanged ? <p class="muted">The code includes the bridge already.</p> : <ChangePreview ch={preview.change} />)}
        <div class="form-grid">
          <label for="add-kind">Provider</label>
          <select id="add-kind" value={provider.kind} onChange={(e) => setProvider({ ...provider, kind: (e.target as HTMLSelectElement).value })}>
            {CHAT_KINDS.map(([k, label]) => <option value={k}>{label}</option>)}
          </select>
          <label for="add-model">Model</label>
          <input id="add-model" type="text" value={provider.model} placeholder="for example claude-sonnet-4-6, gpt-4o, gemma4"
            onInput={(e) => setProvider({ ...provider, model: (e.target as HTMLInputElement).value })} />
          <label for="add-agent">First agent type</label>
          <select id="add-agent" value={agent} onChange={(e) => setAgent((e.target as HTMLSelectElement).value)}>
            {agentTypes(outline).map((a) => <option value={a}>{a}</option>)}
          </select>
        </div>
        <div class="dialog-actions">
          <button class="btn" onClick={onClose}>Cancel</button>
          <button class="btn primary" onClick={add} disabled={!preview}>Add</button>
        </div>
      </div>
    </div>
  );
}

// ---- the editor -----------------------------------------------------------

export function BridgeDoc() {
  const m = model.value!;
  const [st, setSt] = useState<BridgeState | null>(null);
  const [s, setS] = useState<BridgeSettings | null>(null);
  const [outline, setOutline] = useState<OutlineEntry[]>([]);
  const [selected, setSelected] = useState<string>("");
  const [tab, setTab] = useState<"model" | "prompt" | "memory" | "messages" | "response">("prompt");
  const [view, setView] = useState<"agents" | "decisions">("agents");
  const [decision, setDecision] = useState<string>("");
  const [declinedAddress, setDeclinedAddress] = useState(false);
  const saveTimer = useRef<number | null>(null);
  const load = async () => {
    try {
      const x = await invoke<BridgeState>("bridge_state", { id: m.id });
      setSt(x); setS(x.settings); bridgeState.value = x;
      if (!selected) setSelected(Object.keys(x.settings.agents)[0] ?? "");
      if (!decision) setDecision(Object.keys(x.settings.decisions)[0] ?? "");
    } catch (e) { showToast(errorText(e)); }
  };
  useEffect(() => { void load(); ipc.outline(m.id).then(setOutline).catch(() => {}); }, [m.id]);
  const update = (next: BridgeSettings) => {
    setS(next);
    if (saveTimer.current) clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      invoke("bridge_save", { id: m.id, settings: next }).then(() => invoke<BridgeState>("bridge_state", { id: m.id }).then((x) => { setSt(x); bridgeState.value = x; }))
        .catch((e) => showToast(errorText(e)));
    }, 400);
  };
  if (!st || !s) return <div class="doc-page"><p class="muted">Reading the bridge's settings…</p></div>;
  if (!st.present) return <div class="doc-page"><p class="muted">This model has no LLM bridge. Add it from the LLM panel.</p></div>;
  const types = agentTypes(outline);
  const a = s.agents[selected];
  const setAgent = (patch: Partial<AgentType>) => update({ ...s, agents: { ...s.agents, [selected]: { ...a, ...patch } } });
  const setProvider = (patch: Partial<ProviderSettings>) => update({ ...s, provider: { ...s.provider, ...patch } });
  // an empty address and input box, and an address in Logos's settings.
  const needsAddress = ["ollama", "openai"].includes(s.provider.kind) && !s.provider.address && !(st.addressInput?.value);
  const suggested = logosProviders().find((p) => p.kind === s.provider.kind && p.endpoint)?.endpoint ?? "";
  return (
    <div class="doc-page bridge-editor">
      <h2>LLM bridge <span class="muted" style="font-weight: 400; font-size: 14px">logos-llm.toml</span></h2>
      {!st.included && <p class="err">The code doesn't include logos-llm.nls and the py extension; add the bridge again from the LLM panel.</p>}
      {needsAddress && suggested && !declinedAddress && !neverAskAddress.value.includes(m.path) && (
        <div class="card" role="alert">
          <p>The address for {s.provider.kind} is empty here and in the model's input box. Use <span class="mono">{suggested}</span> from Logos's provider settings for this project? Logos writes it to logos-llm.toml, so NetLogo uses it too when the input box is empty.</p>
          <button class="btn primary small" onClick={async () => { await invoke("bridge_use_address", { id: m.id, address: suggested }); addActivity(`The LLM bridge uses ${suggested}`); void load(); }}>Use it</button>
          <button class="btn small" onClick={() => setDeclinedAddress(true)}>Not now</button>
          <button class="btn small" onClick={() => { neverAskAddress.value = [...neverAskAddress.value, m.path]; }}>Not ever</button>
        </div>
      )}
      <div class="subtabs" role="tablist">
        <button role="tab" aria-selected={view === "agents"} onClick={() => setView("agents")}>Agent types</button>
        <button role="tab" aria-selected={view === "decisions"} onClick={() => setView("decisions")}>Decisions</button>
      </div>
      {view === "agents" ? (
        <div class="bridge-grid">
          <aside aria-label="Agent types and shared settings">
            <h4>Agent types</h4>
            <ul class="plain selectable">
              {types.map((t) => (
                <li><button class={`link-btn${t === selected ? " selected" : ""}`} aria-pressed={t === selected}
                  onClick={() => setSelected(t)}>{s.agents[t] ? <b>{t}</b> : <span class="muted">{t}</span>}</button></li>
              ))}
            </ul>
            <h4>Shared provider</h4>
            <ProviderFields p={s.provider} onChange={setProvider} shared />
            <label for="addr-input">Interface input for the address</label>
            <input id="addr-input" type="text" value={s.provider.addressInput} placeholder="for example ollama-base-url"
              onInput={(e) => setProvider({ addressInput: (e.target as HTMLInputElement).value })} />
            {s.provider.addressInput && st.addressInput && !st.addressInput.present && (
              <button class="btn small" onClick={async () => {
                try { await invoke("bridge_add_address_input", { id: m.id, name: s.provider.addressInput }); void load(); } catch (e) { showToast(errorText(e)); }
              }}>Add the input box to the interface</button>
            )}
          </aside>
          <section aria-label={`Agent type ${selected}`}>
            {!a ? (
              <div class="card">
                <p>{selected ? `${selected} doesn't use the bridge.` : "Choose an agent type."}</p>
                {selected && <button class="btn primary" onClick={() => update({ ...s, agents: { ...s.agents, [selected]: { ...NEW_AGENT } } })}>Use the bridge for {selected}</button>}
              </div>
            ) : (
              <>
                <div class="subtabs" role="tablist">
                  {(["model", "prompt", "memory", "messages", "response"] as const).map((t) => (
                    <button role="tab" aria-selected={tab === t} onClick={() => setTab(t)}>{t[0].toUpperCase() + t.slice(1)}</button>
                  ))}
                </div>
                {tab === "model" && (
                  <>
                    <label><input type="checkbox" checked={!!a.provider} onChange={(e) => setAgent({ provider: (e.target as HTMLInputElement).checked ? { ...s.provider } : null })} /> its own provider and model</label>
                    {a.provider && <ProviderFields p={a.provider} onChange={(patch) => setAgent({ provider: { ...a.provider!, ...patch } })} />}
                  </>
                )}
                {tab === "prompt" && <PromptFields a={a} vars={variablesFor(outline, selected)} onChange={setAgent} />}
                {tab === "memory" && (
                  <div class="form-grid">
                    <label for="memory">Past turns each agent keeps</label>
                    <input id="memory" type="number" min={0} max={50} value={a.memory} style="width: 80px"
                      onChange={(e) => setAgent({ memory: Math.max(0, Number((e.target as HTMLInputElement).value) || 0) })} />
                  </div>
                )}
                {tab === "messages" && (
                  <>
                    <p class="muted">Which agent types {selected} may send messages to (llm-send). Messages reach the recipient's next prompt after llm-deliver, once per step.</p>
                    {types.filter((t) => t !== "observer").map((t) => (
                      <label style="display: block"><input type="checkbox" checked={(s.messages[selected] ?? []).includes(t)}
                        onChange={(e) => {
                          const on = (e.target as HTMLInputElement).checked;
                          const cur = new Set(s.messages[selected] ?? []);
                          if (on) cur.add(t); else cur.delete(t);
                          const messages = { ...s.messages, [selected]: [...cur] };
                          if (!cur.size) delete messages[selected];
                          update({ ...s, messages });
                        }} /> {t}</label>
                    ))}
                  </>
                )}
                {tab === "response" && <ResponseFields a={a} onChange={setAgent} />}
                <button class="btn small" style="margin-top: 12px" onClick={() => { const { [selected]: _, ...rest } = s.agents; update({ ...s, agents: rest }); }}>Stop using the bridge for {selected}</button>
              </>
            )}
          </section>
          <aside aria-label="Procedures and test">
            <RunBridge st={st} type={selected} a={a} onChanged={load} />
            <Procedures type={selected} a={a} s={s} />
            {a && <TestCall type={selected} />}
          </aside>
        </div>
      ) : (
        <Decisions s={s} types={types} outline={outline} selected={decision} onSelect={setDecision} onChange={update} />
      )}
      <footer class="bridge-footer">
        <KeysNeeded keys={st.keys} />
        {a && view === "agents" && <span class="muted small">About {estimate(s, a)} tokens per call for {selected} (prompt and reply, without memory).</span>}
      </footer>
    </div>
  );
}

function estimate(s: BridgeSettings, a: AgentType): number {
  const p = a.provider ?? s.provider;
  return Math.round((a.system.length + a.prompt.length + 80) / 4) + (p.maxTokens ?? 400);
}

function ProviderFields({ p, onChange, shared }: { p: ProviderSettings; onChange: (patch: Partial<ProviderSettings>) => void; shared?: boolean }) {
  const id = shared ? "shared" : "own";
  return (
    <div class="form-grid">
      <label for={`${id}-kind`}>Provider</label>
      <select id={`${id}-kind`} value={p.kind} onChange={(e) => onChange({ kind: (e.target as HTMLSelectElement).value })}>
        {CHAT_KINDS.map(([k, label]) => <option value={k}>{label}</option>)}
      </select>
      <label for={`${id}-model`}>Model</label>
      <input id={`${id}-model`} type="text" value={p.model} onInput={(e) => onChange({ model: (e.target as HTMLInputElement).value })} />
      <label for={`${id}-address`}>Address</label>
      <input id={`${id}-address`} type="text" value={p.address} placeholder="the provider's own"
        onInput={(e) => onChange({ address: (e.target as HTMLInputElement).value })} />
      <label for={`${id}-max`}>Maximum tokens</label>
      <input id={`${id}-max`} type="number" min={1} value={p.maxTokens ?? ""} placeholder="400" style="width: 90px"
        onChange={(e) => { const v = Number((e.target as HTMLInputElement).value); onChange({ maxTokens: v > 0 ? v : null }); }} />
      <label for={`${id}-temp`}>Temperature</label>
      <input id={`${id}-temp`} type="number" min={0} max={2} step="0.1" value={p.temperature ?? ""} placeholder="the model's" style="width: 90px"
        onChange={(e) => { const raw = (e.target as HTMLInputElement).value; onChange({ temperature: raw.trim() === "" ? null : Number(raw) }); }} />
    </div>
  );
}

/** The system prompt and the turn prompt, with model variables inserted as [name] tokens. */
function PromptFields({ a, vars, onChange }: { a: AgentType; vars: string[]; onChange: (patch: Partial<AgentType>) => void }) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const insert = (name: string) => {
    const el = ref.current;
    const token = `[${name}]`;
    if (!el) return onChange({ prompt: a.prompt + token });
    const at = el.selectionStart ?? a.prompt.length;
    onChange({ prompt: a.prompt.slice(0, at) + token + a.prompt.slice(el.selectionEnd ?? at) });
  };
  return (
    <div class="form-grid" style="grid-template-columns: 1fr">
      <label for="system">System prompt</label>
      <textarea id="system" rows={3} value={a.system} onInput={(e) => onChange({ system: (e.target as HTMLTextAreaElement).value })} />
      <label for="prompt">Turn prompt <span class="muted small">(reporters in brackets are evaluated for each agent, such as [energy] or [count turtles-here])</span></label>
      <textarea id="prompt" ref={ref} rows={6} class="mono" value={a.prompt} onInput={(e) => onChange({ prompt: (e.target as HTMLTextAreaElement).value })} />
      <div>
        <label for="insert-var">Insert a model variable </label>
        <select id="insert-var" value="" onChange={(e) => { const v = (e.target as HTMLSelectElement).value; if (v) insert(v); (e.target as HTMLSelectElement).value = ""; }}>
          <option value="">choose…</option>
          {vars.map((v) => <option value={v}>{v}</option>)}
        </select>
      </div>
    </div>
  );
}

function ResponseFields({ a, onChange }: { a: AgentType; onChange: (patch: Partial<AgentType>) => void }) {
  const list = (v: string) => v.split(",").map((x) => x.trim()).filter(Boolean);
  return (
    <div class="form-grid">
      <label for="response">The reply becomes</label>
      <select id="response" value={a.response} onChange={(e) => onChange({ response: (e.target as HTMLSelectElement).value })}>
        <option value="text">free text (a string)</option>
        <option value="choice">a choice from a list</option>
        <option value="number">a number in a range</option>
        <option value="json">JSON fields into named agent variables</option>
      </select>
      {a.response === "choice" && <>
        <label for="options">Options</label>
        <input id="options" type="text" value={a.options.join(", ")} placeholder="stay, move"
          onChange={(e) => onChange({ options: list((e.target as HTMLInputElement).value) })} />
      </>}
      {a.response === "number" && <>
        <label>Range</label>
        <div>
          <input type="number" aria-label="Lowest" value={a.range?.[0] ?? ""} style="width: 80px"
            onChange={(e) => onChange({ range: [Number((e.target as HTMLInputElement).value), a.range?.[1] ?? 0] })} /> to{" "}
          <input type="number" aria-label="Highest" value={a.range?.[1] ?? ""} style="width: 80px"
            onChange={(e) => onChange({ range: [a.range?.[0] ?? 0, Number((e.target as HTMLInputElement).value)] })} />
        </div>
      </>}
      {a.response === "json" && <>
        <label for="fields">Agent variables to set</label>
        <input id="fields" type="text" value={a.fields.join(", ")} placeholder="mood, plan"
          onChange={(e) => onChange({ fields: list((e.target as HTMLInputElement).value) })} />
      </>}
      <label for="failure">When the reply can't be read</label>
      <select id="failure" value={a.onFailure} onChange={(e) => onChange({ onFailure: (e.target as HTMLSelectElement).value })}>
        <option value="retry">ask again</option>
        <option value="default">use a default value</option>
        <option value="stop">stop the run and show the reply</option>
      </select>
      {a.onFailure === "retry" && <>
        <label for="retries">Times to ask again</label>
        <input id="retries" type="number" min={1} max={10} value={a.retries} style="width: 80px"
          onChange={(e) => onChange({ retries: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} />
      </>}
      {a.onFailure === "default" && <>
        <label for="default">Default value</label>
        <input id="default" type="text" value={a.default ?? ""} onInput={(e) => onChange({ default: (e.target as HTMLInputElement).value })} />
      </>}
    </div>
  );
}

/** The NetLogo procedures for this agent type, each with a line to copy. */
function Procedures({ type, a, s }: { type: string; a?: AgentType; s: BridgeSettings }) {
  const lines = useMemo(() => {
    const out: [string, string][] = [["In setup, once", "llm-setup"]];
    if (a) {
      const who = type === "observer" ? "" : `ask ${type} [ `;
      const end = type === "observer" ? "" : " ]";
      const turn = `${who}let ${a.response === "json" ? "fields" : "answer"} llm-turn${end}`;
      out.push(["Its turn, as set here", turn]);
      out.push(["A question of your own", `${who}let reply llm-ask "What do you need most?"${end}`]);
      if (s.messages[type]?.length) out.push(["Send a message", `${who}llm-send one-of other ${s.messages[type][0]} "…"${end}`], ["At the end of go", "llm-deliver"]);
    }
    for (const [name, d] of Object.entries(s.decisions)) {
      if (!d.agents.length || d.agents.includes(type)) out.push([`Decision ${name}`, `let option llm-decide "${name}"`]);
    }
    return out;
  }, [type, a, s]);
  const copy = (text: string) => navigator.clipboard?.writeText(text).then(() => showToast($t("bridge.copied"))).catch(() => showToast(text));
  return (
    <div>
      <h4>Procedures</h4>
      <ul class="plain">
        {lines.map(([label, code]) => (
          <li style="margin-bottom: 6px"><div class="muted small">{label}</div>
            <code class="mono">{code}</code> <button class="btn small" aria-label={`Copy: ${code}`} onClick={() => copy(code)}>Copy</button></li>
        ))}
      </ul>
    </div>
  );
}

/** Whether the code starts the bridge and calls it, with buttons that add what's missing, and
 * a button that starts the bridge in the running model now. */
function RunBridge({ st, type, a, onChanged }: { st: BridgeState; type: string; a?: AgentType; onChanged: () => void }) {
  const m = model.value!;
  const w = st.wiring;
  const [busy, setBusy] = useState(false);
  const wire = async (place: "setup" | "go") => {
    setBusy(true);
    try {
      await invoke("bridge_wire", { id: m.id, place, agentType: type });
      addActivity(place === "setup" ? "Added llm-setup to setup" : `Added ${type}'s LLM turn to go`);
      onChanged();
    } catch (e) { showToast(errorText(e)); }
    setBusy(false);
  };
  const start = async () => { setBusy(true); await startBridge(); setBusy(false); };
  return (
    <div class="card run-bridge">
      <h4 style="margin-top: 0">Run the bridge</h4>
      {w.startedIn.length > 0
        ? <div><span class="ok">✓</span> {w.startedIn.join(", ")} starts it</div>
        : w.hasSetup
          ? <div><span class="err">✕</span> setup doesn't start it <button class="btn small" disabled={busy} onClick={() => void wire("setup")}>Add llm-setup to setup</button></div>
          : <div class="muted small">The model has no setup procedure; copy llm-setup into the procedure that prepares the model.</div>}
      {w.calledIn.length > 0
        ? <div><span class="ok">✓</span> {w.calledIn.join(", ")} calls it</div>
        : a && w.hasGo
          ? <div><span class="err">✕</span> no procedure calls it <button class="btn small" disabled={busy} onClick={() => void wire("go")}>Add {type}'s turn to go</button></div>
          : <div class="muted small">No procedure calls it yet; copy a line from Procedures below.</div>}
      <p class="muted small">Each change is one step you can undo. Pressing setup and go then runs the bridge. To try calls without running setup, start it here:</p>
      <button class="btn" disabled={busy || !st.included} onClick={() => void start()}>Start the bridge now</button>
    </div>
  );
}

/** One call for an agent of this type against the current model state; nothing is set. */
function TestCall({ type }: { type: string }) {
  const m = model.value!;
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ reply: string; value: string } | null>(null);
  const run = async () => {
    setBusy(true); setResult(null);
    if (notApplied.value) {
      await applyCode();
      if (notApplied.value) { setBusy(false); return; }
    }
    try {
      const r = await invoke<{ reply: string; value: string }>("bridge_test", { id: m.id, agentType: type });
      setResult(r);
      addActivity(`Tested one LLM call for ${type}`);
    } catch (e) { showToast(errorText(e)); }
    setBusy(false);
  };
  return (
    <div class="card" style="margin-top: 12px">
      <h4 style="margin-top: 0">Test one call</h4>
      <p class="muted small">One call for an agent of this type, with the model as it is now (run setup first, so there are agents). Logos applies changed code and starts the bridge if needed. Nothing is set; the call is recorded and counts toward the session's usage.</p>
      <button class="btn primary" onClick={run} disabled={busy}>{busy ? "Calling…" : "Test one call"}</button>
      {result && <div style="margin-top: 8px" role="status">
        <div class="muted small">Reply</div><pre class="wrap">{result.reply}</pre>
        <div class="muted small">Value it would set</div><pre class="wrap">{result.value}</pre>
      </div>}
    </div>
  );
}

function Decisions({ s, types, outline, selected, onSelect, onChange }: {
  s: BridgeSettings; types: string[]; outline: OutlineEntry[]; selected: string; onSelect: (n: string) => void; onChange: (s: BridgeSettings) => void;
}) {
  const [newName, setNewName] = useState("");
  const d = s.decisions[selected];
  const set = (patch: Partial<Decision>) => onChange({ ...s, decisions: { ...s.decisions, [selected]: { ...d, ...patch } } });
  const add = () => {
    const name = newName.trim();
    if (!name || s.decisions[name]) return;
    onChange({ ...s, decisions: { ...s.decisions, [name]: { kind: "choice", instructions: "", situation: "", options: [{ name: "", description: "" }], agents: [], provider: "chat", model: "", address: "", pick: "top" } } });
    onSelect(name); setNewName("");
  };
  const vars = [...new Set(types.flatMap((t) => variablesFor(outline, t)))];
  return (
    <div class="bridge-grid">
      <aside aria-label="Decisions">
        <ul class="plain selectable">
          {Object.keys(s.decisions).map((n) => <li><button class={`link-btn${n === selected ? " selected" : ""}`} aria-pressed={n === selected} onClick={() => onSelect(n)}>{n}</button></li>)}
        </ul>
        <input type="text" aria-label="New decision's name" placeholder="new decision" value={newName} onInput={(e) => setNewName((e.target as HTMLInputElement).value)}
          onKeyDown={(e) => { if (e.key === "Enter") add(); }} />
        <button class="btn small" onClick={add}>Add</button>
      </aside>
      <section>
        {!d ? <p class="muted">A decision asks a decision API, or a chat model, for a probability per option. Add one to define it.</p> : (
          <div class="form-grid">
            <label for="d-kind">Kind</label>
            <select id="d-kind" value={d.kind} onChange={(e) => set({ kind: (e.target as HTMLSelectElement).value })}>
              <option value="choice">a choice among options</option>
              <option value="predicate">true or false</option>
              <option value="score">a score on ordered levels</option>
            </select>
            <label for="d-instr">Question</label>
            <input id="d-instr" type="text" value={d.instructions} onInput={(e) => set({ instructions: (e.target as HTMLInputElement).value })} />
            <label for="d-sit">Situation <span class="muted small">with [reporters]</span></label>
            <textarea id="d-sit" rows={3} class="mono" value={d.situation} onInput={(e) => set({ situation: (e.target as HTMLTextAreaElement).value })} />
            <label>Variables</label>
            <select aria-label="Insert a model variable" value="" onChange={(e) => { const v = (e.target as HTMLSelectElement).value; if (v) set({ situation: `${d.situation}[${v}]` }); }}>
              <option value="">insert…</option>{vars.map((v) => <option value={v}>{v}</option>)}
            </select>
            {d.kind !== "predicate" && <>
              <label>{d.kind === "score" ? "Levels, lowest first" : "Options"}</label>
              <div>
                {d.options.map((o, i) => (
                  <div style="display: flex; gap: 4px; margin-bottom: 4px">
                    <input type="text" aria-label={`Option ${i + 1} name`} placeholder="name" value={o.name} style="width: 120px"
                      onInput={(e) => set({ options: d.options.map((x, j) => j === i ? { ...x, name: (e.target as HTMLInputElement).value } : x) })} />
                    <input type="text" aria-label={`Option ${i + 1} description`} placeholder="when it applies" value={o.description} style="flex: 1"
                      onInput={(e) => set({ options: d.options.map((x, j) => j === i ? { ...x, description: (e.target as HTMLInputElement).value } : x) })} />
                    <button class="icon-btn" aria-label={`Remove option ${i + 1}`} onClick={() => set({ options: d.options.filter((_, j) => j !== i) })}>✕</button>
                  </div>
                ))}
                <button class="btn small" onClick={() => set({ options: [...d.options, { name: "", description: "" }] })}>Add an option</button>
              </div>
            </>}
            <label for="d-provider">Asked of</label>
            <select id="d-provider" value={d.provider} onChange={(e) => set({ provider: (e.target as HTMLSelectElement).value })}>
              {DECISION_PROVIDERS.map(([k, label]) => <option value={k}>{label}</option>)}
            </select>
            {d.provider !== "chat" && <>
              <label for="d-model">Model</label>
              <input id="d-model" type="text" value={d.model} placeholder={d.provider === "jev" ? "jev-latest" : d.provider === "openai-decisions" ? "gpt-6-luna" : ""}
                onInput={(e) => set({ model: (e.target as HTMLInputElement).value })} />
              <label for="d-address">Address</label>
              <input id="d-address" type="text" value={d.address} placeholder={d.provider === "microsoft-decision" ? "your Foundry endpoint" : "the provider's own"}
                onInput={(e) => set({ address: (e.target as HTMLInputElement).value })} />
            </>}
            <label>Agent types</label>
            <div>{types.map((t) => <label style="margin-inline-end: 10px"><input type="checkbox" checked={d.agents.includes(t)}
              onChange={(e) => set({ agents: (e.target as HTMLInputElement).checked ? [...d.agents, t] : d.agents.filter((x) => x !== t) })} /> {t}</label>)}</div>
            <label for="d-pick">The answer</label>
            <select id="d-pick" value={d.pick} onChange={(e) => set({ pick: (e.target as HTMLSelectElement).value })}>
              <option value="top">the most probable option</option>
              <option value="sample">picked from the probabilities with the model's random numbers (replays exactly)</option>
            </select>
            <div />
            <button class="btn small" onClick={() => { const { [selected]: _, ...rest } = s.decisions; onChange({ ...s, decisions: rest }); onSelect(Object.keys(rest)[0] ?? ""); }}>Delete the decision</button>
          </div>
        )}
      </section>
      <aside><p class="muted small">In NetLogo: <code>let option llm-decide "{selected || "name"}"</code>; <code>llm-probabilities "{selected || "name"}"</code> reports [[option probability] …].</p></aside>
    </div>
  );
}


