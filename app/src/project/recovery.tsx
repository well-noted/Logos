// Autosave and crash recovery, and models changed on disk by other programs.
// The host copies unsaved models to the app data folder every 30 seconds; this
// module adds a copy when the window loses focus, offers an autosaved copy when a model is
// opened, shows a bar when the model's file changes on disk,
// and has File > Revert to saved.

import { signal } from "@preact/signals";
import { useEffect, useRef } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import type { ModelView } from "../ipc";
import { errorText } from "../ipc";
import { replaceOpenCode } from "../editor/code";
import { compareCode } from "../editor/diff";
import { addActivity, dirty, model, notApplied, problems, refreshOutline, saveModel, showToast } from "../state";
import { withLocation } from "../editor/procedurelocation";
import { $t } from "../i18n";
import { chartChanged, forgetChartHistories } from "../flow/concept";

interface DiffLine { kind: "same" | "added" | "removed" | "skipped"; text: string; line: number }
interface Recovery { savedAt: string; diff: DiffLine[]; added: number; removed: number }

const offered = signal<{ id: number; name: string; r: Recovery } | null>(null);

/** Puts a model view from the host in place of the open model's code, info and widgets. */
function takeView(v: ModelView) {
  const m = model.value;
  if (!m || m.id !== v.id) return;
  model.value = { ...m, code: v.code, info: v.info, widgets: v.widgets };
  replaceOpenCode(v.code);
  dirty.value = v.dirty;
  if (v.code !== m.code) notApplied.value = true;
}

/** After a model opens: is there an autosaved copy from a session that ended unsaved? */
export async function checkRecovery(id: number, name: string) {
  try {
    const r = await invoke<Recovery | null>("model_recovery", { id });
    if (r) offered.value = { id, name, r };
  } catch (e) {
    showToast(`Can't read the autosaved copy: ${errorText(e)}`);
  }
}

async function resolve(restore: boolean) {
  const o = offered.value;
  offered.value = null;
  if (!o) return;
  try {
    const v = await invoke<ModelView | null>("model_resolve_recovery", { id: o.id, restore });
    if (v) {
      takeView(v);
      addActivity(`Restored unsaved edits to ${o.name} from ${o.r.savedAt}`);
      showToast($t("recovery.restored_the_edits_are_unsaved_save"));
    } else {
      addActivity(`Discarded the autosaved copy of ${o.name}`);
    }
  } catch (e) {
    showToast(errorText(e));
  }
}

export function RecoveryDialog() {
  const o = offered.value;
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { ref.current?.querySelector<HTMLElement>("button.primary")?.focus(); }, [o?.id]);
  if (!o) return null;
  const when = o.r.savedAt ? new Date(o.r.savedAt).toLocaleString() : "an earlier session";
  return (
    <div class="overlay">
      <div class="settings recovery" role="dialog" aria-modal="true" aria-labelledby="rec-h" ref={ref}
        onKeyDown={(e) => { if (e.key === "Escape") resolve(false); }}>
        <header><h2 id="rec-h">Restore unsaved edits to {o.name}?</h2></header>
        <div class="body">
          <p style="margin: 0">
            Logos stopped before these edits were saved. The autosaved copy is from {when}: {o.r.added} line{o.r.added === 1 ? "" : "s"} added
            and {o.r.removed} removed compared with the file on disk.
          </p>
          <pre class="diff" aria-label={$t("recovery.changes_in_the_autosaved_copy")}>
            {o.r.diff.map((l) => (
              <div class={`d-${l.kind}`}>
                <span class="ln">{l.kind === "skipped" ? "" : l.line}</span>
                <span class="sign" aria-hidden="true">{l.kind === "added" ? "+" : l.kind === "removed" ? "−" : " "}</span>
                <span class="sr-only">{l.kind === "added" ? "added: " : l.kind === "removed" ? "removed: " : ""}</span>
                {l.text}
              </div>
            ))}
          </pre>
          <div class="actions" style="justify-content: flex-end">
            <button class="btn" onClick={() => resolve(false)}>{$t("recovery.discard_the_copy")}</button>
            <button class="btn primary" onClick={() => resolve(true)}>{$t("recovery.restore")}</button>
          </div>
        </div>
      </div>
    </div>
  );
}

interface DiskChange { id: number; dirty: boolean; missing: boolean; modifiedMs?: number | null }

/** The latest change on disk to the open model that the user hasn't answered yet. */
export const diskChange = signal<DiskChange | null>(null);

/** Puts the reloaded and applied model in place: the file's code, info and widgets, and the
 *  problems applying it found. */
function takeReloaded(v: ModelView) {
  const m = model.value;
  if (!m || m.id !== v.id) return;
  model.value = { ...m, code: v.code, info: v.info, widgets: v.widgets };
  replaceOpenCode(v.code);
  dirty.value = false;
  notApplied.value = !v.compiled;
  problems.value = v.errors.map((e) => ({ text: withLocation(e.message, model.value?.code ?? "", e.detail ? undefined : e.span), source: e.detail || "code", span: e.detail ? undefined : e.span }));
  void refreshOutline();
}

/** Reloads the model from its file and applies it (a disk change, Revert to saved, a rename of
 *  the behavior library's names). */
export async function reloadFromDisk(): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  try {
    takeReloaded(await invoke<ModelView>("model_reload", { id: m.id }));
    diskChange.value = null;
    // The Flowchart's file (`<model>.flow.json`) is read again too, and its Undo history, which
    // described the file as it was before.
    forgetChartHistories(m.id);
    chartChanged.value++;
    return true;
  } catch (err) {
    showToast(`Can't reload ${m.name}: ${errorText(err)}`);
    return false;
  }
}

/** File > Revert to saved: the model file as last saved, dropping unsaved edits. */
export async function revertToSaved() {
  const m = model.value;
  if (!m) return;
  if (dirty.value) {
    const ok = await ask(`Go back to ${m.name} as it was last saved? The changes you haven't saved are lost.`,
      { title: "Revert to saved", kind: "warning", okLabel: "Revert", cancelLabel: "Cancel" });
    if (!ok) return;
  }
  if (await reloadFromDisk()) {
    addActivity(`Reverted ${m.name} to the saved file`);
    showToast(`Reverted to the saved ${m.name}. The world is kept; press setup to start afresh.`);
  }
}

function clock(ms?: number | null): string {
  if (!ms) return "";
  const d = new Date(ms);
  const sameDay = d.toDateString() === new Date().toDateString();
  return sameDay ? d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }) : d.toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
}

/** The bar above the documents that says the model's file changed on disk, until the user
 *  reloads it or keeps the version open here. Nothing is reloaded without asking. */
export function DiskBanner() {
  const c = diskChange.value;
  const m = model.value;
  if (!c || !m || c.id !== m.id) return null;
  const file = m.path.split(/[\\/]/).pop() ?? m.name;
  const dismiss = (what: string) => { diskChange.value = null; addActivity(what); };
  if (c.missing) {
    return (
      <div class="disk-banner" role="alert">
        <span class="msg"><b>{$t("recovery.file_was_deleted_or_moved_on", { file: file })}</b> {$t("recovery.the_model_is_still_open_here")}</span>
        <span class="actions">
          <button class="btn primary" onClick={() => { void saveModel().then(() => { diskChange.value = null; }); }}>{$t("recovery.save")}</button>
          <button class="btn" onClick={() => dismiss(`Left ${m.name} unsaved after it was deleted or moved on disk`)}>{$t("recovery.not_now")}</button>
        </span>
      </div>
    );
  }
  const when = clock(c.modifiedMs);
  return (
    <div class="disk-banner" role="alert">
      <span class="msg">
        <b>{file} was changed on disk{when ? ` at ${when}` : ""} by another program.</b>{" "}
        {c.dirty
          ? "You also have changes here that aren't saved. Reloading loses them; keeping them means saving later replaces the other program's changes."
          : "The model open here, and the one that runs, is still the earlier version."}
      </span>
      <span class="actions">
        <button class="btn primary" onClick={async () => {
          if (await reloadFromDisk()) {
            addActivity(c.dirty ? `Reloaded ${m.name} from disk, dropping unsaved edits` : `Reloaded ${m.name} after a change on disk`);
            showToast(`Reloaded ${m.name}. The world is kept; press setup to start afresh.`);
          }
        }}>{c.dirty ? "Reload and lose my changes" : "Reload"}</button>
        <button class="btn" onClick={() => void compareCode({ kind: "saved" })}>{$t("recovery.compare_the_code")}</button>
        <button class="btn" onClick={() => dismiss(c.dirty ? `Kept unsaved edits to ${m.name} over a change on disk` : `Kept the open version of ${m.name} over a change on disk`)}>
          {c.dirty ? "Keep my changes" : "Keep this version"}
        </button>
      </span>
    </div>
  );
}

/** Listens for models changed on disk, and autosaves when the window loses focus. */
export function installRecovery() {
  window.addEventListener("blur", () => { invoke("autosave_now").catch(() => {}); });
  listen<DiskChange>("disk-change", (e) => {
    const m = model.value;
    if (!m || m.id !== e.payload.id) return;
    diskChange.value = e.payload;
    addActivity(e.payload.missing ? `${m.name} was deleted or moved on disk` : `${m.name} changed on disk`);
  });
}
