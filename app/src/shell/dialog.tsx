// A confirmation dialog drawn by Logos, for questions that offer "Don't ask again" (the
// operating system's dialogs can't hold a checkbox).

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { ipc, type UserRequest } from "../ipc";
import { approvedServers, serverInPrompt, withServer } from "../assistant/llmhosts";
import { saveSettings, settings } from "../state";
import { $t } from "../i18n";

/** One of the options a question offers, as radio buttons above its buttons. */
export interface DialogChoice { value: string; label: string; note?: string }

interface Request {
  title: string; message: string; okLabel: string; cancelLabel: string; dontAsk: boolean;
  choices?: DialogChoice[];
  /** A middle button (Don't save): answers `alt`, neither ok nor cancel. */
  altLabel?: string;
  resolve: (r: { ok: boolean; alt?: boolean; dontAsk: boolean; choice?: string }) => void;
}

const pending = signal<Request | null>(null);

/** The question now up, if any, with its labels; `answer` answers it as its buttons do (for tests). */
export function questionUp(): { title: string; message: string; answer: (ok: boolean, alt?: boolean) => void } | null {
  const r = pending.value;
  if (!r) return null;
  return {
    title: r.title, message: r.message,
    answer: (ok, alt = false) => { if (pending.value === r) pending.value = null; r.resolve({ ok, alt, dontAsk: false }); },
  };
}

export function confirmDialog(o: { title: string; message: string; okLabel?: string; cancelLabel?: string; dontAsk?: boolean; choices?: DialogChoice[]; altLabel?: string }) {
  return new Promise<{ ok: boolean; alt?: boolean; dontAsk: boolean; choice?: string }>((resolve) => {
    // A question asked while another is up replaces it: the earlier one is answered Cancel, so its caller
    // goes on rather than waiting for ever.
    pending.value?.resolve({ ok: false, dontAsk: false });
    pending.value = { okLabel: "OK", cancelLabel: "Cancel", dontAsk: false, ...o, resolve };
  });
}

export function ConfirmDialog() {
  const r = pending.value;
  const [dontAsk, setDontAsk] = useState(false);
  const [choice, setChoice] = useState<string | undefined>(undefined);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    setDontAsk(false);
    setChoice(r?.choices?.[0]?.value);
    ref.current?.querySelector<HTMLElement>(r?.choices?.length ? "input[type=radio]" : "button.primary")?.focus();
  }, [r]);
  if (!r) return null;
  const done = (ok: boolean, alt = false) => { pending.value = null; r.resolve({ ok, alt, dontAsk: ok && dontAsk, choice: ok ? choice : undefined }); };
  return (
    <div class="overlay" onKeyDown={(e) => { if (e.key === "Escape") done(false); }}>
      <div class="settings confirm" role="alertdialog" aria-modal="true" aria-labelledby="confirm-title" aria-describedby="confirm-msg" ref={ref}>
        <header><h2 id="confirm-title">{r.title}</h2></header>
        <div class="body">
          <p id="confirm-msg" style="margin: 0; white-space: pre-wrap">{r.message}</p>
          {r.choices && (
            <div role="radiogroup" aria-labelledby="confirm-title" class="dialog-choices">
              {r.choices.map((c) => (
                <label>
                  <input type="radio" name="confirm-choice" value={c.value} checked={choice === c.value} onChange={() => setChoice(c.value)} />
                  <span><strong>{c.label}</strong>{c.note && <span class="muted small"> {c.note}</span>}</span>
                </label>
              ))}
            </div>
          )}
          {r.dontAsk && (
            <label><input type="checkbox" checked={dontAsk} onChange={(e) => setDontAsk((e.target as HTMLInputElement).checked)} /> {$t("dialog.don_t_ask_again_settings_can")}</label>
          )}
          <div class="actions" style="justify-content: flex-end">
            <button class="btn" onClick={() => done(false)}>{r.cancelLabel}</button>
            {r.altLabel && <button class="btn" data-alt onClick={() => done(false, true)}>{r.altLabel}</button>}
            <button class="btn primary" onClick={() => done(true)}>{r.okLabel}</button>
          </div>
        </div>
      </div>
    </div>
  );
}

// The model's questions to the user on the native engine: user-message, user-input,
// user-yes-or-no?, user-one-of (a dialog drawn here, with Halt, as NetLogo's has), and
// user-file, user-new-file and user-directory (the operating system's file dialogs; a
// cancelled one answers false). The code waits until the answer comes.

const asking = signal<UserRequest | null>(null);
const queue: UserRequest[] = [];

export async function answerUser(r: UserRequest) {
  if (r.kind === "file" || r.kind === "newFile" || r.kind === "directory") {
    let path: string | null = null;
    try {
      const picked = r.kind === "newFile"
        ? await saveDialog({})
        : await openDialog({ directory: r.kind === "directory", multiple: false });
      path = typeof picked === "string" ? picked : null;
    } catch { path = null; }
    await ipc.userReply(r.model, r.request, path, false);
    return;
  }
  if (asking.value) queue.push(r);
  else asking.value = r;
}

/** Yes to a language model server: kept in Settings, never in the model's folder. */
function rememberServer(prompt: string) {
  const server = serverInPrompt(prompt);
  if (server) void saveSettings({ llmApprovedHosts: withServer(approvedServers(settings.value.llmApprovedHosts), server) });
}

function next() { asking.value = queue.shift() ?? null; }

export function UserDialog() {
  const r = asking.value;
  const [text, setText] = useState("");
  const [choice, setChoice] = useState(0);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    setText(""); setChoice(0);
    ref.current?.querySelector<HTMLElement>("input, select, button.primary")?.focus();
  }, [r]);
  if (!r) return null;
  const reply = (answer: unknown, halt = false) => {
    next();
    void ipc.userReply(r.model, r.request, answer, halt);
  };
  const title = r.kind === "llmServer" ? "Send to a language model server?" : r.kind === "message" ? "Message" : r.kind === "yesOrNo" ? "Question" : r.kind === "oneOf" ? "Choose" : "Input";
  return (
    <div class="overlay" onKeyDown={(e) => { if (e.key === "Escape") reply(null, true); }}>
      <div class="settings confirm" role="alertdialog" aria-modal="true" aria-labelledby="user-title" aria-describedby="user-msg" ref={ref}>
        <header><h2 id="user-title">{title}</h2></header>
        <div class="body">
          <p id="user-msg" style="margin: 0; white-space: pre-wrap">{r.prompt}</p>
          {r.kind === "input" && (
            <input type="text" value={text} aria-label={$t("dialog.answer")}
              onInput={(e) => setText((e.target as HTMLInputElement).value)}
              onKeyDown={(e) => { if (e.key === "Enter") reply(text); }} />
          )}
          {r.kind === "oneOf" && (
            <select aria-label={$t("dialog.choice")} value={String(choice)} onChange={(e) => setChoice(Number((e.target as HTMLSelectElement).value))}>
              {(r.choices ?? []).map((c, i) => <option value={String(i)}>{c}</option>)}
            </select>
          )}
          <div class="actions" style="justify-content: flex-end">
            <button class="btn" onClick={() => reply(null, true)} title={$t("dialog.stop_the_model_s_code_as")}>{$t("dialog.halt")}</button>
            {r.kind === "yesOrNo" || r.kind === "llmServer" ? (
              <>
                <button class="btn" onClick={() => reply(false)}>{$t("dialog.no")}</button>
                <button class="btn primary" onClick={() => { if (r.kind === "llmServer") rememberServer(r.prompt); reply(true); }}>{$t("dialog.yes")}</button>
              </>
            ) : (
              <button class="btn primary" onClick={() => reply(r.kind === "input" ? text : r.kind === "oneOf" ? choice : null)}>{$t("dialog.ok")}</button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
