// The floating assistant: a box over the current screen, opened with Ctrl+K or its
// Ask button, that glows while it answers and says what it is doing, shows an edit to approve,
// and switches the assistant's model with Ctrl+Alt+M. Modern always uses it; Classic uses the
// panel unless Settings › AI features says otherwise. Nothing of it shows with AI turned off.

import { computed, signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { aiOn } from "../settings/aisettings";
import { assistantCardsInChat, ChatCallout } from "./approvals";
import {
  chatOpen, chatOptionsVersion, configuredChatProviders, MODES, optionsOf, PROVIDERS, RichText,
  type AssistantMode, type ChatItem, type ChatProviderKind, type ProjectChat,
} from "./panel";
import { isModern, useFloatingPlace } from "../shell/floating";
import { describeStep, modelChoices, noteUsed, readUsed, stepChoice, type ModelChoice } from "./floatlogic";
import { LogosMark } from "../icons";
import { errorText } from "../ipc";
import { activeDoc, addActivity, model, modelTab, refreshOutline, refreshProject, saveSettings, settings } from "../state";

/** Whether the assistant floats: always in Modern, by choice in Classic. */
export const assistantFloats = computed(() => isModern.value || settings.value.floatingAssistant === true);
/** Whether the box is open (otherwise its Ask button shows). */
export const floatOpen = signal(false);
/** The chat the box shows, shared with Ctrl+Alt+M. */
const floatChat = signal<ProjectChat | null>(null);

/** Ctrl+K: opens the box (or, with the panel, the panel's message box); again closes it. */
export function toggleAsk() {
  if (!aiOn() || !model.value) return;
  if (!assistantFloats.value) {
    chatOpen.value = true;
    setTimeout(() => document.querySelector<HTMLTextAreaElement>(".chat-input textarea")?.focus(), 0);
    return;
  }
  floatOpen.value = !floatOpen.value;
}

async function currentChat(): Promise<ProjectChat | null> {
  const m = model.value;
  if (!m) return null;
  const c = floatChat.value;
  if (c) return c;
  try { return floatChat.value = await invoke<ProjectChat>("assistant_state", { id: m.id, session: null }); } catch { return null; }
}

async function setChatOptions(patch: Partial<{ mode: AssistantMode; provider: ChatProviderKind; model: string }>) {
  const m = model.value;
  const chat = await currentChat();
  if (!m || !chat) return;
  const o = { ...optionsOf(chat), ...patch };
  try {
    const updated = await invoke<ProjectChat>("assistant_set_options", {
      id: m.id, session: chat.id, mode: o.mode, runFreely: o.runFreely, provider: o.provider, model: o.model.trim() || null,
    });
    floatChat.value = { ...updated, items: chat.items };
    chatOptionsVersion.value += 1;
  } catch (e) { addActivity(`The assistant's settings didn't change: ${errorText(e)}`, "assistant"); }
}

// ---- Ctrl+Alt+M: the assistant's model ---------------------------------------------------------

/** The model picker: open while Ctrl+Alt are held (`keys`) or until a click (`!keys`). */
const picker = signal<{ choices: ModelChoice[]; index: number; keys: boolean } | null>(null);

function choicesNow(): ModelChoice[] {
  const o = optionsOf(floatChat.value);
  return modelChoices({ provider: o.provider, model: o.model }, configuredChatProviders(), readUsed(settings.value.assistantModelsUsed));
}

/** Ctrl+Alt+M (with Shift, back): one press and let go is the next model; holding Ctrl+Alt and
 * pressing M again moves through the list, and letting go chooses, as Alt+Tab does. */
export function cycleAssistantModel(steps: 1 | -1) {
  if (!aiOn() || !model.value) return;
  const p = picker.value;
  if (p) { picker.value = { ...p, index: stepChoice(p.choices.length, p.index, steps) }; return; }
  void currentChat().then(() => {
    const choices = choicesNow();
    if (choices.length < 2) {
      picker.value = { choices, index: 0, keys: true };
      return;
    }
    picker.value = { choices, index: stepChoice(choices.length, 0, steps), keys: true };
  });
}

async function choose(c: ModelChoice | undefined) {
  picker.value = null;
  if (!c) return;
  const o = optionsOf(floatChat.value);
  if (o.provider === c.provider && o.model === c.model) return;
  await setChatOptions({ provider: c.provider as ChatProviderKind, model: c.model });
  void saveSettings({ assistantModelsUsed: noteUsed(readUsed(settings.value.assistantModelsUsed), c) });
}

// Letting go of Ctrl or Alt chooses the model the picker shows (not in the tests, which have no window).
if (typeof window !== "undefined") {
  window.addEventListener("keyup", (e) => {
    const p = picker.value;
    if (p?.keys && (e.key === "Control" || e.key === "Alt")) void choose(p.choices[p.index]);
  });
  window.addEventListener("blur", () => { if (picker.value?.keys) picker.value = null; });
}

const providerName = (k: string) => PROVIDERS.find(([id]) => id === k)?.[1] ?? k;

/** The list of models, in the middle of the window, while Ctrl+Alt+M is held or after a click on
 * the box's model chip. */
export function ModelPicker() {
  const p = picker.value;
  if (!p || !aiOn()) return null;
  return (
    <div class="fa-hud" role="listbox" aria-label="Assistant model" onKeyDown={(e) => { if (e.key === "Escape") picker.value = null; }}>
      <div class="small">{p.keys ? "Assistant model · hold Ctrl+Alt, press M to move, let go to choose" : "Assistant model"}</div>
      {p.choices.length === 0 ? <p class="small">No model is set yet: add a provider and its model in Settings › Providers and keys.</p> : (
        <div class="fa-models">
          {p.choices.map((c, i) => (
            <button role="option" aria-selected={i === p.index} class={`fa-model${i === p.index ? " on" : ""}`}
              onMouseEnter={() => { if (!p.keys) picker.value = { ...p, index: i }; }} onClick={() => void choose(c)}>
              <span class="small fa-prov">{providerName(c.provider)}</span><span class="fa-name">{c.model}</span>
              <span class="small">{i === 0 ? "in use" : ""}</span>
            </button>
          ))}
        </div>
      )}
      {!p.keys && <button class="btn small" style="margin-top: 8px" onClick={() => { picker.value = null; }}>Close</button>}
    </div>
  );
}

// ---- the box ----------------------------------------------------------------------------------

/** The items of the latest turn: from the last message the user sent to the end. */
function lastTurn(items: ChatItem[]): { asked: string; replies: ChatItem[] } | null {
  for (let i = items.length - 1; i >= 0; i--) {
    if (items[i].role === "user") return { asked: items[i].text, replies: items.slice(i + 1) };
  }
  return null;
}

/** The floating assistant: its Ask button when closed, its box when open. */
export function FloatingAssistant() {
  const m = model.value;
  const open = floatOpen.value;
  const show = aiOn() && assistantFloats.value && !!m;
  const ask = useFloatingPlace("ask", () => ({ x: window.innerWidth - 170, y: window.innerHeight - 80 }));
  const box = useFloatingPlace("assistant", () => ({ x: Math.round((window.innerWidth - 680) / 2), y: 96 }));
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [step, setStep] = useState("");
  const [liveText, setLiveText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const liveSession = useRef<string | null>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const chat = floatChat.value;

  // This model's current chat, read again when the model changes.
  useEffect(() => {
    floatChat.value = null;
    if (m && show) void currentChat();
  }, [m?.id, show]);
  // While the box is open, the assistant's approvals wait in it, not the tray.
  useEffect(() => {
    if (!show || !open) return;
    assistantCardsInChat.value = true;
    setTimeout(() => input.current?.focus(), 0);
    return () => { assistantCardsInChat.value = false; };
  }, [show, open]);
  // The running turn: its text as it comes, and each tool it runs as "Reading setup…".
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    try {
      listen<{ session: string; text?: string; replace?: boolean; item?: ChatItem; step?: { capability: string; target?: string | null } }>("assistant-live", (e) => {
        const p = e.payload;
        if (p.session !== liveSession.current) return;
        if (p.step) { setStep(describeStep(p.step.capability, p.step.target)); return; }
        if (typeof p.text === "string") { setStep("Writing the answer"); setLiveText((t) => (p.replace ? p.text! : t + p.text)); }
        if (p.item) setLiveText("");
      }).then((f) => { if (alive) stop = f; else f(); }).catch(() => {});
    } catch { /* not in the app */ }
    return () => { alive = false; stop?.(); };
  }, []);

  if (!show) return null;

  const send = async () => {
    const t = text.trim();
    const c = await currentChat();
    if (!m || !c || !t || busy) return;
    setBusy(true); setError(null); setStep("Reading the model"); setLiveText(""); setStopping(false);
    floatChat.value = { ...c, items: [...c.items, { role: "user", text: t, tools: [] }] };
    liveSession.current = c.id;
    setText("");
    const o = optionsOf(c);
    try {
      const updated = await invoke<ProjectChat>("assistant_send_files", {
        id: m.id, session: c.id, text: t, mode: o.mode, runFreely: o.runFreely, provider: o.provider, model: o.model.trim() || null,
        chart: activeDoc.value === "model" && modelTab.value === "flowchart", startedFromChart: !!c.chart, attachments: [], pdfText: [],
      });
      floatChat.value = updated;
      addActivity("Assistant turn completed", "assistant");
      void refreshOutline();
      void refreshProject();
    } catch (e) {
      setError(errorText(e));
      floatChat.value = c;
      setText(t);
    }
    liveSession.current = null;
    setBusy(false); setStep(""); setLiveText("");
  };
  const stopTurn = () => {
    const s = liveSession.current;
    if (!s) return;
    setStopping(true);
    void invoke("assistant_stop", { session: s }).catch(() => setStopping(false));
  };
  const newChat = async () => {
    if (!m || busy) return;
    try { floatChat.value = await invoke<ProjectChat>("assistant_new_session", { id: m.id, chart: false }); setError(null); }
    catch (e) { setError(errorText(e)); }
    input.current?.focus();
  };

  if (!open) {
    return (
      <div class={`fa-pill${ask.dragging ? " dragging" : ""}`} ref={ask.ref} style={ask.style} onPointerDown={ask.onPointerDown}>
        <span class="float-grip" title="Drag to move" aria-hidden="true" />
        <button class="fa-pill-btn" data-tour="assistant.ask" title="Ask the assistant (Ctrl+K)" onClick={() => { floatOpen.value = true; }}>
          <LogosMark size={20} /><span>Ask</span><span class="fa-kbd">Ctrl+K</span>
        </button>
      </div>
    );
  }

  const o = optionsOf(chat);
  const turn = chat ? lastTurn(chat.items) : null;
  const modeName = MODES.find(([k]) => k === o.mode)?.[1] ?? o.mode;
  const nextMode = MODES[(MODES.findIndex(([k]) => k === o.mode) + 1) % MODES.length][0];
  return (
    <div class={`fa-wrap${box.dragging ? " dragging" : ""}`} ref={box.ref} style={box.style} onPointerDown={box.onPointerDown}
      role="dialog" aria-label="Assistant" onKeyDown={(e) => {
        if (e.key === "Escape") { e.preventDefault(); if (busy) stopTurn(); else floatOpen.value = false; }
        if (e.key === "Enter" && e.ctrlKey) {
          e.preventDefault();
          document.querySelector<HTMLButtonElement>(".fa .chat-callout .btn.primary")?.click();
        }
      }}>
      <div class={`fa${busy ? " busy" : ""}`}>
        <div class="fa-in">
          <div class="fa-row">
            <span class="float-grip" title="Drag to move" aria-hidden="true" />
            <LogosMark size={26} />
            <textarea ref={input} class="fa-input" rows={1} value={text} disabled={busy || !chat}
              placeholder={busy ? turn?.asked ?? "" : `Ask about or change ${m!.name}`} aria-label="Ask the assistant"
              onInput={(e) => { const t = e.target as HTMLTextAreaElement; setText(t.value); t.style.height = "auto"; t.style.height = `${Math.min(t.scrollHeight, 160)}px`; }}
              onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.ctrlKey) { e.preventDefault(); void send(); } }} />
            <span class="fa-kbd" title={busy ? "Esc stops the answer" : "Esc closes"}>Esc</span>
          </div>
          {busy && (
            <div class="fa-status" role="status">
              <span class="fa-dots" aria-hidden="true"><span /><span /><span /></span>
              <span>{stopping ? "Stopping…" : `${step || "Thinking"}…`}</span>
              <span class="fa-grow" />
              <button class="btn small" disabled={stopping} onClick={stopTurn}>Stop</button>
            </div>
          )}
          {(busy ? liveText : "") && <div class="fa-answer fa-live"><RichText text={liveText} /></div>}
          {!busy && turn && turn.replies.length > 0 && (
            <div class="fa-answer">
              {turn.replies.filter((r) => r.role === "assistant" && r.text.trim()).slice(-1).map((r) => <RichText text={r.text} />)}
              {(() => {
                const made = turn.replies.flatMap((r) => r.tools ?? []).filter((t) => t.ok && t.change && !t.change.unchanged);
                return made.length > 0 && <ul class="fa-made">{made.map((t) => <li>✓ {t.summary}</li>)}</ul>;
              })()}
            </div>
          )}
          <ChatCallout />
          {error && <p class="chat-error" role="alert">{error}</p>}
          <div class="fa-meta">
            <button class="fa-chip" title={`Change to ${MODES.find(([k]) => k === nextMode)?.[1]}`} disabled={busy}
              onClick={() => void setChatOptions({ mode: nextMode })}>{modeName}</button>
            <button class="fa-chip" title="Choose the model (Ctrl+Alt+M)" disabled={busy}
              onClick={() => { void currentChat().then(() => { picker.value = { choices: choicesNow(), index: 0, keys: false }; }); }}>
              {providerName(o.provider)}{o.model ? ` · ${o.model}` : " · no model set"}
            </button>
            <span class="fa-grow" />
            <button class="fa-chip" disabled={busy} title="Start a new conversation" onClick={() => void newChat()}>New chat</button>
            <span class="small muted">Enter to send</span>
          </div>
        </div>
      </div>
    </div>
  );
}
