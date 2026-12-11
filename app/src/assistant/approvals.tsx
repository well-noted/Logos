// Approval cards: calls from the local API and agents that need the user's
// answer, and a client's first connection to a project. Cards never take focus, cover the
// window or stop what the user is doing: they wait in a tray in a corner, a polite
// announcement tells screen readers one arrived, and the status bar shows how many wait. The
// user answers when ready; "Review approvals" (Ctrl+Alt+A) moves focus to the tray.

import { ElementList } from "../editor/diffview";
import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText, on } from "../ipc";
import { Icon } from "../icons";
import { flushCode } from "../editor/code";
import { addActivity, showToast } from "../state";
import { $t } from "../i18n";
import { summaryText } from "../hosttext";

export interface DiffLine {
  kind: "same" | "removed" | "added" | "gap";
  text: string;
  old?: number | null;
  new?: number | null;
}

export interface ElementChange {
  part: "code" | "info" | "widget" | "experiment" | "section";
  name: string;
  action: "added" | "removed" | "changed" | "moved";
  details: string[];
  lines: DiffLine[];
}

export interface Change {
  model: string;
  summary: string;
  unchanged: boolean;
  offset: number;
  line: number;
  removed: string;
  inserted: string;
  elements?: ElementChange[] | null;
}

export interface Card {
  /** `result`: a run result the assistant would send to a provider elsewhere under the
   * project's local-only setting; approve sends it, reject withholds it. */
  id: number; kind: "call" | "connect" | "result"; actor: string; session: number; project: string | null;
  capability: string | null; categories: string[]; summary: string; change: Change | null; canAllowInAdvance: boolean;
  /** For a `result` card: exactly what would be sent. */
  result?: string | null;
}
export interface ClientInfo {
  session: number; client: string; channel: string; project: string | null; sinceMs: number;
  /** The id of the local agent whose key it gave. */
  local?: string | null;
}

export const cards = signal<Card[]>([]);
/** Changes clients made, shown in the tray until dismissed; each can be opened to see the
 * change. */
export interface Notice { id: number; actor: string; summary: string; change: Change | null }
export const notices = signal<Notice[]>([]);
let nextNotice = 1;

/** How long an unopened notice stays. Opening it, hovering it or focusing it keeps it. */
const NOTICE_MS = 20000;

export function addNotice(actor: string, summary: string, change: Change | null) {
  const id = nextNotice++;
  notices.value = [...notices.value.slice(-4), { id, actor, summary, change }];
  announcement.value = `${actor}: ${summary}. Undo (Control Z) takes it back.`;
  setTimeout(() => {
    if (!kept.has(id)) notices.value = notices.value.filter((n) => n.id !== id);
  }, NOTICE_MS);
}
const kept = new Set<number>();
function dismiss(id: number) { kept.delete(id); notices.value = notices.value.filter((n) => n.id !== id); }
export const clients = signal<ClientInfo[]>([]);
/** Set by the assistant panel while it is open: the assistant's cards then wait in one callout
 * in the chat instead of the tray. */
export const assistantCardsInChat = signal(false);
const isAssistantCall = (c: Card) => c.kind === "call" && c.actor === "assistant";
const isAssistantResult = (c: Card) => c.kind === "result" && c.actor === "assistant";
/** The tray folded to its header; new cards still raise the count. */
const folded = signal(false);
/** The last arrival, read out by screen readers without moving focus. */
const announcement = signal("");

const CATEGORY: Record<string, string> = {
  edit: "edits to the model", run: "running model code", experiment: "experiments",
  spend: "spending through a provider", network: "network access", read: "reading",
};

function sortName(c: Card): string {
  const names = c.categories.filter((k) => k !== "read").map((k) => CATEGORY[k] ?? k);
  return names.join(" and ") || "this kind of call";
}

async function refreshClients() {
  try { clients.value = await invoke<ClientInfo[]>("api_clients"); } catch { clients.value = []; }
}

export async function listenToApprovals() {
  try { cards.value = await invoke<Card[]>("approvals_pending"); } catch { /* no host yet */ }
  void refreshClients();
  on("approval-request", (c) => {
    cards.value = [...cards.value.filter((x) => x.id !== c.id), c];
    announcement.value = `${c.actor}: ${summaryText(c.summary)}. Waiting for your answer; press Control Alt A to review.`;
  });
  on("approval-done", (e) => { cards.value = cards.value.filter((x) => x.id !== e.id); });
  on("api-clients", () => { void refreshClients(); });
}

/** Moves focus to the first waiting card (the "Review approvals" command). */
export function reviewApprovals() {
  folded.value = false;
  setTimeout(() => document.querySelector<HTMLElement>(".approvals .card-actions button")?.focus(), 0);
}

async function answer(c: Card, a: "approve" | "reject" | "session" | "sort", remember = false) {
  try {
    // An edit starts from what the user typed, even in the last quarter second.
    if (a !== "reject" && c.categories.includes("edit")) await flushCode();
    await invoke("approval_answer", { id: c.id, answer: a, remember });
    cards.value = cards.value.filter((x) => x.id !== c.id);
    const what = c.kind === "result"
      ? (a === "reject" ? `Withheld the result of ${c.capability}` : `Sent the result of ${c.capability}`)
      : `${{ approve: "Approved", reject: "Rejected", session: "Allowed for this session", sort: "Allowed in advance" }[a]}: ${summaryText(c.summary)}`;
    addActivity(what, c.actor);
  } catch (e) { showToast(errorText(e)); }
}

export function ChangePreview({ ch }: { ch: Change }) {
  const clip = (t: string) => {
    const lines = t.split("\n");
    return lines.length > 12 ? [...lines.slice(0, 12), `… ${lines.length - 12} more lines`].join("\n") : t;
  };
  if (ch.elements && ch.elements.length > 0) {
    return (
      <div class="change" aria-label={`Changes in ${ch.model}`}>
        <ElementList elements={ch.elements} compact />
      </div>
    );
  }
  return (
    <div class="change" aria-label={`Change at line ${ch.line} of the model file`}>
      <div class="muted small">{$t("approvals.line_line_of_the_model_file", { line: ch.line })}</div>
      {ch.removed && <pre class="removed" aria-label={$t("approvals.removed")}>{clip(ch.removed)}</pre>}
      {ch.inserted && <pre class="inserted" aria-label={$t("approvals.inserted")}>{clip(ch.inserted)}</pre>}
    </div>
  );
}

/** How much of a held result the card shows; all of it is sent if the user sends it. */
const RESULT_SHOWN = 20000;

/** A result the assistant would send to a provider off this computer under local-only: what it is, exactly what would go, and Send or Withhold. */
export function HeldResultCard({ c }: { c: Card }) {
  const text = c.result ?? "";
  const more = text.length - RESULT_SHOWN;
  return (
    <div class="held-result" role="group" aria-label={summaryText(c.summary)}>
      <p><b>{summaryText(c.summary)}</b></p>
      <p class="muted small">This project is set to local only. {c.capability ? <code>{c.capability}</code> : "This tool"} can return what
        code read from files, so its result goes to the provider only if you send it. This is exactly what would be sent:</p>
      <pre class="held-result-text" tabIndex={0} aria-label={$t("approvals.what_would_be_sent")}>{more > 0 ? text.slice(0, RESULT_SHOWN) : text}</pre>
      {more > 0 && <p class="muted small">{$t("approvals.and_tolocalestring_more_characters_which_are", { n: more.toLocaleString() })}</p>}
      <div class="card-actions">
        <button class="btn small primary" onClick={() => answer(c, "approve")}>{$t("approvals.send")}</button>
        <button class="btn small" onClick={() => answer(c, "reject")}
          title={'The assistant is told only "result withheld (local-only)"'}>{$t("approvals.withhold")}</button>
      </div>
    </div>
  );
}

function ApprovalCard({ c }: { c: Card }) {
  const [remember, setRemember] = useState(false);
  if (c.kind === "result") {
    return <li class="approval" aria-label={`${c.actor}: ${summaryText(c.summary)}`}><HeldResultCard c={c} /></li>;
  }
  const isConnect = c.kind === "connect";
  return (
    <li class="approval" aria-label={`${c.actor}: ${summaryText(c.summary)}`}>
      <div class="who"><Icon name={isConnect ? "link" : "llm"} /> <b>{c.actor}</b>
        {c.capability && <code class="muted small">{c.capability}</code>}</div>
      <p>{summaryText(c.summary)}</p>
      {!isConnect && c.categories.length > 0 && (
        <div class="chips">{c.categories.map((k) => <span class="chip">{k}</span>)}</div>
      )}
      {c.change && !c.change.unchanged && <ChangePreview ch={c.change} />}
      {isConnect && c.project && <p class="muted small">Remembered for this project; Settings lists allowed clients.</p>}
      <div class="card-actions">
        <button class="btn small primary" onClick={() => answer(c, "approve")}>{isConnect ? "Allow" : "Approve"}</button>
        <button class="btn small" onClick={() => answer(c, "reject")}>{isConnect ? "Don't allow" : "Reject"}</button>
      </div>
      {!isConnect && (c.canAllowInAdvance ? (
        <div class="card-actions always">
          <button class="btn small" title={`Approve this and everything else ${c.actor} asks until it disconnects, except spending and network access`}
            onClick={() => answer(c, "session")}>{$t("approvals.always_allow_for_this_session")}</button>
          <button class="btn small" title={`Approve this and all ${sortName(c)} from ${c.actor}`}
            onClick={() => answer(c, "sort", remember)}>{$t("approvals.always_allow_c", { c: sortName(c) })}</button>
          <label class="small"><input type="checkbox" checked={remember} onChange={(e) => setRemember((e.target as HTMLInputElement).checked)} />
            Remember for this project</label>
        </div>
      ) : (
        <p class="muted small">{$t("approvals.spending_and_network_access_ask_every")}</p>
      ))}
    </li>
  );
}

/** The assistant's waiting requests as one callout above the chat's message box: one line for
 * each, the change behind "Show change", and one set of answers for all of them. */
export function ChatCallout() {
  const mine = cards.value.filter(isAssistantCall);
  const results = cards.value.filter(isAssistantResult);
  const [open, setOpen] = useState<number | null>(null);
  if (results.length > 0) {
    // The turn waits on one result at a time, and on nothing else meanwhile.
    return (
      <section class="chat-callout" data-tour="assistant.approval" aria-label={$t("approvals.the_assistant_is_waiting_for_your")}>
        {results.map((c) => <HeldResultCard key={c.id} c={c} />)}
      </section>
    );
  }
  if (mine.length === 0) return null;
  const answerAll = async (a: "approve" | "reject" | "session") => {
    // "Always allow for this session" is recorded by the first card; the rest are approved.
    for (const [i, c] of mine.entries()) {
      await answer(c, a === "session" && i > 0 ? "approve" : a);
    }
  };
  const canAdvance = mine.every((c) => c.canAllowInAdvance);
  const many = mine.length > 1;
  return (
    <section class="chat-callout" data-tour="assistant.approval" aria-label={$t("approvals.the_assistant_is_waiting_for_your")}>
      <div class="chat-callout-head">
        <b>{many ? `The assistant wants to make ${mine.length} changes` : "The assistant wants to:"}</b>
      </div>
      <ul>
        {mine.map((c) => (
          <li key={c.id}>
            <div class="chat-callout-line">
              <span>{summaryText(c.summary)}</span>
              <span class="chips">{c.categories.filter((k) => k !== "read").map((k) => <span class="chip">{k}</span>)}</span>
              {c.change && !c.change.unchanged && (
                <button class="link-btn small" aria-expanded={open === c.id} onClick={() => setOpen(open === c.id ? null : c.id)}>
                  {open === c.id ? "Hide change" : "Show change"}
                </button>
              )}
              {many && <>
                <button class="btn small" onClick={() => answer(c, "approve")}>{$t("approvals.approve")}</button>
                <button class="btn small" onClick={() => answer(c, "reject")}>{$t("approvals.reject")}</button>
              </>}
            </div>
            {open === c.id && c.change && <ChangePreview ch={c.change} />}
          </li>
        ))}
      </ul>
      <div class="card-actions">
        <button class="btn small primary" onClick={() => answerAll("approve")}>{many ? "Approve all" : "Approve"}</button>
        <button class="btn small" onClick={() => answerAll("reject")}>{many ? "Reject all" : "Reject"}</button>
        {canAdvance
          ? <button class="btn small" title={$t("approvals.approve_these_and_everything_else_the")}
              onClick={() => answerAll("session")}>{$t("approvals.always_allow_for_this_session")}</button>
          : <span class="muted small">{$t("approvals.spending_and_network_access_ask_every")}</span>}
      </div>
    </section>
  );
}

/** "claude-code replaced procedure setup", with the change behind "Show change". */
function NoticeRow({ n }: { n: Notice }) {
  const [open, setOpen] = useState(false);
  const keep = () => kept.add(n.id);
  return (
    <li class="notice" onMouseEnter={keep} onFocusCapture={keep} aria-label={`${n.actor}: ${summaryText(n.summary)}`}>
      <div class="who"><Icon name="edit" /> <b>{n.actor}</b> <span>{summaryText(n.summary)}</span>
        <span class="grow" />
        <button class="icon-btn" aria-label={$t("approvals.dismiss")} title={$t("approvals.dismiss")} onClick={() => dismiss(n.id)}><Icon name="close" /></button>
      </div>
      <div class="card-actions">
        {n.change && !n.change.unchanged && (
          <button class="btn small" aria-expanded={open} onClick={() => { keep(); setOpen(!open); }}>
            {open ? "Hide change" : "Show change"}
          </button>
        )}
        <span class="muted small">{$t("approvals.undo_ctrl_z_takes_it_back")}</span>
      </div>
      {open && n.change && <ChangePreview ch={n.change} />}
    </li>
  );
}

/** The tray: bottom right, above the status bar, never modal. */
export function ApprovalTray() {
  const list = cards.value.filter((c) => !(assistantCardsInChat.value && (isAssistantCall(c) || isAssistantResult(c))));
  const news = notices.value;
  return (
    <>
      <div class="sr-only" aria-live="polite" role="status">{announcement.value}</div>
      {(list.length > 0 || news.length > 0) && (
        <section class="approvals" data-tour="approvals.tray" aria-label={$t("approvals.approval_requests_and_changes_by_other")}>
          {list.length > 0 && (
            <header>
              <button class="link-btn" aria-expanded={!folded.value} onClick={() => { folded.value = !folded.value; }}>
                {list.length} waiting for you
              </button>
              <span class="muted small">{$t("approvals.answer_when_you_re_ready")}</span>
            </header>
          )}
          {!folded.value && list.length > 0 && <ul>{list.map((c) => <ApprovalCard key={c.id} c={c} />)}</ul>}
          {news.length > 0 && <ul class="notices">{news.map((n) => <NoticeRow key={n.id} n={n} />)}</ul>}
        </section>
      )}
    </>
  );
}

/** Status bar items: waiting cards, and the connected clients with Disconnect. */
export function ApprovalStatus() {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) setOpen(false); };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);
  const n = cards.value.length;
  const cs = clients.value;
  return (
    <>
      {n > 0 && <button class="status-btn attention" onClick={reviewApprovals} title={$t("approvals.review_approvals_ctrl_alt_a")}>{$t("approvals.n_waiting", { n: n })}</button>}
      {cs.length > 0 && (
        <span class="status-pop" ref={ref}>
          <button class="status-btn" aria-expanded={open} onClick={() => setOpen(!open)}
            title={$t("approvals.programs_connected_to_logos_s_local")}>
            <Icon name="link" /> {cs.length} connected
          </button>
          {open && (
            <div class="pop" role="dialog" aria-label={$t("approvals.connected_clients")}>
              <ul>
                {cs.map((c) => (
                  <li>
                    <b>{c.client}</b> <span class="muted small">{c.channel === "mcp" ? (c.local ? "local agent (MCP)" : "agent (MCP)") : (c.local ? "local API, with a local agent's key" : "local API")}</span>
                    {c.project && <div class="muted small" title={c.project}>{c.project}</div>}
                    <button class="btn small" onClick={async () => {
                      await invoke("api_disconnect", { session: c.session });
                      addActivity(`Disconnected ${c.client}`);
                      void refreshClients();
                    }}>{$t("approvals.disconnect")}</button>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </span>
      )}
    </>
  );
}