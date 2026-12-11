// The phone app of the mobile companion, served by
// crates/logos-app/src/companion.rs over HTTPS: the models open on the desktop,
// their Interface with its live view, Code, Flowchart and Info; the assistant chat; the approval
// cards and experiments; this phone's level.

import "./mobile.css";
import { render } from "preact";
import { useEffect, useState } from "preact/hooks";
import { render as markdown } from "../info/markdown";
import { api, setToken, token } from "./api";
import { Approval } from "./approval";
import { ChatTab } from "./chat";
import { CodeView, codeTarget } from "./code";
import { FlowView } from "./flow";
import { Install, listenForInstall } from "./install";
import { InterfaceView } from "./interface";
import {
  type Experiment, type Level, choose, current, live, models, problem, shown, start,
  state, stop,
} from "./state";

const LEVELS: Record<Level, string> = {
  view: "View: this phone sees everything here and can reject requests.",
  run: "View and run: it also runs models, changes their settings, and approves requests that don't edit.",
  edit: "Edit: it also approves requests that edit.",
};

function pairingCode(): string | null {
  const code = location.hash.slice(1);
  return /^[0-9a-f]{64}$/.test(code) ? code : null;
}

function App() {
  const [code, setCode] = useState(pairingCode());
  const paired = token.value !== null;
  useEffect(() => {
    if (paired && !code) start();
    else stop();
    return stop;
  }, [paired, code]);
  if (code) return <Pair code={code} done={() => { history.replaceState(null, "", "/"); setCode(null); }} />;
  if (!paired) return <NotPaired />;
  return <Main />;
}

function Pair({ code, done }: { code: string; done: () => void }) {
  const [name, setName] = useState("Phone");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const pair = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await api<{ token: string }>("POST", "/api/pair", { code, name });
      setToken(r.token);
      done();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setBusy(false);
    }
  };
  return (
    <main class="page">
      <section class="card stack">
        <h1>Pair this phone with Logos</h1>
        <p class="muted">It will see the models open in Logos, the experiments running and the requests waiting for
          your approval. What it may change, you choose in Logos: Settings, Mobile companion. It starts at View.</p>
        <label class="setting"><span>Name shown in Logos</span>
          <input value={name} autocomplete="off" onInput={(e) => setName((e.target as HTMLInputElement).value)} /></label>
        <button class="primary" disabled={busy} onClick={() => void pair()}>{busy ? "Pairing…" : "Pair this phone"}</button>
        {error && <p class="err" role="alert">{error}</p>}
      </section>
    </main>
  );
}

function NotPaired() {
  return (
    <main class="page">
      <section class="card stack">
        <h1>This phone isn't paired</h1>
        <p class="muted">In Logos, open Settings, then Mobile companion, and scan the QR code with this phone.</p>
      </section>
    </main>
  );
}

type Tab = "model" | "chat" | "requests" | "phone";

function Main() {
  const [tab, setTab] = useState<Tab>("model");
  const s = state.value;
  const waiting = s?.approvals.length ?? 0;
  return (
    <div class="app">
      <header class="top">
        <strong>Logos</strong>
        <span class="muted small grow">{s?.device ? `· ${s.device}` : ""}</span>
        <span class={live.value ? "small ok" : "small muted"} role="status">{live.value ? "live" : "reconnecting…"}</span>
      </header>
      {problem.value && <p class="err banner" role="alert">{problem.value}</p>}
      <main class="page">
        {tab === "model" && <ModelTab level={s?.level ?? "view"} />}
        {tab === "chat" && <ChatTab level={s?.level ?? "view"} />}
        {tab === "requests" && <Requests />}
        {tab === "phone" && <Phone />}
      </main>
      <nav class="tabs" aria-label="Sections">
        <button aria-current={tab === "model" ? "page" : undefined} onClick={() => setTab("model")}>Model</button>
        <button aria-current={tab === "chat" ? "page" : undefined} onClick={() => setTab("chat")}>Chat</button>
        <button aria-current={tab === "requests" ? "page" : undefined} onClick={() => setTab("requests")}>
          Requests{waiting > 0 && <span class="badge" aria-label={`${waiting} waiting`}>{waiting}</span>}
        </button>
        <button aria-current={tab === "phone" ? "page" : undefined} onClick={() => setTab("phone")}>This phone</button>
      </nav>
    </div>
  );
}

type ModelView = "interface" | "code" | "flow" | "info";

function ModelTab({ level }: { level: Level }) {
  const [view, setView] = useState<ModelView>("interface");
  const list = models.value;
  const s = shown.value;
  if (list === null) return <p class="muted">Loading…</p>;
  if (list.length === 0) {
    return <p class="muted">No model is shared with this phone. In Logos, turn on Remote control next to a model's tabs, and
      it shows here.</p>;
  }
  return (
    <div class="stack">
      {list.length > 1 ? (
        <select aria-label="Model" value={String(current.value ?? "")} onChange={(e) => void choose(Number((e.target as HTMLSelectElement).value))}>
          {list.map((m) => <option key={m.id} value={String(m.id)}>{m.name}{m.running ? " (running)" : ""}</option>)}
        </select>
      ) : <h1 class="model-name">{list[0].name}</h1>}
      <div class="segmented" role="tablist">
        <button role="tab" aria-selected={view === "interface"} onClick={() => setView("interface")}>Interface</button>
        <button role="tab" aria-selected={view === "code"} onClick={() => setView("code")}>Code</button>
        <button role="tab" aria-selected={view === "flow"} onClick={() => setView("flow")}>Flowchart</button>
        <button role="tab" aria-selected={view === "info"} onClick={() => setView("info")}>Info</button>
      </div>
      {!s ? <p class="muted">Loading…</p>
        : view === "interface" ? <InterfaceView s={s} canRun={level !== "view"} />
        : view === "code" ? <CodeView key={s.model.id} id={s.model.id} />
        : view === "flow" ? (
          <FlowView key={s.model.id} id={s.model.id} level={level}
            onShowCode={(offset) => { codeTarget.model = s.model.id; codeTarget.offset = offset; setView("code"); }} />
        )
        : s.model.info.trim()
          ? <article class="info" dangerouslySetInnerHTML={{ __html: markdown(s.model.info) }} />
          : <p class="muted">This model has no Info text.</p>}
    </div>
  );
}

function Requests() {
  const s = state.value;
  if (!s) return <p class="muted">Loading…</p>;
  return (
    <div class="stack">
      <h2>Waiting for your answer</h2>
      {s.approvals.length ? s.approvals.map((c) => <Approval key={c.id} c={c} />) : <p class="muted">Nothing is waiting.</p>}
      <h2>Experiments</h2>
      {s.experiments.length ? s.experiments.map((x) => <ExperimentCard key={x.id} x={x} />)
        : <p class="muted">No experiments have run since Logos started.</p>}
    </div>
  );
}

function duration(s: number): string {
  s = Math.round(s || 0);
  if (s < 60) return `${s} s`;
  if (s < 3600) return `${Math.floor(s / 60)} min ${s % 60} s`;
  return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
}

function ExperimentCard({ x }: { x: Experiment }) {
  const pct = x.total ? Math.round((100 * x.done) / x.total) : 0;
  const active = ["starting", "running", "stopping"].includes(x.state);
  return (
    <article class="card stack">
      <div class="title">{x.name}</div>
      <div class="muted small">
        {(x.model ? `${x.model} · ` : "") + `${x.state} · ${x.done} of ${x.total} runs`
          + (x.failed ? ` · ${x.failed} failed` : "") + ` · ${duration(x.elapsed)}`}
      </div>
      <div class="bar" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}><span style={{ width: `${pct}%` }} /></div>
      {active && x.running.length > 0 && (
        <ul class="runs">{x.running.map((r) => <li key={r.run}>Run {r.run}: step {r.steps}{r.settings ? ` · ${r.settings}` : ""}</li>)}</ul>
      )}
      {x.error && <div class="err small">{x.error}</div>}
    </article>
  );
}

function Phone() {
  const s = state.value;
  const forget = async () => {
    if (!confirm("Forget this phone? It will need a new QR code to pair again.")) return;
    try { await api("POST", "/api/forget"); } catch { /* removed already */ }
    setToken(null);
  };
  return (
    <div class="stack">
      <section class="card stack">
        <div class="title">{s?.device ?? "This phone"}</div>
        <p class="muted small">{s ? LEVELS[s.level] : ""}</p>
        <p class="muted small">You change what this phone may do in Logos: Settings, Mobile companion.</p>
      </section>
      <Install />
      <button onClick={() => void forget()}>Forget this phone</button>
    </div>
  );
}

listenForInstall();
render(<App />, document.getElementById("app")!);
