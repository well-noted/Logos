// Making an assignment: the document that packages one, reading one in, and the handout and its PDF.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { ask, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { errorText } from "../ipc";
import { addActivity, dirty, instructorMode, model, outline, saveModel, showToast } from "../state";
import { type Flag, type ReadAssignment, addNote, countFindings, readAssignment } from "./assignmentimport";
import { isTourFile, parseTour, relativeTo } from "../walkthrough/tours";
import { MarkdownEditor, MarkdownView } from "./mdeditor";
import { type Preset, monitorsOf, choosing, observing } from "./logic";
import { $t } from "../i18n";
import {
  ASSIGNMENT_FILTER, ImportButton, Marks, More, StatusChip, besideModel, globals, partSummary, presets, refreshPresets,
} from "./common";
import { ImportedPresetFields } from "./presetdoc";
import { InstructorOnly } from "./instructor";
import { forgetKept, kept, useKept } from "./keep";
import { saveHandout } from "./handout";

/** What Make a Logos assignment fills in from (`assignment_draft`). */
interface PackageSpec { title: string; instructions: string; parts: string[]; author?: string; credit: string; files: string[]; studentsChangeLogosSettings?: boolean; assistantOff?: boolean }

/** Makes a Logos assignment of the open model from its presets. */
export function MakeAssignmentDoc() {
  const m = model.value;
  useEffect(() => { refreshPresets(); }, [m?.id]);
  // What is typed here is kept when the tab is switched away and back, while Logos runs.
  const key = `make ${m?.path ?? ""} `;
  const [title, setTitle] = useKept(`${key}title`, () => (m?.name ?? "Assignment").replace(/\.nlogox?$/i, ""));
  const [instructions, setInstructions] = useKept(`${key}instructions`, "");
  const [author, setAuthor] = useKept(`${key}author`, "");
  const [credit, setCredit] = useKept(`${key}credit`, "");
  const [parts, setParts] = useKept<string[]>(`${key}parts`, []);
  const [files, setFiles] = useKept(`${key}files`, "");
  const [logosSettings, setLogosSettings] = useKept(`${key}logosSettings`, false);
  const [assistantOff, setAssistantOff] = useKept(`${key}assistantOff`, false);
  const [tourFile, setTourFile] = useKept(`${key}tourFile`, "");
  const [busy, setBusy] = useState(false);
  const [from, setFrom] = useKept<string | null>(`${key}from`, null);
  const [review, setReview] = useKept<{ read: ReadAssignment; file: string } | null>(`${key}review`, null);
  useEffect(() => {
    if (!m || kept.has(`${key}loaded`)) return;
    kept.set(`${key}loaded`, true);
    invoke<PackageSpec | null>("assignment_draft", { id: m.id }).then((d) => {
      if (!d) return;
      setTitle(d.title); setInstructions(d.instructions); setAuthor(d.author ?? ""); setCredit(d.credit);
      setFiles(d.files.filter((f) => !isTourFile(f)).join("\n")); setTourFile(d.files.find(isTourFile) ?? "");
      setLogosSettings(!!d.studentsChangeLogosSettings);
      setAssistantOff(!!d.assistantOff);
      setParts(d.parts);
      setFrom(d.title);
    }).catch(() => {});
  }, [m?.id]);
  if (!m) return <div class="doc-page"><p class="muted">Open a model first.</p></div>;
  if (!instructorMode.value) return <InstructorOnly what="Logos assignments are made" />;
  if (review) {
    return <ImportReview read={review.read} file={review.file} assistantOff={assistantOff} keyPrefix={`${key}review `}
      onCancel={() => { forgetKept(`${key}review `); setReview(null); }} onSaved={(t, md, names, off) => {
      forgetKept(`${key}review `);
      setTitle(t); setInstructions(md); setParts(names); setAssistantOff(off); setFrom(null); setReview(null);
      showToast(`Filled in from ${review.file}: ${names.length} preset${names.length === 1 ? "" : "s"} saved.`);
    }} />;
  }
  const missing = parts.filter((p) => !presets.value.some((x) => x.name === p));
  const importWhole = async () => {
    const ok = await ask(
      "Choose the assignment as a Word document (.docx). Logos reads its title, instructions and parts, and for each part the settings "
        + "its table names, what it varies, the runs, the stop, what to record and the questions, by rules (no language model).\n\n"
        + "Nothing is saved until you have reviewed what was found, guessed and missing.",
      { title: "Import a whole assignment", kind: "info", okLabel: "Choose a file…", cancelLabel: "Cancel" });
    if (!ok) return;
    const path = await openDialog({ multiple: false, filters: [{ name: "Word document (*.docx)", extensions: ["docx"] }] });
    if (typeof path !== "string") return;
    setBusy(true);
    try {
      const md = await invoke<string>("assignment_import", { id: m.id, path });
      const facts = { globals: globals(), monitors: monitorsOf(m.widgets), breeds: outline.value.filter((e) => e.kind === "breed").map((e) => e.name) };
      setReview({ read: readAssignment(md, facts), file: path.split(/[\\/]/).pop() ?? path });
    } catch (er) { showToast(errorText(er)); } finally { setBusy(false); }
  };
  const toggle = (name: string, on: boolean) => setParts(on ? [...parts, name] : parts.filter((p) => p !== name));
  // A walkthrough in the model's folder, checked that Logos can run it.
  const chooseTour = async () => {
    const folder = m.path.replace(/[\\/][^\\/]*$/, "");
    const path = await openDialog({ multiple: false, defaultPath: folder, filters: [{ name: "Logos walkthrough (*.lgw)", extensions: ["lgw"] }] });
    if (typeof path !== "string") return;
    const rel = relativeTo(folder, path);
    if (rel === null) { showToast($t("classroom.put_the_walkthrough_in_the_model")); return; }
    try {
      const { tour, problems } = parseTour(await invoke<string>("walkthrough_read", { path }));
      if (!tour) { showToast(`${rel} isn't a walkthrough Logos can use: ${problems.slice(0, 2).map((p) => `line ${p.line}: ${p.text}`).join(" ")}`); return; }
      setTourFile(rel);
      showToast(`Students will be offered ${tour.title}.`);
    } catch (er) { showToast(errorText(er)); }
  };
  const make = async () => {
    if (parts.length === 0) { showToast($t("classroom.choose_at_least_one_preset_as")); return; }
    if (dirty.value) await saveModel();
    const out = await saveDialog({ defaultPath: besideModel(`${title.trim() || "assignment"}.lga`), filters: [ASSIGNMENT_FILTER] });
    if (typeof out !== "string") return;
    setBusy(true);
    try {
      const data = files.split("\n").map((f) => f.trim()).filter(Boolean);
      const spec = { title, instructions, parts, author, credit, files: tourFile.trim() ? [...data, tourFile.trim()] : data, studentsChangeLogosSettings: logosSettings, assistantOff };
      const manifest = await invoke<{ files: string[] }>("assignment_make", { id: m.id, spec, output: out });
      addActivity(`Made the Logos assignment ${title} (${manifest.files.length + 1} files)`);
      showToast(`Assignment saved: ${out}`);
      revealItemInDir(out).catch(() => {});
    } catch (er) { showToast(errorText(er)); } finally { setBusy(false); }
  };
  return (
    <div class="doc-page experiment-editor">
      <h2>Make a Logos assignment</h2>
      <p class="muted">One file students open, work through and hand back.</p>
      <p><button class="btn" disabled={busy} data-tour="assignment.import" onClick={() => void importWhole()}>Import a whole assignment from Word…</button>
        <span class="muted small"> fills in everything below, after you review it.</span></p>
      {from !== null && <p class="small" role="note">Filled in from {from}, as it was last made; saving writes a new file.</p>}
      {missing.length > 0 && <p class="small err" role="note">This model has no preset named {missing.join(", ")}; untick it or make the preset.</p>}
      <div class="form-grid" style="grid-template-columns: 200px 1fr">
        <label for="as-title">Title</label>
        <div><input id="as-title" type="text" value={title} onInput={(ev) => setTitle((ev.target as HTMLInputElement).value)} /></div>
        <label>Instructions</label>
        <div><MarkdownEditor id={m.id} label="The assignment's instructions" value={instructions} rows={10}
          onChange={setInstructions} extra={<ImportButton onText={setInstructions} />} /></div>
        <label>Parts, in order</label>
        <div data-tour="assignment.parts">
          {presets.value.length === 0 && <p class="muted small" style="margin: 0">This model has no presets yet: make them with New preset… in the Experiments panel.</p>}
          {[...missing, ...presets.value.map((p) => p.name)].map((name) => ({ name })).map((p) => (
            <label style="display: block"><input type="checkbox" checked={parts.includes(p.name)} onChange={(ev) => toggle(p.name, (ev.target as HTMLInputElement).checked)} />
              {" "}{p.name}{parts.includes(p.name) && <span class="muted small"> (part {parts.indexOf(p.name) + 1})</span>}</label>
          ))}
        </div>
      </div>
      <div data-tour="assignment.more">
      <More>
        <div class="form-grid" style="grid-template-columns: 200px 1fr">
          <label for="as-tour">Walkthrough for students</label>
          <div><input id="as-tour" type="text" placeholder="tour.lgw" style="width: min(320px, 70%)" value={tourFile} onInput={(ev) => setTourFile((ev.target as HTMLInputElement).value)} />
            {" "}<button class="btn small" onClick={() => void chooseTour()}>Choose…</button>
            <div class="muted small">A walkthrough file (*.lgw) in the model's folder, offered to students the first time they open the assignment. Help › Walkthroughs › Open a walkthrough file tries one first.</div></div>
          <label for="as-author">Assignment by</label>
          <div><input id="as-author" type="text" placeholder="You: your name, course and institution" value={author} onInput={(ev) => setAuthor((ev.target as HTMLInputElement).value)} /></div>
          <label for="as-credit">Model credit</label>
          <div><input id="as-credit" type="text" placeholder="For a model that isn't yours: its authors and license" value={credit} onInput={(ev) => setCredit((ev.target as HTMLInputElement).value)} />
            <div class="muted small">Each goes on a line of its own at the end of the handout and of the student's exported document, and under the assignment's card.</div></div>
          <label for="as-files">Data files the model reads</label>
          <div><textarea id="as-files" rows={2} style="width: 100%" placeholder="data/landscape.csv" value={files} onInput={(ev) => setFiles((ev.target as HTMLTextAreaElement).value)} />
            <span class="muted small">One per line, from the model's folder. Included .nls files and the instructions' pictures go in by themselves.</span></div>
          <span />
          <div><label><input type="checkbox" checked={logosSettings} onChange={(ev) => setLogosSettings((ev.target as HTMLInputElement).checked)} />
            {" "}Let students change Logos settings</label>
            <div class="muted small">Workers, design, analysis and the engine on a part's pages. Off, students see the instructions, their choice, Run and their answers.</div></div>
          <span />
          <div><label><input type="checkbox" checked={assistantOff} onChange={(ev) => setAssistantOff((ev.target as HTMLInputElement).checked)} />
            {" "}Turn off the AI assistant for this assignment</label>
            <div class="muted small">In the model opened from it, students see no assistant, whatever their settings say; their other models keep it. The submission says it was off, and the check says if any assistant chat was recorded.</div></div>
        </div>
      </More>
      </div>
      <div class="actions" style="margin-top: 12px">
        <button class="btn primary" disabled={busy || parts.length === 0} data-tour="assignment.save" onClick={make}>Save the assignment…</button>
        <button class="btn" disabled={busy || parts.length === 0} title="The instructions, each part and its questions, as students see them"
          onClick={() => void saveHandout(title, instructions, parts, credit, author)}>Save the handout as PDF…</button>
      </div>
    </div>
  );
}

/** What the rules read from a Word document, to check before any preset or the assignment is
 * saved: each part's preset with what was found, guessed and missing. */
function ImportReview({ read, file, assistantOff, keyPrefix, onCancel, onSaved }: {
  read: ReadAssignment; file: string; onCancel: () => void;
  /** Where its edits are kept while its tab is away (see `kept`). */
  keyPrefix: string;
  /** The make page's switch, which the review shows and may change. */
  assistantOff: boolean;
  onSaved: (title: string, instructions: string, parts: string[], assistantOff: boolean) => void;
}) {
  const m = model.value!;
  const [items, setItems] = useKept<Preset[]>(`${keyPrefix}items`, () => read.presets.map((p) => p.preset));
  const [include, setInclude] = useKept(`${keyPrefix}include`, () => read.presets.map((p) => p.complete));
  const [title, setTitle] = useKept(`${keyPrefix}title`, read.title);
  const [instructions, setInstructions] = useKept(`${keyPrefix}instructions`, read.instructions);
  // The document saying students may not use AI turns the assistant off, as a guess.
  const [aiOff, setAiOff] = useKept(`${keyPrefix}aiOff`, assistantOff || !!read.assistantOff);
  const [busy, setBusy] = useState(false);
  const counts = countFindings(read);
  const flagCount = read.flags.length + read.presets.reduce((n, p) => n + p.flags.length, 0);
  const existing = new Set(presets.value.map((p) => p.name));
  const ready = (p: Preset) => {
    const q = p.parameters[0];
    return p.name.trim() !== "" && (observing(p) || choosing(p) || !!q && (q.values.length > 0 || q.min != null && q.max != null));
  };
  const names = items.map((p) => p.name.trim().toLowerCase());
  const twice = (i: number) => names.indexOf(names[i]) !== i;
  const chosen = items.filter((p, i) => include[i] && ready(p) && !twice(i));
  const change = (i: number, p: Preset) => setItems(items.map((x, j) => (j === i ? p : x)));
  const save = async () => {
    setBusy(true);
    try {
      for (const p of chosen) await invoke("preset_save", { id: m.id, preset: p });
      await refreshPresets();
      addActivity(`Imported the assignment ${title} from ${file}: ${chosen.length} preset${chosen.length === 1 ? "" : "s"}`);
      onSaved(title, instructions, chosen.map((p) => p.name), aiOff);
    } catch (er) { showToast(errorText(er)); } finally { setBusy(false); }
  };
  return (
    <div class="doc-page experiment-editor import-review">
      <h2>Review the imported assignment</h2>
      <p class="muted">Read from {file}. Guesses and gaps are marked; open More on a part to change it. Nothing is saved
        until you press Save.</p>
      <p role="status"><StatusChip status="found" /> {counts.found} <StatusChip status="guessed" /> {counts.guessed} <StatusChip status="missing" /> {counts.missing}
        {flagCount > 0 && <> <span class="status-chip flag">To check</span> {flagCount}</>}</p>
      <div class="form-grid" style="grid-template-columns: 200px 1fr">
        <label for="ir-title">Title</label>
        <div><input id="ir-title" type="text" value={title} onInput={(ev) => setTitle((ev.target as HTMLInputElement).value)} /></div>
        <span />
        <div><label><input type="checkbox" checked={aiOff} onChange={(ev) => setAiOff((ev.target as HTMLInputElement).checked)} />
          {" "}Turn off the AI assistant for this assignment</label>
          {read.assistantOff && <span class="muted small"> <StatusChip status="guessed" /> {read.assistantOff}</span>}</div>
      </div>
      <Marks findings={read.findings} />
      <FlagList flags={read.flags} md={instructions} onChange={setInstructions} />
      <div class="card"><MarkdownView md={instructions} id={m.id} class="small" /></div>
      <More label="Edit the instructions">
        <MarkdownEditor id={m.id} label="The assignment's instructions" value={instructions} rows={10} onChange={setInstructions} />
      </More>
      <h3>Parts</h3>
      {items.map((p, i) => {
        const missing = read.presets[i].findings.some((f) => f.status === "missing") || !ready(p) || twice(i);
        return (
          <section class="card import-part">
            <label><input type="checkbox" checked={include[i]}
              onChange={(ev) => setInclude(include.map((v, j) => (j === i ? (ev.target as HTMLInputElement).checked : v)))} />
              {" "}<strong>{p.name}</strong></label>
            {include[i] && !ready(p) && <span class="small err"> can't be saved yet: choose what it varies under More.</span>}
            {include[i] && twice(i) && <span class="small err"> has the same name as a part above; rename it under More.</span>}
            {include[i] && ready(p) && existing.has(p.name) && <span class="small" style="color: var(--warning)"> replaces the part of this name</span>}
            <p class="small" style="margin: 4px 0">{partSummary(p)}</p>
            <Marks findings={read.presets[i].findings} />
            <FlagList flags={read.presets[i].flags} md={p.instructions} onChange={(instructions) => change(i, { ...p, instructions })} />
            <More start={missing}>
              <ul class="import-findings">
                {read.presets[i].findings.map((f) => <li><StatusChip status={f.status} /> <strong>{f.what}</strong>: {f.note}</li>)}
              </ul>
              <ImportedPresetFields p={p} onChange={(next) => change(i, next)} />
            </More>
          </section>
        );
      })}
      <div class="actions" style="margin-top: 12px">
        <button class="btn primary" disabled={busy || chosen.length === 0 || !title.trim()} onClick={() => void save()}>
          Save {chosen.length} preset{chosen.length === 1 ? "" : "s"} and fill in the assignment</button>
        <button class="btn" disabled={busy} onClick={onCancel}>Cancel</button>
      </div>
    </div>
  );
}

/** Text that doesn't fit how Logos runs the assignment, each with a note to add under it; the
 * instructor's words stay as they are unless a note is added. */
function FlagList({ flags, md, onChange }: { flags: Flag[]; md: string; onChange: (md: string) => void }) {
  if (!flags.length) return null;
  return (
    <details class="import-flags" open>
      <summary><span class="status-chip flag">To check</span> {flags.length} place{flags.length === 1 ? "" : "s"} where the text describes doing by hand what Logos does, or a chart elsewhere</summary>
      <ul>
        {flags.map((f) => {
          const added = md.includes(f.note);
          return (
            <li>
              <span class="muted small">{f.what}:</span> “{f.quote}”
              <div class="small">Suggested note: <em>In Logos: {f.note}</em>{" "}
                {added ? <span class="ok">Added.</span>
                  : <button class="btn small" onClick={() => onChange(addNote(md, f.anchor, f.note))}>Add this note</button>}</div>
            </li>
          );
        })}
      </ul>
      <p class="muted small" style="margin: 2px 0 0">Or change the text yourself under More. Nothing is changed unless you add it.</p>
    </details>
  );
}
