// Settings' AI features page, the AI and GABM switches, and its Providers and keys
// page, the provider settings shared by the assistant and the LLM bridge, chat models and
// decision APIs. Keys go to the credential store at user scope; Settings shows them
// masked.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { checkAgentName, CLIENT_KEY_ENV, KEY_ENV, mcpEntry, scriptLine } from "../assistant/localagents";
import { needsPdfSwitch, PDF_COST_NOTE, PDF_MODES, PDF_SETTING_KEY, pdfMode, type PdfMode } from "../assistant/pdfsetting";
import { approvedServers } from "../assistant/llmhosts";
import { nameId, Row, Section, Toggle } from "./settingrow";
import { model, neverAskAddress, saveSettings, settings, showToast } from "../state";
import { styleOf } from "../interface/style";
import { $t } from "../i18n";

/** The assistant and agent connections. On until the first-time walkthrough asks. */
export function aiSetting(): boolean { return settings.value.aiFeatures !== false; }
/** Whether the assistant shows, and everything that asks it: the setting, unless the open model
 * came from a Logos assignment that turns the assistant off, whatever the setting says.
 * The student's other models are unaffected. */
export function aiOn(): boolean { return aiSetting() && !model.value?.assistantOff; }
/** The LLM bridge, decision APIs, recording and the call log; separate from `aiOn`. */
export function gabmOn(): boolean { return settings.value.gabmFeatures !== false; }

interface Kind { kind: string; label: string; decision: boolean; defaultKeyName: string | null; needsEndpoint: boolean }
interface Provider { kind: string; model?: string | null; endpoint?: string | null; keyName?: string | null; takesPdfs?: boolean | null }
interface KeysView { needsPassphrase: boolean; keys: { name: string; masked: string | null }[] }

function providers(): Provider[] {
  return ((settings.value.providers as Provider[] | undefined) ?? []).filter((p) => p && typeof p.kind === "string");
}

export function AiPage() {
  const ai = aiSetting();
  const modern = styleOf(settings.value.interfaceStyle) === "modern";
  const gabm = gabmOn();
  const off = neverAskAddress.value.length;
  const approved = approvedServers(settings.value.llmApprovedHosts);
  return (
    <>
      <Section title={$t("aisettings.on_or_off")}>
        <Row id="ai-features" note={model.value?.assistantOff ? `${model.value.name} comes from an assignment that turns the assistant off: it stays off for that model whatever this says. Your other models are unaffected.` : undefined}>
          <Toggle id="ai-features" on={ai} onChange={(on) => saveSettings({ aiFeatures: on })} /></Row>
        <Row id="gabm-features"><Toggle id="gabm-features" on={gabm} onChange={(on) => saveSettings({ gabmFeatures: on })} /></Row>
      </Section>
      <Section title={$t("aisettings.the_assistant_s_chat")}>
        {ai ? <>
          <Row id="floating-assistant" note={modern ? "Modern always uses the floating assistant; this is for Classic." : undefined}>
            <Toggle id="floating-assistant" on={modern || settings.value.floatingAssistant === true}
              onChange={(on) => { if (!modern) void saveSettings({ floatingAssistant: on }); }} />
          </Row>
          <PdfSetting />
        </> : <Row id="pdfs" note="Turn on AI features, above, to use the assistant." />}
      </Section>
      <Section title={$t("aisettings.models_that_call_language_models")}>
        <Row id="address-prompts" note={off ? `Turned off for ${off} model${off === 1 ? "" : "s"} until Logos closes.` : "Logos asks for every model."}>
          <button class="btn" disabled={!off} onClick={() => { neverAskAddress.value = []; }}>{$t("aisettings.turn_back_on")}</button>
        </Row>
        <Row id="llm-hosts" note={approved.length ? `Approved: ${approved.join(", ")}. Servers on this computer never ask.` : "None yet: Logos asks the first time a model sends to a server. Servers on this computer never ask."}>
          <button class="btn" disabled={!approved.length} onClick={() => { void saveSettings({ llmApprovedHosts: [] }); }}>{$t("aisettings.forget_them_all")}</button>
        </Row>
        <LimitRow id="llm-max-calls" settingKey="llmMaxCalls" what="calls" />
        <LimitRow id="llm-max-tokens" settingKey="llmMaxTokens" what="tokens" />
      </Section>
    </>
  );
}

/** A limit on one run's `llm:` calls or tokens: blank is no limit (the default). */
function LimitRow({ id, settingKey, what }: { id: string; settingKey: string; what: string }) {
  const v = settings.value[settingKey];
  const shown = typeof v === "number" && v > 0 ? String(v) : "";
  return (
    <Row id={id} note={shown ? `A run stops its next ${what === "calls" ? "call" : "call"} once ${shown} ${what} are used, and the Command Center shows the count. Applies to NetLogo's llm: extension on the native engine, to models opened after you change it.` : `Blank: no limit. Set one to stop a run that makes more ${what} than you intend.`}>
      <input type="number" min="1" step="1" aria-labelledby={nameId(id)} value={shown} placeholder={$t("aisettings.no_limit")}
        onChange={(e) => {
          const n = Math.floor(Number((e.target as HTMLInputElement).value));
          void saveSettings({ [settingKey]: Number.isFinite(n) && n > 0 ? n : null });
        }} />
    </Row>
  );
}

/** How the assistant sends the PDFs attached to a message. */
export function PdfSetting() {
  const mode = pdfMode(settings.value[PDF_SETTING_KEY]);
  return (
    <Row id="pdfs" note={
      <>
        {mode === "native" && "A PDF goes to the provider as itself where the provider takes PDFs and the file is at most 20 MB and 100 pages; any other PDF goes as extracted text with page markers. "}
        {mode === "text" && "Every PDF goes as extracted text with page markers, whatever the provider. "}
        {mode === "ask" && "Each PDF you attach has a choice on its chip, as the PDF itself or as text; it starts as the PDF itself. "}
        Ollama always gets text.
        <span class="set-warn" role="note"><b>{$t("aisettings.text_is_cheaper_but_figures_and")}</b> {PDF_COST_NOTE}</span>
      </>}>
      <select aria-labelledby={nameId("pdfs")} value={mode}
        onChange={(e) => { void saveSettings({ [PDF_SETTING_KEY]: (e.target as HTMLSelectElement).value as PdfMode }); }}>
        {PDF_MODES.map((o) => <option value={o.value}>{o.label}</option>)}
      </select>
    </Row>
  );
}

/** The chat models and decision APIs, shown while either switch on the AI features page is on. */
export function ProvidersPage() {
  const ai = aiSetting();
  const gabm = gabmOn();
  if (!ai && !gabm) {
    return (
      <Section title={$t("aisettings.chat_models")}>
        <Row id="chat-models" note="Turn on AI features, or Models that call language models, on the AI features page to set providers." />
      </Section>
    );
  }
  return <Providers decisions={gabm} />;
}

function Providers({ decisions }: { decisions: boolean }) {
  const [kinds, setKinds] = useState<Kind[]>([]);
  const [keys, setKeys] = useState<KeysView | null>(null);
  const list = providers();
  const shown = kinds.filter((k) => decisions || !k.decision);
  const keyName = (k: Kind, p?: Provider) => (p?.keyName || k.defaultKeyName || "");
  const names = shown.map((k) => keyName(k, list.find((p) => p.kind === k.kind))).filter(Boolean);
  const refreshKeys = () => {
    if (!names.length) return;
    invoke<KeysView>("provider_keys", { names }).then(setKeys).catch(() => setKeys(null));
  };
  useEffect(() => { invoke<Kind[]>("provider_kinds").then(setKinds).catch(() => setKinds([])); }, []);
  useEffect(refreshKeys, [names.join(" ")]);
  const update = (kind: string, patch: Partial<Provider> | null) => {
    const others = list.filter((p) => p.kind !== kind);
    const current = list.find((p) => p.kind === kind) ?? { kind };
    const raw = (settings.value.providers as unknown[] | undefined) ?? [];
    // Entries this version doesn't know (a provider added later) are kept as they are.
    const unknown = raw.filter((p) => !kinds.some((k) => k.kind === (p as Provider)?.kind));
    saveSettings({ providers: [...unknown, ...others, ...(patch === null ? [] : [{ ...current, ...patch }])] });
  };
  const row = (k: Kind) => {
    const p = list.find((x) => x.kind === k.kind);
    const name = keyName(k, p);
    const masked = keys?.keys.find((x) => x.name === name)?.masked;
    return (
      <div class="provider" role="group" aria-label={k.label}>
        <label class="provider-use">
          <input type="checkbox" checked={!!p} onChange={(e) => update(k.kind, (e.target as HTMLInputElement).checked ? {} : null)} />
          {k.label}
        </label>
        {p && (
          <div class="provider-fields">
            <label>{$t("aisettings.model")} <input type="text" value={p.model ?? ""} placeholder={$t("aisettings.model_name_or_version")}
              onChange={(e) => update(k.kind, { model: (e.target as HTMLInputElement).value || null })} /></label>
            <label>{k.needsEndpoint ? "Endpoint" : "Endpoint (optional)"} <input type="text" value={p.endpoint ?? ""}
              placeholder={k.kind === "ollama" ? "http://localhost:11434" : k.needsEndpoint ? "Required" : "The provider's own"}
              onChange={(e) => update(k.kind, { endpoint: (e.target as HTMLInputElement).value || null })} /></label>
            <label>{$t("aisettings.key_name")} <input type="text" value={p.keyName ?? ""} placeholder={k.defaultKeyName ?? "No key needed"}
              onChange={(e) => update(k.kind, { keyName: (e.target as HTMLInputElement).value || null })} /></label>
            {name && <KeyField name={name} masked={masked ?? null} locked={!!keys?.needsPassphrase} onSaved={refreshKeys} />}
            {needsPdfSwitch(k.kind, p.endpoint) && (
              <div class="pdf-endpoint">
                <label>
                  <input type="checkbox" checked={p.takesPdfs === true}
                    onChange={(e) => update(k.kind, { takesPdfs: (e.target as HTMLInputElement).checked })} />
                  {" "}This endpoint takes PDFs
                </label>
                <p class="muted small">
                  {$t("aisettings.off_pdfs_go_to_this_endpoint")}
                </p>
              </div>
            )}
          </div>
        )}
      </div>
    );
  };
  return (
    <>
      <Section title={$t("aisettings.chat_models")}>
        <Row id="chat-models" wide
          desc={`The providers the assistant uses${decisions ? ", and models through the LLM bridge" : ""}. Tick one to use it, then give its model and its key.`}>
          <div class="providers">{shown.filter((k) => !k.decision).map(row)}</div>
        </Row>
      </Section>
      <Section title={$t("aisettings.decision_apis")}>
        {decisions
          ? <Row id="decision-apis" wide><div class="providers">{shown.filter((k) => k.decision).map(row)}</div></Row>
          : <Row id="decision-apis" note="Turn on Models that call language models, on the AI features page, to set decision APIs." />}
      </Section>
    </>
  );
}

function KeyField({ name, masked, locked, onSaved }: { name: string; masked: string | null; locked: boolean; onSaved: () => void }) {
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState("");
  if (locked) return <p class="muted small">{$t("aisettings.unlock_the_secrets_file_in_a", { name: name })}</p>;
  const save = async () => {
    try {
      await invoke("provider_key_set", { name, value });
      setValue(""); setEditing(false); onSaved();
      showToast(`${name} saved in the credential store`);
    } catch (e) { showToast(errorText(e)); }
  };
  return (
    <div class="key-field">
      <span>{name}: {masked ? <code>{masked}</code> : <span class="muted">{$t("aisettings.not_set")}</span>}</span>
      {editing ? (
        <>
          <input type="password" aria-label={`Value of ${name}`} value={value} autoFocus
            onInput={(e) => setValue((e.target as HTMLInputElement).value)}
            onKeyDown={(e) => { if (e.key === "Enter" && value) save(); if (e.key === "Escape") { e.stopPropagation(); setEditing(false); } }} />
          <button class="btn small primary" disabled={!value} onClick={save}>{$t("aisettings.save")}</button>
          <button class="btn small" onClick={() => { setValue(""); setEditing(false); }}>{$t("aisettings.cancel")}</button>
        </>
      ) : (
        <button class="btn small" onClick={() => setEditing(true)}>{masked ? "Change…" : "Set…"}</button>
      )}
    </div>
  );
}

interface LocalAgent { id: string; name: string; madeMs: number; connected: boolean }

/** Agents connected through MCP that the user marked as running their model on this computer.
 * Projects whose data may go only to local providers give their data
 * to these, under their grants, and to no other agent. The mark is a key Logos makes and shows
 * once, never the name an agent reports, which any agent could copy. */
export function LocalAgents() {
  const [list, setList] = useState<LocalAgent[]>([]);
  const [name, setName] = useState("");
  const [made, setMade] = useState<{ name: string; key: string } | null>(null);
  const load = () => { invoke<LocalAgent[]>("local_agents").then(setList).catch(() => setList([])); };
  useEffect(load, []);
  const problem = name ? checkAgentName(name, list.map((a) => a.name)) : null;
  const add = async () => {
    const why = checkAgentName(name, list.map((a) => a.name));
    if (why) { showToast(why); return; }
    try {
      setMade(await invoke<{ name: string; key: string }>("local_agent_add", { name: name.trim() }));
      setName(""); load();
    } catch (e) { showToast(errorText(e)); }
  };
  const copy = (text: string) => navigator.clipboard?.writeText(text).then(() => showToast($t("aisettings.copied"))).catch(() => showToast($t("aisettings.select_the_text_and_copy_it")));
  return (
    <Row id="local-agents" wide note={
      <>
        {$t("aisettings.a_project_can_be_set_to")}
        <span class="set-warn">{$t("aisettings.a_script_gives_the_key_as")} <code>key=</code> {$t("aisettings.to")} <code>logos_client.connect</code>, or in the environment
          variable {CLIENT_KEY_ENV}; an agent gives it to <code>logos mcp</code> {$t("aisettings.as_key_env", { KEY_ENV: KEY_ENV })}</span>
        <span class="set-warn"><b>{$t("aisettings.mark_a_program_as_local_only")}</b> Logos can't check this. An agent with
          the key whose model runs on a server would send the project's data to that server.</span>
      </>}>
    <div class="local-agents">
      {list.length > 0 && (
        <ul class="allowed-clients">
          {list.map((a) => (
            <li>
              <b>{a.name}</b> <span class="muted small">marked {new Date(a.madeMs).toLocaleDateString()}{a.connected ? " · connected now" : ""}</span>
              <button class="btn small" onClick={async () => {
                try { await invoke("local_agent_remove", { id: a.id }); if (made?.name === a.name) setMade(null); load(); showToast(`${a.name} is no longer a local agent`); }
                catch (e) { showToast(errorText(e)); }
              }}>{$t("aisettings.remove")}</button>
            </li>
          ))}
        </ul>
      )}
      {list.length > 0 && <p class="muted small">{$t("aisettings.removing_one_stops_its_key_working")}</p>}
      <div class="key-field">
        <label>{$t("aisettings.agent")} <input type="text" value={name} placeholder={$t("aisettings.such_as_continue_with_ollama")}
          onInput={(e) => setName((e.target as HTMLInputElement).value)}
          onKeyDown={(e) => { if (e.key === "Enter") void add(); }} /></label>
        <button class="btn small" disabled={!name.trim() || !!problem} onClick={add}>{$t("aisettings.mark_as_local")}</button>
      </div>
      {problem && <p class="muted small" role="alert">{problem}</p>}
      {made && (
        <div class="local-agent-key" role="group" aria-label={`The key for ${made.name}`}>
          <p class="small">{$t("aisettings.the_key_for")} <b>{made.name}</b>{$t("aisettings.copy_it_now_logos_keeps_only")}</p>
          <div class="key-field"><code>{made.key}</code> <button class="btn small" onClick={() => copy(made.key)}>{$t("aisettings.copy_key")}</button></div>
          <p class="muted small">{$t("aisettings.give_it_to_the_agent_as", { KEY_ENV: KEY_ENV })} <code>logos mcp</code> server, in the
            agent's own settings, for example:</p>
          <pre class="small">{mcpEntry(made.key)}</pre>
          <p class="muted small">{$t("aisettings.for_a_python_script_give_it")} <code>connect</code>, or set {CLIENT_KEY_ENV} where the script runs:</p>
          <pre class="small">{scriptLine(made.key)}</pre>
          <p class="muted small">Keep the key out of files you share or put under version control (a project's .mcp.json often is).
            Anyone with the key can connect as this local agent.</p>
          <button class="btn small" onClick={() => setMade(null)}>{$t("aisettings.done")}</button>
        </div>
      )}
    </div>
    </Row>
  );
}
