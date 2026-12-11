// The assistant chat on a phone: the chats of the model chosen in the Model tab, read
// at any level; a message sent from View and run, or from Edit for a chat that lets the
// assistant edit without asking. The chat keeps the mode and Run freely set on the desktop. A
// turn's reply comes as `assistant-live` events (shown with the desktop's `livereply.ts`) and
// its end as `companion-chat`; the approval cards it raises show here as in Requests.

import { useEffect, useRef, useState } from "preact/hooks";
import { render as markdown } from "../info/markdown";
import { type LivePayload, type LiveTurn, applyLive, emptyTurn } from "../assistant/livereply";
import { api } from "./api";
import { Approval } from "./approval";
import { type Level, chatListeners, current, models, state } from "./state";

interface ToolCard {
  capability: string; summary: string; ok: boolean; resultText: string;
  change?: { summary?: string; line?: number; removed?: string; inserted?: string } | null;
}
interface ChatItem { role: string; text: string; tools: ToolCard[]; attachments?: { name: string; kind: string; detail: string }[] }
interface Chat {
  id: string; title: string; mode: string; runFreely: boolean; provider: string | null; model: string | null;
  items: ChatItem[]; running: boolean;
}
interface Summary { id: string; title: string; updated: string; turns: number }

const MODES: Record<string, string> = {
  "ask-before-every-change": "Asks before every change",
  "ask-before-running-or-spending": "Edits without asking; asks before runs and spending",
  "read-only": "Only reads",
};

export function ChatTab({ level }: { level: Level }) {
  const list = models.value;
  const id = current.value;
  if (list === null) return <p class="muted">Loading…</p>;
  if (list.length === 0 || id === null) {
    return <p class="muted">No model is shared with this phone. In Logos, turn on Remote control next to a model's tabs, and
      its chats show here.</p>;
  }
  return <ChatView key={id} id={id} name={list.find((m) => m.id === id)?.name ?? ""} level={level} />;
}

function ChatView({ id, name, level }: { id: number; name: string; level: Level }) {
  const [sessions, setSessions] = useState<Summary[]>([]);
  const [chat, setChat] = useState<Chat | null>(null);
  const [live, setLive] = useState<LiveTurn<ChatItem> | null>(null);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The chat shown, for the events; a new chat has none until its first message.
  const shownId = useRef<string | null>(null);

  const loadSessions = () => {
    api<Summary[]>("GET", `/api/chats?id=${id}`).then(setSessions).catch(() => setSessions([]));
  };
  const open = async (session: string | null) => {
    try {
      const c = await api<Chat>("GET", `/api/chat?id=${id}` + (session ? `&session=${encodeURIComponent(session)}` : ""));
      shownId.current = c.items.length ? c.id : null;
      setChat(c);
      setLive(c.running ? emptyTurn<ChatItem>() : null);
      setError(null);
    } catch (e) { setError(e instanceof Error ? e.message : String(e)); }
  };
  useEffect(() => { loadSessions(); void open(null); }, [id]);

  useEffect(() => {
    const l = (name: string, data: any) => {
      if (data?.model !== id || data.session !== shownId.current) return;
      if (name === "assistant-live") setLive((t) => applyLive(t ?? emptyTurn<ChatItem>(), data as LivePayload<ChatItem>));
      if (name === "companion-chat") {
        if (data.error) setError(data.error);
        void open(data.session);
        loadSessions();
      }
    };
    chatListeners.add(l);
    return () => { chatListeners.delete(l); };
  }, [id]);

  // A new chat: an empty conversation until its first message.
  const fresh = () => {
    shownId.current = null;
    setChat((c) => c && { ...c, id: "", title: "", items: [], running: false });
    setLive(null);
    setError(null);
  };
  const send = async () => {
    const t = text.trim();
    if (!t || !chat) return;
    setBusy(true);
    setError(null);
    try {
      const r = await api<{ session: string }>("POST", "/api/chat/send", { id, session: chat.id || undefined, text: t });
      shownId.current = r.session;
      setChat({ ...chat, id: r.session, items: [...chat.items, { role: "user", text: t, tools: [] }], running: true });
      setLive(emptyTurn<ChatItem>());
      setText("");
    } catch (e) { setError(e instanceof Error ? e.message : String(e)); }
    setBusy(false);
  };
  const stop = () => {
    if (chat?.id) void api("POST", "/api/chat/stop", { id, session: chat.id }).catch(() => { /* it ended */ });
  };

  const waiting = (state.value?.approvals ?? []).filter((c) => c.actor === "assistant");
  const running = live !== null;
  return (
    <div class="stack chat">
      <h1 class="model-name">{name}</h1>
      <div class="row">
        <select aria-label="Chat" class="grow" value={chat?.id ?? ""} onChange={(e) => void open((e.target as HTMLSelectElement).value)}>
          {!chat?.id && <option value="">New chat</option>}
          {chat?.id && !sessions.some((s) => s.id === chat.id) && <option value={chat.id}>{chat.title || "This chat"}</option>}
          {sessions.map((s) => <option key={s.id} value={s.id}>{s.title || "Untitled"}</option>)}
        </select>
        <button class="small" onClick={fresh} disabled={running}>New chat</button>
      </div>
      {chat && (
        <p class="muted small">{MODES[chat.mode] ?? chat.mode}{chat.runFreely ? " · runs freely" : ""}
          {chat.model ? ` · ${chat.model}` : ""}. You change these in Logos.</p>
      )}

      {chat?.items.map((item, i) => <Item key={i} item={item} />)}
      {chat && !chat.items.length && !running && <p class="muted">Ask the assistant about this model, or ask it to change or run it.</p>}
      {live?.items.map((item, i) => <Item key={`live${i}`} item={item} />)}
      {running && (
        <div class="bubble assistant">
          {live?.text ? <div class="md" dangerouslySetInnerHTML={{ __html: markdown(live.text) }} /> : <span class="muted">Working…</span>}
        </div>
      )}

      {waiting.length > 0 && <h2>Waiting for your answer</h2>}
      {waiting.map((c) => <Approval key={c.id} c={c} />)}
      {error && <p class="err small" role="alert">{error}</p>}

      {level === "view" ? (
        <p class="muted small">This phone may only read chats. Choose View and run for it in Logos: Settings, Mobile companion.</p>
      ) : (
        <div class="composer">
          <textarea rows={3} value={text} placeholder="Message the assistant" aria-label="Message"
            onInput={(e) => setText((e.target as HTMLTextAreaElement).value)} />
          {running
            ? <button onClick={stop}>Stop</button>
            : <button class="primary" disabled={busy || !text.trim()} onClick={() => void send()}>Send</button>}
        </div>
      )}
    </div>
  );
}

function Item({ item }: { item: ChatItem }) {
  if (item.role === "user") {
    return (
      <div class="bubble user">
        <div class="text">{item.text}</div>
        {item.attachments?.map((a) => <div key={a.name} class="muted small">📎 {a.name}</div>)}
      </div>
    );
  }
  if (item.role !== "assistant") return <p class="muted small note">{item.text}</p>;
  return (
    <div class="bubble assistant">
      {item.text && <div class="md" dangerouslySetInnerHTML={{ __html: markdown(item.text) }} />}
      {item.tools.map((t, i) => (
        <details key={i} class="tool">
          <summary class={t.ok ? "" : "err"}>{t.ok ? "✓" : "✗"} {t.summary || t.capability}</summary>
          {t.change && (t.change.removed || t.change.inserted) && (
            <>
              {t.change.removed && <><div class="muted small">Removed</div><pre>{t.change.removed}</pre></>}
              {t.change.inserted && <><div class="muted small">Added</div><pre>{t.change.inserted}</pre></>}
            </>
          )}
          {t.resultText && <pre>{t.resultText}</pre>}
        </details>
      ))}
    </div>
  );
}
