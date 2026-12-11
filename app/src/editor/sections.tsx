// Split model code in the Code tab. The code stays one document, so
// NetLogo's checks, the language server and undo see all of it; sections are comment lines
// (`; --- @logos:section <name> ---`), and choosing one in the sidebar hides the other lines.
// Sections can also be kept as .nls files in __includes, which open in their own tab.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { type EditorState, type Extension, StateEffect, StateField, type Text } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView } from "@codemirror/view";
import { Icon } from "../icons";
import { errorText } from "../ipc";
import { addActivity, dirty, model, openDoc, outline, showToast } from "../state";
import { $t } from "../i18n";

const TAG = "@logos:section";

/** The section name on a marker line, as `logos_project::split` reads it, or null. */
export function markerName(line: string): string | null {
  let t = line.trim();
  if (!t.startsWith(";")) return null;
  t = t.replace(/^;+/, "").trim();
  if (t.startsWith("---")) t = t.slice(3).trimStart();
  if (!t.startsWith(TAG)) return null;
  const rest = t.slice(TAG.length);
  if (rest && !/^\s/.test(rest)) return null;
  return rest.trim().replace(/-+$/, "").trim();
}

export const markerLine = (name: string) => `; --- ${TAG} ${name} ---`;

/** A section of the code: its marker line (absent for text before the first marker) and its
 * text, as offsets. */
export interface CodeSection { name: string; marker: { from: number; to: number } | null; from: number; to: number }

export function parseSections(doc: Text | string): CodeSection[] {
  const text = typeof doc === "string" ? doc : doc.toString();
  const out: CodeSection[] = [];
  let cur: CodeSection = { name: "", marker: null, from: 0, to: 0 };
  let pos = 0;
  for (const line of text.split("\n")) {
    const end = pos + line.length;
    const name = markerName(line);
    if (name !== null) {
      cur.to = pos;
      if (cur.marker || cur.to > cur.from) out.push(cur);
      const next = Math.min(end + 1, text.length);
      cur = { name, marker: { from: pos, to: end }, from: next, to: next };
    }
    pos = end + 1;
  }
  cur.to = text.length;
  if (cur.marker || cur.to > cur.from || out.length === 0) out.push(cur);
  return out;
}

export const isSplit = (text: string) => parseSections(text).some((s) => s.marker);

// ---- showing one section in the editor ----------------------------------------------------

/** The section shown in the editor; null shows all the code. */
export const focusedSection = signal<string | null>(null);

export const setFocus = StateEffect.define<string | null>();

function hidden(state: EditorState, name: string | null): DecorationSet {
  if (name === null) return Decoration.none;
  const doc = state.doc;
  const s = parseSections(doc).find((x) => x.name === name && (x.marker || name === ""));
  if (!s) return Decoration.none;
  const ranges = [];
  const hide = Decoration.replace({ block: true });
  const headEnd = s.marker ? s.marker.to : s.from - 1;
  if (headEnd >= 0 && (s.marker || s.from > 0)) ranges.push(hide.range(0, doc.lineAt(headEnd).to));
  if (s.to < doc.length) {
    const first = doc.lineAt(s.to);
    ranges.push(hide.range(first.from, doc.length));
  }
  return Decoration.set(ranges, true);
}

const focusField = StateField.define<{ name: string | null; deco: DecorationSet }>({
  create: () => ({ name: null, deco: Decoration.none }),
  update(v, tr) {
    let name = v.name;
    for (const e of tr.effects) if (e.is(setFocus)) name = e.value;
    if (name === v.name && !tr.docChanged) return v;
    return { name, deco: hidden(tr.state, name) };
  },
  provide: (f) => [
    EditorView.decorations.from(f, (v) => v.deco),
    EditorView.atomicRanges.of((view) => view.state.field(f).deco),
  ],
});

/** The editor extension that hides the lines outside the focused section. */
export function sectionFocus(): Extension {
  return focusField;
}

/** Shows one section (or all code for null) in `view` and puts the cursor at its start. */
export function showSection(view: EditorView | null, name: string | null) {
  focusedSection.value = name;
  if (!view) return;
  const s = name === null ? null : parseSections(view.state.doc).find((x) => x.name === name);
  view.dispatch({
    effects: setFocus.of(name),
    selection: s ? { anchor: Math.min(s.from, view.state.doc.length) } : undefined,
    scrollIntoView: true,
  });
  view.focus();
}

// ---- the sidebar ---------------------------------------------------------------------------

interface SectionView { name: string; lines: number; procedures: string[] }
interface Proposal { code: string; sections: SectionView[] }

function procedureNames(text: string): string[] {
  const out: string[] = [];
  for (const line of text.split("\n")) {
    const m = /^\s*to(?:-report)?\s+([^\s;[\]]+)/i.exec(line);
    if (m) out.push(m[1].toLowerCase());
  }
  return out;
}

const validName = (n: string) => /^[A-Za-z0-9_\-][A-Za-z0-9_.\-]*$/.test(n);

/** The Code tab's sections list. `view` is the open editor; `flush` sends typing the host
 * doesn't have yet, before a change made there. */
export function CodeSections({ view, flush }: { view: () => EditorView | null; flush: () => Promise<void> }) {
  const m = model.value!;
  const [text, setText] = useState(m.code);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const [filesOpen, setFilesOpen] = useState(false);
  const [mode, setMode] = useState<[string, string] | null>(null);

  // Follow the editor's text (the sidebar re-reads it a few times a second while typing).
  useEffect(() => {
    const t = setInterval(() => {
      const v = view();
      const now = v ? v.state.doc.toString() : model.value?.code ?? "";
      setText((old) => (old === now ? old : now));
    }, 400);
    return () => clearInterval(t);
  }, [m.id]);
  useEffect(() => { invoke<[string, string] | null>("code_split_mode", { id: m.id }).then(setMode).catch(() => setMode(null)); }, [m.id, m.path]);

  const sections = parseSections(text);
  const split = sections.some((s) => s.marker);
  const includes = outline.value.filter((e) => e.kind === "includes" && e.name.toLowerCase().endsWith(".nls"));
  // Files Logos writes itself (the LLM bridge, agent behavior) stay files.
  const generated = (name: string) => /(^|\/)logos-[^/]*\.nls$/i.test(name);
  const focus = focusedSection.value;
  // A section that no longer exists (renamed or removed) shows all the code again.
  useEffect(() => {
    const v = view();
    const now = v ? parseSections(v.state.doc) : sections;
    if (focus !== null && !now.some((s) => s.name === focus && (s.marker || focus === ""))) showSection(v, null);
  }, [text, focus]);

  const edit = (changes: { from: number; to: number; insert: string }[]) => {
    const v = view();
    if (!v) return;
    v.dispatch({ changes, userEvent: "input" });
  };
  const add = () => {
    const v = view();
    if (!v) return;
    let n = 1;
    const names = new Set(sections.map((s) => s.name.toLowerCase()));
    while (names.has(`section-${n}`)) n++;
    const name = `section-${n}`;
    const doc = v.state.doc.toString();
    const insert = (doc.length && !doc.endsWith("\n") ? "\n" : "") + markerLine(name) + "\n";
    edit([{ from: doc.length, to: doc.length, insert }]);
    showSection(v, name);
    setRenaming(name);
  };
  const rename = (s: CodeSection, to: string) => {
    setRenaming(null);
    to = to.trim();
    if (!s.marker || to === s.name) return;
    if (!validName(to)) { showToast($t("sections.a_section_name_can_have_only")); return; }
    if (sections.some((x) => x !== s && x.name.toLowerCase() === to.toLowerCase())) { showToast(`There is a section ${to} already.`); return; }
    edit([{ from: s.marker.from, to: s.marker.to, insert: markerLine(to) }]);
    if (focus === s.name) showSection(view(), to);
  };
  const merge = (s: CodeSection) => {
    if (!s.marker) return;
    // Remove the marker line; the section's code joins the one before it.
    edit([{ from: s.marker.from, to: Math.min(s.marker.to + 1, text.length), insert: "" }]);
    if (focus === s.name) showSection(view(), null);
  };
  const move = async (procedure: string, to: string) => {
    try {
      await flush();
      await invoke("code_split_move", { id: m.id, procedure, section: to });
      addActivity(`Moved ${procedure} to section ${to}`);
    } catch (e) { showToast(errorText(e)); }
  };
  const openProposal = async () => {
    try {
      await flush();
      setProposal(await invoke<Proposal>("code_split_propose", { code: view()?.state.doc.toString() ?? m.code }));
    } catch (e) { showToast(errorText(e)); }
  };
  const applyProposal = async () => {
    setProposal(null);
    try {
      await flush();
      await invoke("code_split_apply", { id: m.id });
      addActivity("Divided the code into sections");
      setMode(["sections", ""]);
      showSection(view(), null);
    } catch (e) { showToast(errorText(e)); }
  };
  const removeMarkers = async () => {
    try {
      await flush();
      await invoke("code_split_remove", { id: m.id });
      setMode(null);
      showSection(view(), null);
    } catch (e) { showToast(errorText(e)); }
  };
  const bringBack = async (files: string[]) => {
    try {
      await flush();
      await invoke("code_split_from_files", { id: m.id, files });
      addActivity(`Brought ${files.join(", ")} back into the code`);
      setMode(["sections", ""]);
    } catch (e) { showToast(errorText(e)); }
  };

  const named = sections.filter((s) => s.marker);
  return (
    <nav class="cs-side" aria-label={$t("sections.code_sections")}>
      <div class="cs-head">
        <span>{$t("sections.sections")}</span>
        <span style="flex: 1" />
        {split && <button class="icon-btn" title={$t("sections.add_a_section_at_the_end")} aria-label={$t("sections.add_a_section")} onClick={add}><Icon name="add" /></button>}
      </div>
      {!split ? (
        <div class="cs-empty">
          <p>{$t("sections.divide_the_code_into_sections_such")}</p>
          <button class="btn small" onClick={() => void openProposal()}>{$t("sections.divide_into_sections")}</button>
        </div>
      ) : (
        <ul class="cs-list">
          <li><button class={"cs-item" + (focus === null ? " selected" : "")} onClick={() => showSection(view(), null)}>
            <span class="cs-name">{$t("sections.all_code")}</span><span class="cs-count">{text.split("\n").length}</span>
          </button></li>
          {sections.map((s) => {
            const label = s.marker ? s.name : "(before the first section)";
            const key = s.marker ? s.name : "";
            const lines = text.slice(s.from, s.to).split("\n").length - 1;
            const procs = procedureNames(text.slice(s.from, s.to));
            const selected = focus === key && (s.marker !== null || key === "");
            return (
              <li>
                {renaming === s.name && s.marker ? (
                  <input class="cs-rename mono" value={s.name} aria-label={`New name for section ${s.name}`}
                    ref={(el) => { if (el) setTimeout(() => { if (document.activeElement !== el) { el.focus(); el.select(); } }); }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") rename(s, (e.target as HTMLInputElement).value);
                      if (e.key === "Escape") setRenaming(null);
                    }}
                    onBlur={(e) => rename(s, (e.target as HTMLInputElement).value)} />
                ) : (
                  <div class={"cs-row" + (selected ? " selected" : "")}>
                    <button class="cs-item" onClick={() => showSection(view(), key)}
                      onDblClick={() => s.marker && setRenaming(s.name)} title={s.marker ? "Double-click to rename" : undefined}>
                      <span class={"cs-name" + (s.marker ? " mono" : " muted")}>{label}</span><span class="cs-count">{lines}</span>
                    </button>
                    {s.marker && <>
                      <button class="icon-btn cs-act" title={$t("sections.rename")} aria-label={`Rename section ${s.name}`} onClick={() => setRenaming(s.name)}><Icon name="edit" /></button>
                      <button class="icon-btn cs-act" title={$t("sections.join_with_the_section_before_removes")} aria-label={`Join section ${s.name} with the one before`} onClick={() => merge(s)}><Icon name="close" /></button>
                    </>}
                  </div>
                )}
                {selected && procs.length > 0 && named.length > 1 && (
                  <ul class="cs-procs">
                    {procs.map((p) => (
                      <li>
                        <span class="mono">{p}</span>
                        <select aria-label={`Move ${p} to section`} value="" onChange={(e) => {
                          const to = (e.target as HTMLSelectElement).value;
                          (e.target as HTMLSelectElement).value = "";
                          if (to) void move(p, to);
                        }}>
                          <option value="">{$t("sections.move_to")}</option>
                          {named.filter((x) => x.name !== s.name && x.name !== "declarations").map((x) => <option value={x.name}>{x.name}</option>)}
                        </select>
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {includes.length > 0 && (
        <>
          <div class="cs-head"><span>{$t("sections.included_files")}</span></div>
          <ul class="cs-list">
            {includes.map((e) => (
              <li><div class="cs-row">
                <button class="cs-item" onClick={() => openDoc({ id: `nls-${e.name}`, kind: "nls", path: e.name })} title={$t("sections.open_in_its_own_tab")}>
                  <span class="cs-name mono">{e.name}</span>
                </button>
                {!generated(e.name) && <button class="icon-btn cs-act" title={$t("sections.bring_back_into_the_model_s")} aria-label={`Bring ${e.name} back into the code`}
                  disabled={dirty.value} onClick={() => void bringBack([e.name])}><Icon name="section" /></button>}
              </div></li>
            ))}
          </ul>
        </>
      )}
      {split && (
        <div class="cs-foot">
          <button class="link-btn small" onClick={() => setFilesOpen(true)}>{$t("sections.save_sections_as_nls_files")}</button>
          <button class="link-btn small" onClick={() => void removeMarkers()}>{$t("sections.remove_the_section_lines")}</button>
          {mode && <span class="muted small">logos.toml: {mode[0]}{mode[1] ? ` in ${mode[1]}/` : ""}</span>}
        </div>
      )}
      {proposal && <ProposalDialog proposal={proposal} onApply={() => void applyProposal()} onCancel={() => setProposal(null)} />}
      {filesOpen && <FilesDialog sections={named.map((s) => s.name)} text={text} onClose={() => setFilesOpen(false)} />}
    </nav>
  );
}

function ProposalDialog({ proposal, onApply, onCancel }: { proposal: Proposal; onApply: () => void; onCancel: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { ref.current?.querySelector<HTMLElement>("button.primary")?.focus(); }, []);
  return (
    <div class="overlay" onKeyDown={(e) => { if (e.key === "Escape") onCancel(); }}>
      <div class="settings cs-dialog" role="dialog" aria-modal="true" aria-labelledby="cs-prop-title" ref={ref}>
        <header><h2 id="cs-prop-title">{$t("sections.divide_the_code_into_sections")}</h2></header>
        <div class="cs-dialog-body">
          <p>Declarations come first, then setup and initialization, then the other procedures, then one section for each breed with the procedures named after it. Every procedure and comment is kept; a comment just above a procedure moves with it. You can rename sections and move procedures afterwards, and Undo takes it all back.</p>
          <table class="grid-table">
            <thead><tr><th>{$t("sections.section")}</th><th>{$t("sections.lines")}</th><th>{$t("sections.procedures")}</th></tr></thead>
            <tbody>
              {proposal.sections.map((s) => (
                <tr><td class="mono">{s.name}</td><td>{s.lines}</td>
                  <td class="cs-proc-cell">{s.procedures.length ? s.procedures.join(", ") : <span class="muted">{$t("sections.declarations")}</span>}</td></tr>
              ))}
            </tbody>
          </table>
        </div>
        <footer>
          <button class="btn" onClick={onCancel}>{$t("sections.cancel")}</button>
          <button class="btn primary" onClick={onApply}>{$t("sections.divide")}</button>
        </footer>
      </div>
    </div>
  );
}

function FilesDialog({ sections, text, onClose }: { sections: string[]; text: string; onClose: () => void }) {
  const m = model.value!;
  const [folder, setFolder] = useState("code");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Sections with declarations stay in the model, where NetLogo reads them.
  const parts = parseSections(text).filter((s) => s.marker);
  const declares = (body: string) => /^\s*(globals|breed|[\w-]+-own|extensions|__includes|directed-link-breed|undirected-link-breed)\s*\[/im.test(body);
  const moving = parts.filter((s) => !declares(text.slice(s.from, s.to))).map((s) => s.name);
  const staying = sections.filter((s) => !moving.includes(s));
  const file = (n: string) => (folder.trim().replace(/^\/+|\/+$/g, "") ? `${folder.trim().replace(/^\/+|\/+$/g, "")}/${n}.nls` : `${n}.nls`);
  const go = async () => {
    setBusy(true);
    setError(null);
    try {
      const files = await invoke<string[]>("code_split_to_files", { id: m.id, folder: folder.trim() });
      addActivity(`Saved ${files.length} sections as .nls files`);
      showToast(`Saved ${files.join(", ")} and the model`);
      onClose();
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };
  return (
    <div class="overlay" onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div class="settings cs-dialog" role="dialog" aria-modal="true" aria-labelledby="cs-files-title">
        <header><h2 id="cs-files-title">{$t("sections.save_sections_as_nls_files_2")}</h2></header>
        <div class="cs-dialog-body">
          <p>{$t("sections.each_section_becomes_a_file_listed")} <span class="mono">{$t("sections.includes")}</span>, the way NetLogo splits code across files. The model is saved, and the files open in their own tabs from the Included files list.</p>
          <label class="cs-field">{$t("sections.folder_inside_the_model_s_folder")}
            <input type="text" class="mono" value={folder} placeholder={$t("sections.the_model_s_folder")} onInput={(e) => setFolder((e.target as HTMLInputElement).value)} /></label>
          {moving.length > 0 ? <ul class="cs-files">{moving.map((n) => <li class="mono">{file(n)}</li>)}</ul> : <p class="err">{$t("sections.no_section_can_become_a_file")}</p>}
          {staying.length > 0 && <p class="muted small">Stay in the model because they have declarations: {staying.join(", ")}.</p>}
          {dirty.value && <p class="err">{$t("sections.save_the_model_first")}</p>}
          {error && <p class="err" role="alert">{error}</p>}
        </div>
        <footer>
          <button class="btn" onClick={onClose}>{$t("sections.cancel")}</button>
          <button class="btn primary" disabled={busy || dirty.value || moving.length === 0} onClick={() => void go()}>{$t("sections.save_as_files")}</button>
        </footer>
      </div>
    </div>
  );
}
