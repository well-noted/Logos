// The LLM call log: one run's recorded calls, with provider
// totals, filters, a timeline of calls per step, the calls table and a detail pane that states
// the reasoning status explicitly. Also the session's token and cost totals for the status bar.

import { useEffect, useMemo, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { signal } from "@preact/signals";
import { errorText } from "../ipc";
import { model, openDoc, showToast } from "../state";
import { $t } from "../i18n";

interface Tokens { input?: number; output?: number; reasoning?: number }
interface Call {
  run: number; seq: number; provider: string; started: string; elapsedMs: number; method: string; path: string;
  upstream: string; request: unknown; status: number; contentType?: string; response: string;
  stream?: { ms: number; data: string }[]; model?: string; settings: Record<string, unknown>; text?: string;
  tokens: Tokens; reasoning: { status: string; text?: string }; agent?: string; step?: string;
  cached?: boolean; replayed?: boolean; error?: string; cost: number | null; retried: boolean; ok: boolean;
}
interface Total { provider: string; calls: number; inputTokens: number; outputTokens: number; cost: number; unpriced: boolean }
interface RunCalls { run: number; calls: number; inputTokens: number; outputTokens: number; cost: number | null; errors: number }

const REASONING: Record<string, string> = {
  "returned": "Returned: the provider returned the model's reasoning, shown below.",
  "summarized-by-provider": "Summarized by provider: the provider returned a summary of the reasoning, not the reasoning itself.",
  "redacted-or-encrypted": "Redacted or encrypted: the provider returned the reasoning in a form that can't be read.",
  "not-provided": "Not provided: no reasoning came back. The model may not reason, may not have been asked to, or the provider keeps it hidden.",
};
const SHORT: Record<string, string> = {
  "returned": "returned", "summarized-by-provider": "summarized", "redacted-or-encrypted": "redacted", "not-provided": "—",
};

function money(x: number | null | undefined, currency: string) {
  return x == null ? "—" : `${x < 0.01 && x > 0 ? x.toFixed(4) : x.toFixed(2)} ${currency}`;
}

/** The text of a request's messages, for display and search. */
function promptText(req: unknown): string {
  if (!req || typeof req !== "object") return String(req ?? "");
  const r = req as Record<string, unknown>;
  const parts: string[] = [];
  const sys = r.system ?? r.systemInstruction ?? r.instructions;
  if (sys) parts.push(`system: ${typeof sys === "string" ? sys : JSON.stringify(sys)}`);
  const msgs = (r.messages ?? r.contents ?? r.input ?? r.prompt) as unknown;
  if (Array.isArray(msgs)) {
    for (const m of msgs) {
      const mm = m as Record<string, unknown>;
      const role = (mm.role as string) ?? "user";
      const content = mm.content ?? mm.parts;
      parts.push(`${role}: ${typeof content === "string" ? content : JSON.stringify(content)}`);
    }
  } else if (msgs != null) parts.push(typeof msgs === "string" ? msgs : JSON.stringify(msgs));
  return parts.join("\n\n");
}

export function CallLogDoc({ dir, run: initialRun, name }: { dir: string; run: number; name: string }) {
  const [runs, setRuns] = useState<RunCalls[]>([]);
  const [run, setRun] = useState(initialRun);
  const [data, setData] = useState<{ calls: Call[]; totals: Total[]; currency: string } | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [agent, setAgent] = useState("");
  const [stepFrom, setStepFrom] = useState("");
  const [stepTo, setStepTo] = useState("");
  const [provider, setProvider] = useState("");
  const [status, setStatus] = useState("");
  const [search, setSearch] = useState("");
  useEffect(() => {
    invoke<{ runs: RunCalls[] }>("llm_runs", { dir }).then((r) => setRuns(r.runs)).catch((e) => showToast(errorText(e)));
  }, [dir]);
  useEffect(() => {
    setData(null);
    setSelected(null);
    invoke<{ calls: Call[]; totals: Total[]; currency: string }>("llm_calls", { dir, run }).then(setData).catch((e) => showToast(errorText(e)));
  }, [dir, run]);

  const calls = data?.calls ?? [];
  const providers = useMemo(() => [...new Set(calls.map((c) => `${c.provider}/${c.model ?? "?"}`))], [calls]);
  const shown = calls.filter((c) => {
    if (agent && !(c.agent ?? "").toLowerCase().includes(agent.toLowerCase())) return false;
    const step = c.step != null ? Number(c.step) : NaN;
    if (stepFrom && !(step >= Number(stepFrom))) return false;
    if (stepTo && !(step <= Number(stepTo))) return false;
    if (provider && `${c.provider}/${c.model ?? "?"}` !== provider) return false;
    if (status === "ok" && !c.ok) return false;
    if (status === "error" && c.ok) return false;
    if (status === "retried" && !c.retried) return false;
    if (search) {
      const q = search.toLowerCase();
      if (!promptText(c.request).toLowerCase().includes(q) && !(c.text ?? c.response).toLowerCase().includes(q)) return false;
    }
    return true;
  });
  const sel = calls.find((c) => c.seq === selected);
  const recordingState = calls.some((c) => c.replayed) ? "replayed" : calls.some((c) => c.cached) ? "recorded, some from the cache" : "recorded";
  const currency = data?.currency ?? "USD";
  const replay = async () => {
    const m = model.value;
    if (!m) return showToast($t("calllog.open_the_model_to_replay_its"));
    try {
      const id = await invoke<number>("experiment_run", {
        id: m.id, name, settings: { workers: 1, updatePlots: false, outputs: [], llm: {} }, resume: null, replay: dir,
      });
      openDoc({ id: `dash-${id}`, kind: "dashboard", runId: id, name });
    } catch (e) { showToast(errorText(e)); }
  };

  return (
    <div class="doc-page calllog">
      <h2>LLM calls: {name} <span class="muted" style="font-weight: 400; font-size: 14px">{recordingState}</span></h2>
      <div class="actions" style="display: flex; gap: 8px; align-items: center; flex-wrap: wrap">
        <label for="cl-run">Run</label>
        <select id="cl-run" value={run} onChange={(e) => setRun(Number((e.target as HTMLSelectElement).value))}>
          {runs.map((r) => <option value={r.run}>{r.run === 0 ? "outside runs" : `run ${r.run}`} ({r.calls} calls)</option>)}
          {!runs.some((r) => r.run === run) && <option value={run}>run {run}</option>}
        </select>
        <span style="flex: 1" />
        <button class="btn" onClick={replay} title="Run the recorded runs again, answering every call from the recording, with network access to providers refused">Replay</button>
        <button class="btn small" onClick={async () => {
          try { const p = await invoke<string>("llm_prices_path"); showToast(`Price table: ${p}`); } catch (e) { showToast(errorText(e)); }
        }}>Price table</button>
      </div>
      <div role="status" style="margin: 8px 0">
        {(data?.totals ?? []).map((t) => (
          <span class="stat"><b>{t.calls}</b><span>{t.provider}: {t.inputTokens} in, {t.outputTokens} out, {t.unpriced && t.cost === 0 ? "no price" : money(t.cost, currency)}{t.unpriced && t.cost > 0 ? " (some unpriced)" : ""}</span></span>
        ))}
        {data && calls.length === 0 && <span class="muted">No calls were recorded for this run.</span>}
      </div>
      <Timeline calls={shown} selected={selected} onSelect={setSelected} />
      <div class="filters" style="display: flex; gap: 8px; flex-wrap: wrap; margin: 8px 0">
        <label>Agent <input type="text" value={agent} placeholder="who or breed" style="width: 110px" onInput={(e) => setAgent((e.target as HTMLInputElement).value)} /></label>
        <label>Steps <input type="number" value={stepFrom} style="width: 60px" aria-label="From step" onInput={(e) => setStepFrom((e.target as HTMLInputElement).value)} />
          –<input type="number" value={stepTo} style="width: 60px" aria-label="To step" onInput={(e) => setStepTo((e.target as HTMLInputElement).value)} /></label>
        <label>Provider <select value={provider} onChange={(e) => setProvider((e.target as HTMLSelectElement).value)}>
          <option value="">all</option>{providers.map((p) => <option value={p}>{p}</option>)}</select></label>
        <label>Status <select value={status} onChange={(e) => setStatus((e.target as HTMLSelectElement).value)}>
          <option value="">all</option><option value="ok">ok</option><option value="error">error</option><option value="retried">retried</option></select></label>
        <label style="flex: 1">Search <input type="search" value={search} style="width: 100%" placeholder="prompts and responses" onInput={(e) => setSearch((e.target as HTMLInputElement).value)} /></label>
      </div>
      <div style="display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 2fr); gap: 14px">
        <div style="overflow: auto; max-height: 520px">
          <table class="grid-table" aria-label="Calls">
            <thead><tr><th>#</th><th>Step</th><th>Agent</th><th>Provider/model</th><th>Tokens in</th><th>out</th><th>Latency</th><th>Cost</th><th>Reasoning</th><th>Status</th></tr></thead>
            <tbody>
              {shown.map((c) => (
                <tr class={`clickable${selected === c.seq ? " selected" : ""}`} tabIndex={0} onClick={() => setSelected(c.seq)}
                  onKeyDown={(e) => { if (e.key === "Enter") setSelected(c.seq); }}>
                  <td>{c.seq}</td><td>{c.step ?? ""}</td><td>{c.agent ?? ""}</td>
                  <td class="mono">{c.provider}/{c.model ?? "?"}</td>
                  <td>{c.tokens.input ?? ""}</td><td>{c.tokens.output ?? ""}</td>
                  <td>{(c.elapsedMs / 1000).toFixed(2)} s</td>
                  <td>{c.cached ? "cached" : money(c.cost, currency)}</td>
                  <td>{SHORT[c.reasoning.status] ?? c.reasoning.status}</td>
                  <td class={c.ok ? "ok" : "err"}>{c.ok ? (c.retried ? "ok, retried" : "ok") : `✕ ${c.status}`}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <CallDetail call={sel} currency={currency} />
      </div>
    </div>
  );
}

/** Calls per step, or per call when the calls carry no step, as a strip of bars. */
function Timeline({ calls, selected, onSelect }: { calls: Call[]; selected: number | null; onSelect: (seq: number) => void }) {
  const stepped = calls.some((c) => c.step != null && !Number.isNaN(Number(c.step)));
  const buckets = new Map<number, Call[]>();
  calls.forEach((c, i) => {
    const k = stepped ? Number(c.step ?? -1) : i;
    buckets.set(k, [...(buckets.get(k) ?? []), c]);
  });
  const keys = [...buckets.keys()].filter((k) => k >= 0).sort((a, b) => a - b);
  if (!keys.length) return null;
  const lo = keys[0], hi = keys[keys.length - 1];
  const span = Math.max(1, hi - lo + 1);
  const max = Math.max(...[...buckets.values()].map((v) => v.length));
  const w = 100 / span;
  return (
    <figure style="margin: 0">
      <svg viewBox="0 0 100 24" preserveAspectRatio="none" style="width: 100%; height: 48px; display: block" role="img"
        aria-label={stepped ? `Calls per step, steps ${lo} to ${hi}` : "Calls in order"}>
        {keys.map((k) => {
          const v = buckets.get(k)!;
          const h = (22 * v.length) / max;
          const on = v.some((c) => c.seq === selected);
          return <rect x={(k - lo) * w} y={24 - h} width={Math.max(w * 0.8, 0.3)} height={h} class={on ? "tl-bar on" : "tl-bar"}
            onClick={() => onSelect(v[0].seq)}><title>{stepped ? `step ${k}` : `call ${v[0].seq}`}: {v.length} call(s)</title></rect>;
        })}
      </svg>
      <figcaption class="muted" style="font-size: 11px">{stepped ? `Calls per step (${lo}–${hi})` : "Calls in order; tag calls with agent and step to see them by step"}</figcaption>
    </figure>
  );
}

function CallDetail({ call, currency }: { call?: Call; currency: string }) {
  if (!call) return <div class="card muted">Select a call to see its request, response and reasoning.</div>;
  const [showRaw, setShowRaw] = useState(false);
  return (
    <div class="card" style="overflow: auto; max-height: 520px" aria-label={`Call ${call.seq}`}>
      <h3 style="margin-top: 0">Call {call.seq} <span class="muted" style="font-weight: 400">{call.method} {call.path}</span></h3>
      <p class="muted" style="font-size: 12px">{call.started} · {call.upstream} · {(call.elapsedMs / 1000).toFixed(2)} s · {money(call.cost, currency)}
        {call.cached ? " · from the cache" : ""}{call.replayed ? " · from the recording" : ""}</p>
      {call.error && <p class="err">{call.error}</p>}
      <h4>Request</h4>
      <pre class="wrap">{promptText(call.request)}</pre>
      {Object.keys(call.settings ?? {}).length > 0 && <p class="muted mono" style="font-size: 12px">{JSON.stringify(call.settings)}</p>}
      <h4>Response</h4>
      <pre class="wrap">{call.text ?? call.response}</pre>
      <h4>Reasoning</h4>
      <p><b>{REASONING[call.reasoning.status] ?? call.reasoning.status}</b></p>
      {call.reasoning.text && <pre class="wrap">{call.reasoning.text}</pre>}
      <p class="muted" style="font-size: 12px">Tokens: {call.tokens.input ?? "?"} in, {call.tokens.output ?? "?"} out{call.tokens.reasoning != null ? `, ${call.tokens.reasoning} reasoning` : ""}</p>
      {call.stream && <p class="muted" style="font-size: 12px">Streamed in {call.stream.length} chunks over {(call.stream[call.stream.length - 1]?.ms / 1000).toFixed(2)} s.</p>}
      <button class="btn small" onClick={() => setShowRaw(!showRaw)} aria-expanded={showRaw}>{showRaw ? "Hide" : "Show"} raw request and response</button>
      {showRaw && <><pre class="wrap mono">{JSON.stringify(call.request, null, 2)}</pre><pre class="wrap mono">{call.response}</pre></>}
    </div>
  );
}

// ---- session totals for the status bar --------------------------------------------------

interface Usage { calls: number; inputTokens: number; outputTokens: number; cost: number; unpricedCalls: number; cachedCalls: number }
/** The latest usage of each experiment run in this session, by study. */
export const usage = signal<Record<number, { usage: Usage; currency: string }>>({});

export async function listenLlmCalls() {
  await listen<{ study: number; usage: Usage; currency: string }>("llm-call", (e) => {
    usage.value = { ...usage.value, [e.payload.study]: { usage: e.payload.usage, currency: e.payload.currency } };
  });
}

export function LlmUsageStatus() {
  const all = Object.values(usage.value);
  if (!all.length) return null;
  const tokens = all.reduce((n, u) => n + u.usage.inputTokens + u.usage.outputTokens, 0);
  const cost = all.reduce((n, u) => n + u.usage.cost, 0);
  const calls = all.reduce((n, u) => n + u.usage.calls, 0);
  const unpriced = all.some((u) => u.usage.unpricedCalls > 0);
  const currency = all[0].currency;
  return (
    <span class="status-btn" title={`Language model calls this session: ${calls}. Cost is estimated from llm-prices.toml${unpriced ? "; some calls have no price there" : ""}.`}>
      {tokens.toLocaleString()} tokens · {cost > 0 ? `≈${money(cost, currency)}` : unpriced ? "no prices" : money(0, currency)}
    </span>
  );
}
