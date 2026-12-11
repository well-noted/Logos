// The assistant: a chat column on the
// right of the window, apart from the side panel and the inspectors, so any of them can stay
// open beside it. Anthropic, OpenAI and Ollama work through the capability layer; tool cards show
// what each call did, with element diffs. Conversations are sessions, stored per project
// in the app data folder, listed so the user can return to any of them.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { assistantCardsInChat, ChangePreview, ChatCallout, type Change } from "./approvals";
import {
  base64Of, baseName, inside, kindIcon, overLimit, pasteAsFile, sizeText, type Attachment, type Pending,
} from "./attachments";
import { DataControl, DataOffer } from "./dataaccess";
import { pdfMode, pdfRoute, pdfTextIds, PDF_SETTING_KEY, type PdfRoute } from "./pdfsetting";
import { errorText } from "../ipc";
import { Icon } from "../icons";
import { confirmDialog } from "../shell/dialog";
import {
  activeDoc, addActivity, model, modelTab, openDoc, refreshOutline, refreshProject, settings, settingsOpen,
} from "../state";
import { decideProposals, proposalsOf, refreshProposals } from "../flow/concept";
import { applyLive, atEnd, emptyTurn, type LivePayload, type LiveTurn } from "./livereply";
import { turnProposals } from "../flow/proposals";
import { chatModel, fileOf, groupChats, otherModelNote, type ChatSummary } from "./chatgroups";
import { $t } from "../i18n";
import { summaryText } from "../hosttext";

export type AssistantMode = "ask-before-every-change" | "ask-before-running-or-spending" | "read-only";
export type ChatProviderKind = "anthropic" | "openai" | "ollama";

export interface ToolCard {
  capability: string;
  summary: string;
  categories: string[];
  ok: boolean;
  resultText: string;
  change?: Change | null;
  missingSecrets: string[];
}

export interface ChatItem {
  role: "user" | "assistant" | string; text: string; tools: ToolCard[];
  /** For a user message: the files sent with it. */
  attachments?: Attachment[];
}

/** What `assistant_attach` takes: a file on disk, or bytes (base64) or text with a name. */
type AttachSource = { path?: string; name?: string; data?: string; text?: string };

export interface ProjectChat {
  id: string;
  title: string;
  created: string;
  updated: string;
  project: string;
  mode: AssistantMode;
  /** Running model code and experiments need no approval; separate from the mode. */
  runFreely?: boolean;
  provider?: ChatProviderKind | null;
  model?: string | null;
  items: ChatItem[];
  /** Started from the Flowchart: every turn is about the chart. */
  chart?: boolean;
  /** The model file the chat is about; none for a chat stored before Logos recorded it. */
  modelFile?: string | null;
}

type SessionSummary = ChatSummary;

interface ConfiguredProvider { kind: string; model?: string | null; endpoint?: string | null; keyName?: string | null }

export const PROVIDERS: [ChatProviderKind, string][] = [["anthropic", "Anthropic"], ["openai", "OpenAI"], ["ollama", "Ollama"]];

export const MODES: [AssistantMode, string, string][] = [
  ["ask-before-every-change", "Ask before edits", "Ask before every change"],
  ["ask-before-running-or-spending", "Edit freely", "Edit freely; spending and network access still ask, and runs ask unless Run freely is on"],
  ["read-only", "Read only", "Read only: no changes"],
];

const SUGGESTIONS = [
  "What does the go procedure do?",
  "Add a monitor for the number of turtles",
  "Set up an experiment that varies one slider",
];

// ---- where the column is and how wide ---------------------------------------------------------

function stored(key: string): string | null { try { return localStorage.getItem(key); } catch { return null; } }
function store(key: string, v: string) { try { localStorage.setItem(key, v); } catch { /* private window */ } }

/** Whether the chat column is open, and its width; both kept for the next start. */
export const chatOpen = signal(stored("logos.chatOpen") === "1");
const chatWidth = signal(Math.min(720, Math.max(300, Number(stored("logos.chatWidth")) || 380)));
chatOpen.subscribe((v) => store("logos.chatOpen", v ? "1" : "0"));
chatWidth.subscribe((v) => store("logos.chatWidth", String(v)));

/** Bumped when the chat's provider or model changes outside the panel (Ctrl+Alt+M), so the panel
 * reads it again. */
export const chatOptionsVersion = signal(0);

/** A request from the Flowchart to fill in the lines Build code marked. */
const fillRequest = signal<{ model: number } | null>(null);
/** What the conversation shows for a fill-in turn (`assistant::FILL_SHOWN`). */
const FILL_SHOWN = "Fill in the lines marked \"TODO (fill in)\" in the code built from the flowchart.";

/** Opens the assistant and asks it to fill in the marked lines of a model built from its
 * concept chart. The turn can only replace those lines, and asks before it does. */
export function requestFill(model: number) {
  chatOpen.value = true;
  fillRequest.value = { model };
}

/** A request from the Flowchart for a new chat about its concept chart. */
const chartRequest = signal<{ model: number } | null>(null);

/** Opens the assistant with a new chat about the concept chart: each of its turns sends the
 * chart and offers the chart's tools. */
export function requestChart(model: number) {
  chatOpen.value = true;
  chartRequest.value = { model };
}

/** A message for the assistant from elsewhere in the app, with whether to send it at once. */
const messageRequest = signal<{ model: number; text: string; send: boolean } | null>(null);
/** Text put in the message box from elsewhere in the app, for the composer to take. */
const draftRequest = signal<string | null>(null);

/** Opens the assistant with a ready-made message for the model's current chat: sent at once
 * (`send`, the default), or put in the message box for the user to edit and send. A message
 * that mentions the flowchart makes the chat a chart chat. Attachments waiting in the composer
 * aren't sent with it. */
export function askAssistant(model: number, text: string, opts: { send?: boolean } = {}) {
  chatOpen.value = true;
  messageRequest.value = { model, text, send: opts.send ?? true };
}

/** Whether the user is looking at the Flowchart tab of the model, so a turn is about the chart. */
const flowchartShowing = () => activeDoc.value === "model" && modelTab.value === "flowchart";

export function toggleChat() {
  chatOpen.value = !chatOpen.value;
  if (chatOpen.value) setTimeout(() => document.querySelector<HTMLTextAreaElement>(".chat-input textarea")?.focus(), 0);
}

export function configuredChatProviders(): ConfiguredProvider[] {
  return ((settings.value.providers as ConfiguredProvider[] | undefined) ?? []).filter(
    (p) => p && ["anthropic", "openai", "ollama"].includes(p.kind),
  );
}

/** "3 minutes ago" for an RFC 3339 time. */
function ago(iso: string): string {
  const t = Date.parse(iso);
  if (!Number.isFinite(t)) return "";
  const s = Math.max(0, (Date.now() - t) / 1000);
  if (s < 60) return "just now";
  const units: [number, string][] = [[60, "minute"], [3600, "hour"], [86400, "day"], [604800, "week"]];
  let out = "";
  for (const [n, name] of units) {
    const v = Math.floor(s / n);
    if (v >= 1) out = `${v} ${name}${v === 1 ? "" : "s"} ago`;
  }
  return s >= 2592000 ? new Date(t).toLocaleDateString() : out;
}

// ---- the column ------------------------------------------------------------------------------

export function ChatPanel() {
  const m = model.value;
  const [view, setView] = useState<"chat" | "sessions">("chat");
  // While this panel is open, the assistant's approval cards wait in the chat, not the tray.
  useEffect(() => { assistantCardsInChat.value = true; return () => { assistantCardsInChat.value = false; }; }, []);
  const [chat, setChat] = useState<ProjectChat | null>(null);
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The running turn's replies as they arrive, and its chat's id.
  const [live, setLive] = useState<LiveTurn<ChatItem> | null>(null);
  const liveSession = useRef<string | null>(null);
  const [stopping, setStopping] = useState(false);
  // Attachments waiting to be sent, files being read, and files that were refused (shown in
  // the chat until dismissed, never dropped silently).
  const [pending, setPending] = useState<Pending[]>([]);
  const [reading, setReading] = useState(0);
  const [refused, setRefused] = useState<string[]>([]);
  // The PDFs whose chip is set to text, under "Ask per PDF"; the rest go as themselves.
  const [pdfText, setPdfText] = useState<string[]>([]);
  const setPdfAsText = (id: string, text: boolean) => setPdfText((l) => (text ? [...new Set([...l, id])] : l.filter((x) => x !== id)));
  const [dropping, setDropping] = useState(false);
  const panel = useRef<HTMLElement>(null);

  const attach = async (src: AttachSource) => {
    if (!m || !chat) return;
    setReading((n) => n + 1);
    try {
      const a = await invoke<Pending>("assistant_attach", { id: m.id, session: chat.id, ...src });
      setPending((p) => [...p, a]);
    } catch (e) {
      setRefused((r) => [...r, errorText(e)]);
    }
    setReading((n) => n - 1);
  };
  const attachFile = async (f: File) => {
    const data = base64Of(new Uint8Array(await f.arrayBuffer()));
    await attach({ name: f.name || "Pasted image.png", data });
  };
  const detach = (a: Pending) => {
    setPending((p) => p.filter((x) => x.id !== a.id));
    if (m && chat) void invoke("assistant_detach", { id: m.id, session: chat.id, attachment: a.id }).catch(() => {});
  };
  // Attachments belong to the chat they were added in.
  useEffect(() => { setPending([]); setRefused([]); setPdfText([]); }, [chat?.id]);

  // Files dropped on the panel. In the app, Tauri reports drops with their paths; in a browser,
  // the page gets the files.
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    const over = (x: number, y: number) => {
      const r = panel.current?.getBoundingClientRect();
      const s = window.devicePixelRatio || 1;
      return !!r && inside(r, x / s, y / s);
    };
    try {
      getCurrentWebview().onDragDropEvent((ev) => {
        const p = ev.payload;
        if (p.type === "leave") { setDropping(false); return; }
        const here = over(p.position.x, p.position.y);
        if (p.type === "drop") {
          setDropping(false);
          if (here) for (const path of p.paths) void attach({ path, name: baseName(path) });
        } else {
          setDropping(here);
        }
      }).then((f) => { if (alive) stop = f; else f(); }).catch(() => { /* not in the app */ });
    } catch { /* not in the app */ }
    return () => { alive = false; stop?.(); };
  }, [m?.id, chat?.id]);

  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    try {
      listen<LivePayload<ChatItem>>("assistant-live", (e) => {
        if (e.payload.session !== liveSession.current) return;
        setLive((t) => applyLive(t ?? emptyTurn<ChatItem>(), e.payload));
      }).then((f) => { if (alive) stop = f; else f(); }).catch(() => { /* not in the app */ });
    } catch { /* not in the app */ }
    return () => { alive = false; stop?.(); };
  }, []);
  const turnStarts = (session: string) => { liveSession.current = session; setLive(emptyTurn<ChatItem>()); setStopping(false); };
  const turnEnds = () => { liveSession.current = null; setLive(null); setStopping(false); };
  // Stop: the reply coming ends and keeps what came, and no further step starts.
  const stopTurn = () => {
    const s = liveSession.current;
    if (!s) return;
    setStopping(true);
    void invoke("assistant_stop", { session: s }).catch(() => setStopping(false));
  };

  const file = m ? fileOf(m.path) : "";
  const mine = groupChats(sessions, file).mine;
  const otherNote = chat ? otherModelNote(chatModel(chat, sessions), file, chat.items.length > 0) : null;

  const loadSessions = () => {
    if (!m) return;
    invoke<SessionSummary[]>("assistant_sessions", { id: m.id }).then(setSessions).catch(() => setSessions([]));
  };
  useEffect(() => {
    setChat(null); setError(null); setView("chat");
    if (!m) return;
    invoke<ProjectChat>("assistant_state", { id: m.id, session: null }).then(setChat).catch((e) => setError(errorText(e)));
    loadSessions();
  }, [m?.id]);

  const openSession = async (id: string) => {
    if (!m) return;
    try { setChat(await invoke<ProjectChat>("assistant_state", { id: m.id, session: id })); setError(null); setView("chat"); }
    catch (e) { setError(errorText(e)); }
  };
  const newChat = async (chart = false) => {
    if (!m) return;
    try { setChat(await invoke<ProjectChat>("assistant_new_session", { id: m.id, chart })); setError(null); setView("chat"); }
    catch (e) { setError(errorText(e)); }
    setTimeout(() => document.querySelector<HTMLTextAreaElement>(".chat-input textarea")?.focus(), 0);
  };
  // A chat about the chart, asked for from the Flowchart.
  useEffect(() => {
    const r = chartRequest.value;
    if (!r || !m || busy || r.model !== m.id) return;
    chartRequest.value = null;
    void newChat(true);
  }, [chartRequest.value, m?.id, busy]);

  const send = async (text: string, opts: { mode: AssistantMode; runFreely: boolean; provider: ChatProviderKind; model: string }, files = pending) => {
    if (!m || !chat) return false;
    setBusy(true); setError(null);
    // Show the message at once; the reply replaces the conversation when it arrives.
    setChat({ ...chat, items: [...chat.items, { role: "user", text, tools: [], attachments: files }] });
    turnStarts(chat.id);
    let ok = true;
    try {
      const updated = await invoke<ProjectChat>("assistant_send_files", {
        id: m.id, session: chat.id, text, mode: opts.mode, runFreely: opts.runFreely, provider: opts.provider, model: opts.model.trim() || null,
        chart: flowchartShowing(), startedFromChart: !!chat.chart, attachments: files.map((a) => a.id),
        pdfText: pdfTextIds(pdfMode(settings.value[PDF_SETTING_KEY]), opts.provider,
          configuredChatProviders().find((c) => c.kind === opts.provider), files, new Set(pdfText)),
      });
      setPending((p) => p.filter((a) => !files.includes(a)));
      setChat(updated);
      addActivity("Assistant turn completed", "assistant");
      void refreshOutline();
      void refreshProject();
    } catch (e) {
      setError(errorText(e));
      setChat(chat);
      ok = false;
    }
    turnEnds();
    setBusy(false);
    loadSessions();
    return ok;
  };

  const fill = async () => {
    if (!m || !chat) return;
    setBusy(true); setError(null); setView("chat");
    setChat({ ...chat, items: [...chat.items, { role: "user", text: FILL_SHOWN, tools: [] }] });
    turnStarts(chat.id);
    const o = optionsOf(chat);
    try {
      const updated = await invoke<ProjectChat>("assistant_fill", {
        id: m.id, session: chat.id, provider: o.provider, model: o.model.trim() || null,
      });
      setChat(updated);
      addActivity("Assistant filled in the code built from the flowchart", "assistant");
      void refreshOutline();
    } catch (e) {
      setError(errorText(e));
      setChat(chat);
    }
    turnEnds();
    setBusy(false);
    loadSessions();
  };

  // A message from elsewhere in the app (askAssistant), once this model's conversation is
  // loaded and no turn is running.
  useEffect(() => {
    const r = messageRequest.value;
    if (!r || !m || !chat || busy || r.model !== m.id) return;
    messageRequest.value = null;
    setView("chat");
    if (r.send) void send(r.text, optionsOf(chat), []);
    else draftRequest.value = r.text;
  }, [messageRequest.value, m?.id, chat?.id, busy]);

  // A fill-in request from the Flowchart runs once this model's conversation is loaded.
  useEffect(() => {
    const r = fillRequest.value;
    if (!r || !m || !chat || busy || r.model !== m.id) return;
    fillRequest.value = null;
    void fill();
  }, [fillRequest.value, m?.id, chat?.id, busy]);

  // The provider or model changed outside the panel (Ctrl+Alt+M): read the options again.
  useEffect(() => {
    if (!m || !chat || chatOptionsVersion.value === 0) return;
    invoke<ProjectChat>("assistant_state", { id: m.id, session: chat.id })
      .then((c) => setChat((now) => (now && now.id === c.id ? { ...now, provider: c.provider, model: c.model, mode: c.mode, runFreely: c.runFreely } : now)))
      .catch(() => {});
  }, [chatOptionsVersion.value]);

  const setOptions = async (mode: AssistantMode, provider: ChatProviderKind, modelName: string, runFreely: boolean) => {
    if (!m || !chat) return;
    try {
      const updated = await invoke<ProjectChat>("assistant_set_options", {
        id: m.id, session: chat.id, mode, runFreely, provider, model: modelName.trim() || null,
      });
      setChat({ ...updated, items: chat.items });
    } catch (e) { setError(errorText(e)); }
  };

  return (
    <aside class={`chatpanel${dropping ? " dropping" : ""}`} data-tour="assistant.panel" ref={panel} style={{ width: `${chatWidth.value}px` }} aria-label={$t("assistant.assistant")}
      onDragOver={(e) => { if (m && chat && e.dataTransfer?.types.includes("Files")) { e.preventDefault(); setDropping(true); } }}
      onDragLeave={(e) => { if (!panel.current?.contains(e.relatedTarget as Node | null)) setDropping(false); }}
      onDrop={(e) => {
        const files = [...(e.dataTransfer?.files ?? [])];
        if (!files.length) return;
        e.preventDefault(); setDropping(false);
        for (const f of files) void attachFile(f);
      }}>
      {dropping && <div class="chat-drop" aria-hidden="true"><Icon name="add" /> {$t("assistant.drop_files_to_attach_them")}</div>}
      <ResizeHandle />
      <header class="chat-head">
        <div class="chat-tabs" role="tablist" aria-label={$t("assistant.assistant_views")}>
          <button role="tab" aria-selected={view === "chat"} onClick={() => setView("chat")}>{$t("assistant.chat")}</button>
          <button role="tab" aria-selected={view === "sessions"} onClick={() => { loadSessions(); setView("sessions"); }}>
            Sessions{mine.length > 0 && <span class="git-count">{mine.length}</span>}
          </button>
        </div>
        <span class="chat-head-actions">
          <DataControl />
          <button class="icon-btn" title={$t("assistant.new_chat")} aria-label={$t("assistant.new_chat")} disabled={busy || !m} onClick={() => void newChat(false)}><Icon name="add" /></button>
          <button class="icon-btn" title={$t("assistant.provider_settings")} aria-label={$t("assistant.provider_settings")} onClick={() => { settingsOpen.value = "providers"; }}><Icon name="gear" /></button>
          <button class="icon-btn" title={$t("assistant.close_the_assistant_ctrl_alt_i")} aria-label={$t("assistant.close_the_assistant")} onClick={() => { chatOpen.value = false; }}><Icon name="close" /></button>
        </span>
      </header>
      {!m ? (
        <div class="chat-empty"><Icon name="assistant" /><p>{$t("assistant.open_a_model_to_ask_the")}</p></div>
      ) : view === "sessions" ? (
        <Sessions sessions={sessions} current={chat?.id} onOpen={(id) => void openSession(id)} onNew={() => void newChat(false)}
          onChanged={(list) => { setSessions(list); if (chat && !list.some((s) => s.id === chat.id) && chat.items.length) void newChat(false); }} />
      ) : (
        <>
          <Conversation chat={chat && live ? { ...chat, items: [...chat.items, ...live.items] } : chat} live={live?.text ?? ""}
            busy={busy} modelName={m.name} modelId={m.id} about={chat ? chatModel(chat, sessions) : null}
            onSuggest={(t) => void send(t, optionsOf(chat))} />
          {otherNote && (
            <div class="chat-note chat-other-model" role="note">
              <span>{otherNote}</span>
              <button class="btn small" disabled={busy} onClick={() => void newChat(false)}>{$t("assistant.new_chat")}</button>
            </div>
          )}
          {error && <p class="chat-error" role="alert">{error}</p>}
          <DataOffer />
          {refused.map((r, i) => (
            <div class="chat-note chat-refused" role="alert">
              <span>{r}</span>
              <button class="icon-btn" title={$t("assistant.dismiss")} aria-label={$t("assistant.dismiss")} onClick={() => setRefused((x) => x.filter((_, j) => j !== i))}><Icon name="close" /></button>
            </div>
          ))}
          <ChatCallout />
          <Composer chat={chat} busy={busy} onSend={send} onOptions={setOptions} onStop={stopTurn} stopping={stopping}
            pending={pending} reading={reading} onAttach={attach} onAttachFile={attachFile} onDetach={detach}
            pdfText={pdfText} onPdfText={setPdfAsText} />
        </>
      )}
    </aside>
  );
}

/** The column's left edge: drag, or use the arrow keys, to change its width. */
function ResizeHandle() {
  const start = (e: PointerEvent) => {
    e.preventDefault();
    const x0 = e.clientX, w0 = chatWidth.value;
    const move = (ev: PointerEvent) => { chatWidth.value = Math.min(Math.max(300, w0 + (x0 - ev.clientX)), Math.max(320, window.innerWidth - 420)); };
    const up = () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", up); document.body.classList.remove("resizing"); };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    document.body.classList.add("resizing");
  };
  return (
    <div class="chat-resize" role="separator" aria-orientation="vertical" aria-label={$t("assistant.resize_the_assistant")} tabIndex={0}
      aria-valuenow={chatWidth.value} aria-valuemin={300} aria-valuemax={720}
      onPointerDown={(e) => start(e as unknown as PointerEvent)}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") chatWidth.value = Math.min(720, chatWidth.value + 20);
        if (e.key === "ArrowRight") chatWidth.value = Math.max(300, chatWidth.value - 20);
      }} />
  );
}

export function optionsOf(chat: ProjectChat | null) {
  const configured = configuredChatProviders();
  const provider: ChatProviderKind = chat?.provider ?? (configured[0]?.kind as ChatProviderKind | undefined) ?? "anthropic";
  const modelName = chat?.model ?? configured.find((p) => p.kind === provider)?.model ?? "";
  return { mode: chat?.mode ?? "ask-before-every-change" as AssistantMode, runFreely: chat?.runFreely ?? false, provider, model: modelName };
}

// ---- sessions -------------------------------------------------------------------------------

function Sessions({ sessions, current, onOpen, onNew, onChanged }: {
  sessions: SessionSummary[]; current?: string; onOpen: (id: string) => void; onNew: () => void; onChanged: (list: SessionSummary[]) => void;
}) {
  const m = model.value!;
  const [filter, setFilter] = useState("");
  const [renaming, setRenaming] = useState<{ id: string; title: string } | null>(null);
  const matches = (s: SessionSummary) => s.title.toLowerCase().includes(filter.trim().toLowerCase());
  const { mine, others } = groupChats(sessions, m ? fileOf(m.path) : "");
  const shown = mine.filter(matches);
  const shownOthers = others.filter(matches);
  const remove = async (s: SessionSummary) => {
    const r = await confirmDialog({ title: "Delete this chat?", message: `"${s.title}" and its messages are deleted from this computer.`, okLabel: "Delete" });
    if (!r.ok) return;
    try { onChanged(await invoke<SessionSummary[]>("assistant_delete_session", { id: m.id, session: s.id })); } catch { /* list stays */ }
  };
  const rename = async () => {
    if (!renaming) return;
    const t = renaming.title.trim();
    setRenaming(null);
    if (!t) return;
    try { onChanged(await invoke<SessionSummary[]>("assistant_rename_session", { id: m.id, session: renaming.id, title: t })); } catch { /* list stays */ }
  };
  const row = (s: SessionSummary, other: boolean) => (
    <li class={`chat-session${s.id === current ? " active" : ""}`}>
      {renaming?.id === s.id ? (
        <form class="chat-rename" onSubmit={(e) => { e.preventDefault(); void rename(); }}>
          <input type="text" aria-label={$t("assistant.chat_title")} value={renaming.title} autoFocus
            onInput={(e) => setRenaming({ id: s.id, title: (e.target as HTMLInputElement).value })}
            onBlur={() => void rename()} onKeyDown={(e) => { if (e.key === "Escape") setRenaming(null); }} />
        </form>
      ) : (
        <button class="chat-session-main" onClick={() => onOpen(s.id)}>
          <Icon name="chat" />
          <span class="chat-session-text">
            <span class="chat-session-title" title={s.title}>{s.title}</span>
            <span class="chat-session-meta">
              {other && <>{s.modelFile ? `About ${s.modelFile}` : "Model not recorded"} · </>}
              {ago(s.updated)} · {s.turns} {s.turns === 1 ? "message" : "messages"}
            </span>
          </span>
        </button>
      )}
      <span class="git-row-actions">
        <button class="icon-btn" title={$t("assistant.rename")} aria-label={`Rename ${s.title}`} onClick={() => setRenaming({ id: s.id, title: s.title })}><Icon name="edit" /></button>
        <button class="icon-btn" title={$t("assistant.delete")} aria-label={`Delete ${s.title}`} onClick={() => void remove(s)}><Icon name="trash" /></button>
      </span>
    </li>
  );
  return (
    <div class="chat-sessions">
      <div class="chat-sessions-top">
        <input type="search" placeholder={$t("assistant.search_chats")} aria-label={$t("assistant.search_chats")} value={filter}
          onInput={(e) => setFilter((e.target as HTMLInputElement).value)} />
        <button class="btn small" onClick={onNew}><Icon name="add" /> {$t("assistant.new")}</button>
      </div>
      {sessions.length === 0 ? (
        <div class="chat-empty"><Icon name="history" /><p>{$t("assistant.no_chats_yet_for_name", { name: m.name })}</p><p class="muted small">{$t("assistant.each_conversation_is_kept_here_on")}</p></div>
      ) : (
        <ul class="chat-session-list">
          {mine.length === 0 && !filter && <li class="muted small" style="padding: 8px 12px">{$t("assistant.no_chats_yet_for_name", { name: m.name })}</li>}
          {shown.map((s) => row(s, false))}
          {shownOthers.length > 0 && (
            <li class="chat-session-group" role="presentation">{$t("assistant.other_models_in_this_folder")}</li>
          )}
          {shownOthers.map((s) => row(s, true))}
          {filter && shown.length + shownOthers.length === 0 && <li class="muted small" style="padding: 8px 12px">{$t("assistant.no_chat_matches_filter", { filter: filter })}</li>}
        </ul>
      )}
    </div>
  );
}

// ---- the conversation -------------------------------------------------------------------------

/** Text with ``` code fences shown as code blocks. */
export function RichText({ text }: { text: string }) {
  const parts = text.split(/```[^\n]*\n?/);
  return (
    <div class="chat-text">
      {parts.map((p, i) => i % 2 === 1
        ? <pre class="chat-code"><code>{p.replace(/\n$/, "")}</code></pre>
        : p && <p>{inline(p.replace(/^\n+|\n+$/g, ""))}</p>)}
    </div>
  );
}

/** `code` and **bold** inside a paragraph. */
function inline(text: string) {
  return text.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/).map((t) =>
    t.startsWith("`") && t.endsWith("`") && t.length > 2 ? <code class="chat-inline">{t.slice(1, -1)}</code>
    : t.startsWith("**") && t.endsWith("**") && t.length > 4 ? <b>{t.slice(2, -2)}</b>
    : t);
}

/** What a `flow.concept` card made and proposed, from its result. */
function chartLists(t: ToolCard): { applied: string[]; waiting: string[] } | null {
  if (t.capability !== "flow.concept" || !t.ok) return null;
  try {
    const r = JSON.parse(t.resultText) as { applied?: string[]; waiting?: { summary: string }[] };
    return { applied: r.applied ?? [], waiting: (r.waiting ?? []).map((w) => w.summary) };
  } catch { return null; }
}

function ToolCardView({ t }: { t: ToolCard }) {
  const [open, setOpen] = useState(false);
  const hasChange = !!(t.change && !t.change.unchanged);
  const lists = chartLists(t);
  return (
    <div class={`chat-tool${t.ok ? "" : " failed"}`} role="group" aria-label={`Tool ${t.capability}`}>
      <div class="chat-tool-head">
        <span class={`chat-tool-mark ${t.ok ? "ok" : "err"}`} aria-label={t.ok ? "Done" : "Failed"}>{t.ok ? "✓" : "✕"}</span>
        <span class="chat-tool-summary">{summaryText(t.summary)}</span>
        {hasChange && (
          <button class="link-btn small" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? "Hide changes" : "Show changes"}</button>
        )}
      </div>
      <div class="chat-tool-meta">{t.summary !== t.capability && <code>{t.capability}</code>}{t.categories.map((c) => <span class="chip">{c}</span>)}</div>
      {t.missingSecrets.length > 0 && (
        <div class="chat-tool-meta">
          Missing secret: {t.missingSecrets.join(", ")}.{" "}
          <button class="link-btn small" onClick={() => openDoc({ id: "secrets", kind: "secrets" })}>{$t("assistant.open_secrets")}</button>
        </div>
      )}
      {open && t.change && <ChangePreview ch={t.change} />}
      {lists && (lists.applied.length > 0 || lists.waiting.length > 0) && (
        <ul class="chat-tool-list">
          {lists.applied.map((a) => <li><span class="chat-tool-tag">{$t("assistant.made")}</span> {a}</li>)}
          {lists.waiting.map((w) => <li><span class="chat-tool-tag">{$t("assistant.proposed")}</span> {w}</li>)}
        </ul>
      )}
    </div>
  );
}

/** Under a turn whose chart edits still wait on the Flowchart: approve or dismiss them all. */
function TurnProposals({ modelId, ids }: { modelId: number; ids: number[] }) {
  const view = proposalsOf(modelId);
  const waiting = ids.filter((i) => view?.items.some((p) => p.id === i));
  if (waiting.length === 0) return null;
  return (
    <div class="chat-proposals" role="group" aria-label={$t("assistant.this_turn_s_proposed_chart_edits")}>
      <span>{waiting.length === 1 ? "1 chart edit waits" : `${waiting.length} chart edits wait`} on the Flowchart.</span>
      <button class="btn small primary" onClick={() => void decideProposals(modelId, waiting, [])}>{$t("assistant.approve_all")}</button>
      <button class="btn small" onClick={() => void decideProposals(modelId, [], waiting)}>{$t("assistant.dismiss_all")}</button>
      <button class="link-btn small" onClick={() => { activeDoc.value = "model"; modelTab.value = "flowchart"; }}>{$t("assistant.show")}</button>
    </div>
  );
}

function Conversation({ chat, live, busy, modelName, modelId, about, onSuggest }: {
  chat: ProjectChat | null; live: string; busy: boolean; modelName: string; modelId: number; about: string | null; onSuggest: (t: string) => void;
}) {
  const log = useRef<HTMLDivElement>(null);
  // Whether the log is at its end: growing text keeps it there, and a user who scrolled up to
  // read stays where they are.
  const following = useRef(true);
  useEffect(() => { const el = log.current; if (el) el.scrollTop = el.scrollHeight; following.current = true; }, [chat?.items.length, busy]);
  useEffect(() => { const el = log.current; if (el && following.current) el.scrollTop = el.scrollHeight; }, [live]);
  // Which of the turns' proposals still wait.
  useEffect(() => { void refreshProposals(modelId); }, [modelId, chat?.items.length]);
  if (!chat) return <div class="chat-log" />;
  if (chat.items.length === 0 && chat.chart) {
    return (
      <div class="chat-log">
        <div class="chat-welcome">
          <Icon name="assistant" />
          <h3>{$t("assistant.work_on_the_chart_of_modelname", { modelName: modelName })}</h3>
          <p>{$t("assistant.the_assistant_sees_the_concept_chart")}</p>
        </div>
      </div>
    );
  }
  if (chat.items.length === 0) {
    return (
      <div class="chat-log">
        <div class="chat-welcome">
          <Icon name="assistant" />
          <h3>{$t("assistant.ask_about_modelname", { modelName: modelName })}</h3>
          <p>{$t("assistant.the_assistant_can_read_the_model")}</p>
          <div class="chat-suggestions">
            {SUGGESTIONS.map((s) => <button class="chat-suggestion" disabled={busy} onClick={() => onSuggest(s)}>{s}</button>)}
          </div>
        </div>
      </div>
    );
  }
  return (
    <div class="chat-log" ref={log} role="log" aria-label={$t("assistant.conversation")} aria-live="polite" aria-busy={busy}
      onScroll={(e) => { following.current = atEnd(e.currentTarget as HTMLDivElement); }}>
      {chat.title && (
        <div class="chat-title" title={about ? `${chat.title}, about ${about}` : chat.title}>
          {chat.title}{about && <span class="chat-title-model"> · {about}</span>}
        </div>
      )}
      {chat.items.map((item, i) => item.role === "user" ? (
        <div class="chat-msg chat-user">
          {item.attachments && item.attachments.length > 0 && <SentAttachments items={item.attachments} session={chat.id} />}
          {item.text && <RichText text={item.text} />}
        </div>
      ) : item.role === "note" ? (
        <div class="chat-note" role="note">{item.text}</div>
      ) : (
        <div class="chat-msg chat-assistant">
          {/* One header for the assistant's steps in a turn. */}
          {chat.items[i - 1]?.role !== "assistant" && <div class="chat-who"><Icon name="assistant" /> {$t("assistant.assistant")}</div>}
          {item.tools.map((t) => <ToolCardView t={t} />)}
          {item.text && <RichText text={item.text} />}
          {/* At the end of a turn, its chart edits that still wait, and the data it read. */}
          {chat.items[i + 1]?.role !== "assistant" && (
            <TurnProposals modelId={modelId} ids={turnProposals(turnOf(chat.items, i).flatMap((x) => x.tools))} />
          )}
          {chat.items[i + 1]?.role !== "assistant" && <TurnDataRead tools={turnOf(chat.items, i).flatMap((x) => x.tools)} />}
        </div>
      ))}
      {busy && (
        <div class="chat-msg chat-assistant">
          {chat.items[chat.items.length - 1]?.role !== "assistant" && <div class="chat-who"><Icon name="assistant" /> {$t("assistant.assistant")}</div>}
          {/* The reply as it arrives. */}
          {live && <RichText text={live} />}
          <div class="chat-thinking" role="status"><span /><span /><span /> {live ? "Writing" : "Working"}</div>
        </div>
      )}
    </div>
  );
}

/** Under a turn's reply: the data it read. */
function TurnDataRead({ tools }: { tools: ToolCard[] }) {
  const read = tools.filter((t) => t.ok && (t.capability === "data.read" || t.capability === "data.describe"));
  if (read.length === 0) return null;
  return (
    <div class="chat-data-read" role="note" aria-label={$t("assistant.data_read_in_this_turn")}>
      {$t("assistant.data_read_in_this_turn_2")}
      <ul>{read.map((t) => <li>{summaryText(t.summary)}</li>)}</ul>
    </div>
  );
}

/** The assistant's items of the turn that ends at item `end`. */
function turnOf(items: ChatItem[], end: number): ChatItem[] {
  let start = end;
  while (start > 0 && items[start - 1].role === "assistant") start--;
  return items.slice(start, end + 1);
}

// ---- the composer: message, then mode, provider and model -------------------------------------

/** An attachment: a thumbnail or a type icon, the name and the size; the detail and what was
 * left out on hover. */
function AttachmentChip({ a, preview, onRemove, pdf }: {
  a: Attachment; preview?: string | null; onRemove?: () => void;
  /** For a PDF waiting to be sent: how it will go, and for "Ask per PDF" the choice. */
  pdf?: { route: PdfRoute; text: boolean; onText: (text: boolean) => void };
}) {
  return (
    <span class="chat-attach" title={[a.detail, ...a.notes].filter(Boolean).join("\n")}>
      {preview ? <img class="chat-attach-thumb" src={preview} alt="" /> : <Icon name={kindIcon(a.kind)} />}
      <span class="chat-attach-name">{a.name}</span>
      <span class="chat-attach-size">{sizeText(a.bytes)}</span>
      {pdf && <PdfRouteChoice name={a.name} {...pdf} />}
      {onRemove && (
        <button class="icon-btn" title={$t("assistant.remove")} aria-label={`Remove ${a.name}`} onClick={onRemove}><Icon name="close" /></button>
      )}
    </span>
  );
}

/** On the chip of a PDF waiting to be sent: under "Ask per PDF", the choice between the PDF itself (the
 * start) and its text; otherwise a tag when it will go as text, and why. */
function PdfRouteChoice({ name, route, text, onText }: { name: string; route: PdfRoute; text: boolean; onText: (text: boolean) => void }) {
  if (route.route === "choose") {
    return (
      <span class="pdf-route" role="group" aria-label={`How to send ${name}`}>
        <button class="pdf-route-btn" aria-pressed={!text} title={$t("assistant.send_the_pdf_itself_the_model")}
          onClick={() => onText(false)}>{$t("assistant.pdf")}</button>
        <button class="pdf-route-btn" aria-pressed={text} title={$t("assistant.send_its_extracted_text_cheaper_but")}
          onClick={() => onText(true)}>{$t("assistant.text")}</button>
      </span>
    );
  }
  if (route.route === "text") {
    return <span class="pdf-route as-text" title={`Goes as text, because ${route.why}. Figures, images and layout are lost.`}>{$t("assistant.as_text")}</span>;
  }
  return null;
}

/** The files sent with a message, in the transcript; images show their stored copy. */
function SentAttachments({ items, session }: { items: Attachment[]; session: string }) {
  const m = model.value;
  const [previews, setPreviews] = useState<Record<string, string>>({});
  useEffect(() => {
    if (!m) return;
    for (const a of items) {
      if (a.kind !== "image" || !a.file || previews[a.id]) continue;
      invoke<string | null>("assistant_attachment_preview", { id: m.id, session, file: a.file })
        .then((url) => { if (url) setPreviews((p) => ({ ...p, [a.id]: url })); })
        .catch(() => {});
    }
  }, [m?.id, session, items.length]);
  return (
    <div class="chat-attachments" aria-label={$t("assistant.attached_files")}>
      {items.map((a) => <AttachmentChip a={a} preview={previews[a.id] ?? (a as Pending).preview} />)}
    </div>
  );
}

/** The paperclip: attach files from the file dialog. */
function PaperclipIcon() {
  return (
    <svg class="icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M11 5.5 6.2 10.3a1.3 1.3 0 0 1-1.8-1.8L9.6 3.3a2.5 2.5 0 0 1 3.5 3.5l-5.6 5.6a3.7 3.7 0 0 1-5.2-5.2L7 2" />
    </svg>
  );
}

function Composer({ chat, busy, onSend, onOptions, onStop, stopping, pending, reading, onAttach, onAttachFile, onDetach, pdfText, onPdfText }: {
  chat: ProjectChat | null; busy: boolean;
  onStop: () => void; stopping: boolean;
  onSend: (text: string, opts: { mode: AssistantMode; runFreely: boolean; provider: ChatProviderKind; model: string }) => Promise<boolean>;
  onOptions: (mode: AssistantMode, provider: ChatProviderKind, model: string, runFreely: boolean) => void;
  pending: Pending[]; reading: number;
  onAttach: (src: AttachSource) => Promise<void>;
  onAttachFile: (f: File) => Promise<void>;
  onDetach: (a: Pending) => void;
  pdfText: string[]; onPdfText: (id: string, text: boolean) => void;
}) {
  const [input, setInput] = useState("");
  const [modelDraft, setModelDraft] = useState<string | null>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const opts = optionsOf(chat);
  const configured = configuredChatProviders();
  const knownModels = [...new Set(configured.map((p) => p.model).filter((x): x is string => !!x))];
  const missingModel = !opts.model.trim();
  // Grow with the text, up to about ten lines.
  useEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 220)}px`;
  }, [input]);
  // A message put here from elsewhere in the app goes after what the user has typed.
  useEffect(() => {
    const d = draftRequest.value;
    if (d === null) return;
    draftRequest.value = null;
    setInput((t) => (t.trim() ? `${t.trimEnd()}\n\n${d}` : d));
    setTimeout(() => area.current?.focus(), 0);
  }, [draftRequest.value]);
  const tooMuch = overLimit(pending);
  const canSend = !busy && !!chat && reading === 0 && !tooMuch && (!!input.trim() || pending.length > 0);
  const submit = async () => {
    const text = input.trim();
    if (!canSend) return;
    setInput("");
    if (!(await onSend(text, opts))) setInput(text);
  };
  const browse = async () => {
    let picked: string | string[] | null = null;
    try { picked = await openDialog({ multiple: true, directory: false, title: "Attach files" }); } catch { return; }
    for (const p of picked === null ? [] : Array.isArray(picked) ? picked : [picked]) {
      void onAttach({ path: p, name: baseName(p) });
    }
  };
  const paste = (e: ClipboardEvent) => {
    const cd = e.clipboardData;
    if (!cd || !chat) return;
    const files = [...cd.files];
    if (files.length) {
      e.preventDefault();
      for (const f of files) void onAttachFile(f);
      return;
    }
    const t = cd.getData("text/plain");
    if (pasteAsFile(t)) {
      e.preventDefault();
      void onAttach({ name: "Pasted text.txt", text: t });
    }
  };
  return (
    <div class="chat-input">
      {(pending.length > 0 || reading > 0) && (
        <div class="chat-attachments pending" aria-label={$t("assistant.files_to_send")}>
          {pending.map((a) => (
            <AttachmentChip a={a} preview={a.preview} onRemove={() => onDetach(a)}
              pdf={a.kind === "pdf" ? { route: pdfRoute(pdfMode(settings.value[PDF_SETTING_KEY]), opts.provider, configured.find((c) => c.kind === opts.provider), a),
                text: pdfText.includes(a.id), onText: (t) => onPdfText(a.id, t) } : undefined} />
          ))}
          {reading > 0 && <span class="chat-attach reading" role="status">Reading {reading === 1 ? "a file" : `${reading} files`}...</span>}
        </div>
      )}
      {tooMuch && <p class="chat-limit" role="alert">{tooMuch}</p>}
      <textarea ref={area} rows={2} data-tour="assistant.input" aria-label={$t("assistant.message_the_assistant")} placeholder={chat?.chart || flowchartShowing() ? "Ask about or change the flowchart" : "Ask about or change this model"}
        value={input} disabled={!chat}
        onInput={(e) => setInput((e.target as HTMLTextAreaElement).value)}
        onPaste={(e) => paste(e as unknown as ClipboardEvent)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); void submit(); }
          if (e.key === "Escape" && busy) { e.preventDefault(); onStop(); }
        }} />
      <div class="chat-input-bar">
        <button class="icon-btn" title={$t("assistant.attach_files")} aria-label={$t("assistant.attach_files")} disabled={!chat || busy} onClick={() => void browse()}><PaperclipIcon /></button>
        <label class="chat-pick" data-tour="assistant.mode" title={MODES.find((x) => x[0] === opts.mode)?.[2]}>
          <span class="sr-only">{$t("assistant.mode")}</span>
          <select value={opts.mode} onChange={(e) => onOptions((e.target as HTMLSelectElement).value as AssistantMode, opts.provider, opts.model, opts.runFreely)}>
            {MODES.map(([k, label, title]) => <option value={k} title={title}>{label}</option>)}
          </select>
        </label>
        <label class="chat-pick chat-check" title={$t("assistant.run_model_code_and_start_experiments")}>
          <input type="checkbox" checked={opts.runFreely} disabled={opts.mode === "read-only"}
            onChange={(e) => onOptions(opts.mode, opts.provider, opts.model, (e.target as HTMLInputElement).checked)} />
          Run freely
        </label>
        {/* The provider and its model wrap together, so a narrow column keeps them on one line. */}
        <span class="chat-provider">
        <label class="chat-pick">
          <span class="sr-only">{$t("assistant.provider")}</span>
          <select value={opts.provider} onChange={(e) => {
            const p = (e.target as HTMLSelectElement).value as ChatProviderKind;
            onOptions(opts.mode, p, configured.find((c) => c.kind === p)?.model ?? "", opts.runFreely);
          }}>
            {PROVIDERS.map(([k, label]) => <option value={k}>{label}</option>)}
          </select>
        </label>
        <label class={`chat-pick chat-model${missingModel ? " missing" : ""}`}>
          <span class="sr-only">{$t("assistant.model")}</span>
          <input type="text" list="chat-models" placeholder={$t("assistant.model_name")} value={modelDraft ?? opts.model}
            aria-invalid={missingModel} title={missingModel ? "Set a model name, for example claude-sonnet-4-6" : opts.model}
            onInput={(e) => setModelDraft((e.target as HTMLInputElement).value)}
            onBlur={() => { if (modelDraft !== null) { onOptions(opts.mode, opts.provider, modelDraft, opts.runFreely); setModelDraft(null); } }}
            onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />
          <datalist id="chat-models">{knownModels.map((x) => <option value={x} />)}</datalist>
        </label>
        </span>
        {busy ? (
          <button class="chat-send" disabled={stopping} title={stopping ? "Stopping" : "Stop the reply (Esc)"} aria-label={$t("assistant.stop")} onClick={onStop}>
            <Icon name="stop" />
          </button>
        ) : (
          <button class="chat-send" disabled={!canSend} title={$t("assistant.send_enter")} aria-label={$t("assistant.send")} onClick={() => void submit()}>
            <Icon name="send" />
          </button>
        )}
      </div>
    </div>
  );
}
