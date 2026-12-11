// The Notebooks model tab and File > New notebook…: the notebooks in the model's folder (and
// `analysis/`, two levels down at most) listed beside Interface, Info, Code, Flowchart and 3D
// view, and a way to make one for the model. A notebook opens in its own document
// (NotebookDoc), as from the Files pane.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText, hostLacks, noteMissing, notInThisBuild } from "../ipc";
import { addActivity, model, modelTab, openDoc, showToast } from "../state";
import {
  type NotebookEntry, defaultNotebookName, formatSize, formatWhen, isTakenError, nameProblem,
} from "./tablogic";
import { $t } from "../i18n";

/** The model's notebooks, with the model they belong to (a late answer for another model is dropped). */
const listed = signal<{ id: number; entries: NotebookEntry[]; loaded: boolean }>({ id: -1, entries: [], loaded: false });

/** Reads the model's notebooks again. A host without the command (or an error) leaves the list empty, so no tab shows. */
export async function refreshNotebooks(): Promise<NotebookEntry[]> {
  const m = model.value;
  if (!m) return [];
  const id = m.id;
  let entries: NotebookEntry[] = [];
  try { entries = await invoke<NotebookEntry[]>("notebooks_list", { id }); }
  catch (e) { noteMissing(e); }
  if (model.value?.id === id) listed.value = { id, entries, loaded: true };
  return entries;
}

/** The open model's notebooks; reads them when the model changes and when the window is used again. */
export function useModelNotebooks(): { entries: NotebookEntry[]; loaded: boolean } {
  const m = model.value;
  useEffect(() => {
    if (!m) return;
    void refreshNotebooks();
    const again = () => { void refreshNotebooks(); };
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [m?.id]);
  const l = listed.value;
  return m && l.id === m.id ? { entries: l.entries, loaded: l.loaded } : { entries: [], loaded: false };
}

/** Whether the open model has notebooks (the Notebooks tab is showing). */
export const modelHasNotebooks = (): boolean => { const m = model.value; return !!m && listed.value.id === m.id && listed.value.entries.length > 0; };

export function openNotebook(path: string) {
  openDoc({ id: `nb-${path}`, kind: "notebook", path });
}

export function NotebooksTab() {
  const { entries } = useModelNotebooks();
  // Back on the tab: read the folder again, so a notebook made or removed meanwhile shows.
  useEffect(() => { void refreshNotebooks(); }, []);
  return (
    <div class="doc-page notebooks-tab" aria-label={$t("notebooktab.notebooks")}>
      <div style="display: flex; align-items: baseline; gap: 12px">
        <h2>{$t("notebooktab.notebooks")}</h2>
        <span style="flex: 1" />
        <button class="btn small" onClick={() => { void newNotebook(); }}>{$t("notebooktab.new_notebook")}</button>
      </div>
      {entries.length === 0
        ? <p class="empty-note">{$t("notebooktab.this_model_has_no_notebooks_yet")}</p>
        : (
          <ul class="nb-list" aria-label={$t("notebooktab.notebooks_of_this_model")}>
            {entries.map((e) => (
              <li>
                <button class="nb-row" title={e.path} onClick={() => openNotebook(e.path)}>
                  <span class="nb-name">{e.name}</span>
                  {e.summary && <span class="nb-summary">{e.summary}</span>}
                  <span class="nb-meta">{e.path.includes("/") ? `${e.path.slice(0, e.path.lastIndexOf("/"))}/ · ` : ""}{formatSize(e.size)}{e.modifiedMs != null ? ` · ${formatWhen(e.modifiedMs)}` : ""}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
    </div>
  );
}

// ---- New notebook… ----------------------------------------------------------------------------

interface NameAsk { initial: string; problem: string; resolve: (name: string | null) => void }
const naming = signal<NameAsk | null>(null);

function askName(initial: string, problem: string): Promise<string | null> {
  return new Promise((resolve) => {
    naming.value?.resolve(null);
    naming.value = { initial, problem, resolve };
  });
}

/** File > New notebook…: asks a name, makes an empty notebook beside the model and opens it. */
export async function newNotebook(): Promise<void> {
  const m = model.value;
  if (!m) return;
  if (hostLacks("notebook_new")) { showToast(notInThisBuild("New notebook")); return; }
  const entries = await refreshNotebooks();
  let initial = defaultNotebookName(m.path, entries);
  let problem = "";
  for (;;) {
    const name = await askName(initial, problem);
    if (name === null) return;
    initial = name;
    problem = nameProblem(name);
    if (problem) continue;
    try {
      const rel = await invoke<string>("notebook_new", { id: m.id, name });
      addActivity(`Made the notebook ${rel}`);
      await refreshNotebooks();
      openNotebook(rel);
      return;
    } catch (e) {
      if (noteMissing(e)) { showToast(notInThisBuild("New notebook")); return; }
      const text = errorText(e);
      if (isTakenError(text)) { problem = text; continue; }
      // Another failure (a folder that cannot be written): say it and ask again, so the name is not lost.
      problem = text;
    }
  }
}

export function NewNotebookDialog() {
  const a = naming.value;
  const [text, setText] = useState("");
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!a) return;
    setText(a.initial);
    setTimeout(() => input.current?.select(), 0);
  }, [a]);
  if (!a) return null;
  const done = (name: string | null) => { naming.value = null; a.resolve(name); };
  return (
    <div class="overlay" onKeyDown={(e) => { if (e.key === "Escape") done(null); }}>
      <div class="settings confirm" role="dialog" aria-modal="true" aria-labelledby="nbnew-title">
        <header><h2 id="nbnew-title">{$t("notebooktab.new_notebook_2")}</h2></header>
        <div class="body">
          <p style="margin: 0">{$t("notebooktab.name_the_notebook_it_is_made")}</p>
          <input ref={input} type="text" aria-label={$t("notebooktab.notebook_name")} value={text} style="width: 100%; margin-top: 8px"
            onInput={(e) => setText((e.target as HTMLInputElement).value)}
            onKeyDown={(e) => { if (e.key === "Enter") done(text); }} />
          {a.problem && <p class="err" role="alert" style="margin: 6px 0 0">{a.problem}</p>}
          <div class="actions" style="justify-content: flex-end">
            <button class="btn" onClick={() => done(null)}>{$t("notebooktab.cancel")}</button>
            <button class="btn primary" onClick={() => done(text)}>{$t("notebooktab.create")}</button>
          </div>
        </div>
      </div>
    </div>
  );
}

/** The tab to go to (Interface) when the Notebooks tab is selected but the model has no notebooks. */
export function leaveNotebooksTab(): void { if (modelTab.value === "notebooks") modelTab.value = "interface"; }
