// An approval card on the phone, in Requests and in the chat: approve or reject, as the
// phone's level allows (the companion checks it again).

import { useState } from "preact/hooks";
import { api } from "./api";
import { type Card, refreshState } from "./state";

export function Approval({ c }: { c: Card }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const answer = async (approve: boolean) => {
    setBusy(true);
    setError(null);
    try { await api("POST", "/api/answer", { card: c.id, approve }); }
    catch (e) { setError(e instanceof Error ? e.message : String(e)); }
    setBusy(false);
    void refreshState();
  };
  const ch = c.change;
  return (
    <article class="card stack">
      <div class="title">{c.summary || c.capability || "A request"}</div>
      <div class="muted small">{c.kind === "connect" ? `${c.actor} wants to connect` : c.actor + (c.capability ? ` · ${c.capability}` : "")}</div>
      {c.project && <div class="muted small">{c.project}</div>}
      {ch && (
        <details>
          <summary>{(ch.summary || "The change") + (ch.line ? ` (line ${ch.line})` : "")}</summary>
          {ch.removed && <><div class="muted small">Removed</div><pre>{ch.removed}</pre></>}
          {ch.inserted && <><div class="muted small">Added</div><pre>{ch.inserted}</pre></>}
        </details>
      )}
      {c.kind === "result" && (
        <details>
          <summary>What would be sent (the project is set to local only)</summary>
          <pre>{c.result ?? ""}</pre>
        </details>
      )}
      <div class="row">
        <button disabled={busy} onClick={() => void answer(false)}>{c.kind === "result" ? "Withhold" : "Reject"}</button>
        <button class="primary" disabled={busy} onClick={() => void answer(true)}>{c.kind === "result" ? "Send" : "Approve"}</button>
      </div>
      {error && <p class="err small" role="alert">{error}</p>}
    </article>
  );
}
