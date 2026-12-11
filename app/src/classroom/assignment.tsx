// The assignment open in a window: its state, the student's view of it, and the panel that lists its parts.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { signal } from "@preact/signals";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { errorText } from "../ipc";
import {
  addActivity, instructorMode, model, flushSaves, observationVersion, openDoc, reopenWork, showToast, workSaved,
} from "../state";
import { confirmDialog } from "../shell/dialog";
import { experiments, past } from "../experiments/panel";
import { MarkdownView, exportHtml } from "./mdeditor";
import { joinWords } from "./logic";
import { $t } from "../i18n";
import { More, SUBMISSION_FILTER, besideAssignment, presets } from "./common";
import { PAGE_FILTER, PDF_FILTER, printPage, saveHandout } from "./handout";
import { SavedLine } from "./notes";

interface AssignmentPart { part: string; preset: boolean; experiment?: string | null; results?: string | null; runs: number; observe?: boolean; snapshots?: number; complete?: boolean; left?: string[] }

interface AssignmentView { title: string; instructions: string; author?: string; credit: string; parts: AssignmentPart[]; modelUnchanged: boolean; logosSettings?: boolean; assistantOff?: boolean }

/** For the open model: whether it came from a Logos assignment, and whether its instructor lets
 * students change Logos settings. `null` until known. */
const assignmentMode = signal<{ id: number; assignment: boolean; logosSettings: boolean } | null>(null);

function noteAssignment(id: number, view: AssignmentView | null) {
  assignmentMode.value = { id, assignment: !!view, logosSettings: !!view?.logosSettings };
}

/** Whether the open model came from a Logos assignment, once known. */
export function inAssignment(): boolean {
  const m = model.value;
  const mode = assignmentMode.value;
  return !!m && mode?.id === m.id && mode.assignment;
}

/** Whether a part's pages hide Logos's own settings (workers, design, analysis, the engine,
 * notebooks): in a model opened from a Logos assignment, unless its instructor turned them on.
 * Instructor mode on the student's computer doesn't change it. `part` is the preset an
 * experiment was made from; other experiments show everything. */
export function useStudentView(part: string | null | undefined): boolean {
  const m = model.value;
  const mode = assignmentMode.value;
  const known = !!m && mode?.id === m.id;
  useEffect(() => {
    if (!m || known) return;
    invoke<AssignmentView | null>("assignment_view", { id: m.id }).then((v) => noteAssignment(m.id, v)).catch(() => noteAssignment(m.id, null));
  }, [m?.id, known]);
  if (!m || !part) return false;
  // Until it's known, a part's page starts without them rather than showing them for a moment.
  return known ? mode!.assignment && !mode!.logosSettings : true;
}

/** Each part's instructions and the assignment's, rendered as everywhere else. */
async function renderedInstructions(view: AssignmentView, id: number): Promise<{ assignmentHtml: string; instructionsHtml: Record<string, string> }> {
  const instructionsHtml: Record<string, string> = {};
  for (const part of view.parts) {
    const p = presets.value.find((x) => x.name === part.part);
    if (p?.instructions.trim()) instructionsHtml[part.part] = await exportHtml(p.instructions, id);
  }
  return { assignmentHtml: view.instructions.trim() ? await exportHtml(view.instructions, id) : "", instructionsHtml };
}

/** For a model opened from a Logos assignment: the instructions, each part with where it
 * stands, and Submit. Nothing for any other model. */
export function AssignmentPanel() {
  const m = model.value;
  const [view, setView] = useState<AssignmentView | null>(null);
  const [student, setStudent] = useState("");
  const [busy, setBusy] = useState(false);
  const runsKey = (experiments.value ?? []).map((e) => `${e.name}:${e.runCount}:${e.settings.preset ?? ""}`).join(",") + `|${past.value.length}`;
  useEffect(() => {
    if (!m) { setView(null); return; }
    invoke<AssignmentView | null>("assignment_view", { id: m.id }).then((v) => { setView(v); noteAssignment(m.id, v); }).catch(() => setView(null));
  }, [m?.id, runsKey, presets.value.length, observationVersion.value, workSaved.value.at]);
  // The walkthrough the assignment carries is offered the first time it opens.
  // Loaded when needed: the walkthrough player imports modules that import this one.
  useEffect(() => { if (m && view) void import("../walkthrough/engine").then((x) => x.offerAssignmentTour(m.id, view.title)); }, [m?.id, !!view]);
  // The part (or its experiment) open when the assignment was last closed opens again.
  useEffect(() => {
    const w = reopenWork.value;
    if (!m || !view || !w || experiments.value === null) return;
    reopenWork.value = null;
    // A part's experiment opens in the part's own tab (one tab per part).
    const of = experiments.value.find((e) => e.name === w.name)?.settings.preset;
    if (w.kind === "experiment" && of && view.parts.some((p) => p.part === of)) openDoc({ id: `part-${of}`, kind: "part", name: of });
    else if (w.kind === "experiment" && experiments.value.some((e) => e.name === w.name)) openDoc({ id: `exp-${w.name}`, kind: "experiment", name: w.name });
    else if (w.kind === "part" && view.parts.some((p) => p.part === w.name)) openDoc({ id: `part-${w.name}`, kind: "part", name: w.name });
  }, [m?.id, !!view, experiments.value === null, reopenWork.value]);
  if (!m || !view) return null;
  const start = (part: string) => openDoc({ id: `part-${part}`, kind: "part", name: part });
  // Submit waits for every part to be completed.
  const allDone = view.parts.every((p) => p.complete !== false);
  const notDone = view.parts.filter((p) => p.complete === false).map((p) => `${p.part} (${joinWords(p.left ?? [])})`).join("; ");
  const submit = async () => {
    if (!student.trim()) { showToast($t("classroom.type_your_name_for_the_submission")); return; }
    const out = await saveDialog({ defaultPath: besideAssignment(`${view.title} - ${student.trim()}.lgs`), filters: [SUBMISSION_FILTER] });
    if (typeof out !== "string") return;
    setBusy(true);
    try {
      const { assignmentHtml, instructionsHtml } = await renderedInstructions(view, m.id);
      const r = await invoke<{ path: string; missing: string[]; parts: number }>("assignment_submit", { id: m.id, student, output: out, instructionsHtml, assignmentHtml });
      addActivity(`Saved the submission of ${view.title}: ${r.parts} part${r.parts === 1 ? "" : "s"}${r.missing.length ? `; not run yet: ${r.missing.join(", ")}` : ""}`);
      showToast(r.missing.length ? `Submission saved without ${r.missing.join(", ")}, which has no finished runs.` : `Submission saved: ${r.path}`);
      revealItemInDir(r.path).catch(() => {});
    } catch (er) { showToast(errorText(er)); } finally { setBusy(false); }
  };
  // The whole assignment with the answers so far, as a PDF or a web page. Which one is
  // asked here, before the save dialog, which starts in the assignment's folder.
  const exportAll = async () => {
    const who = student.trim();
    await flushSaves();
    const asked = await confirmDialog({
      title: "Export your assignment",
      message: "The whole assignment with your answers and results so far, laid out like the instructor's document.",
      choices: [
        { value: "pdf", label: "PDF", note: "to hand in or print" },
        { value: "html", label: "Web page (HTML)", note: "opens in any browser, with the charts" },
      ],
      okLabel: "Choose where to save…", cancelLabel: "Cancel",
    });
    if (!asked.ok) return;
    const pdfChosen = asked.choice !== "html";
    const direct = await invoke<boolean>("handout_pdf_direct");
    const stem = `${view.title}${who ? ` - ${who}` : ""}`;
    const out = pdfChosen && !direct ? `${stem}.pdf` : await saveDialog({
      defaultPath: besideAssignment(`${stem}.${pdfChosen ? "pdf" : "html"}`),
      filters: [pdfChosen ? PDF_FILTER : PAGE_FILTER],
    });
    if (typeof out !== "string") return;
    setBusy(true);
    try {
      const { assignmentHtml, instructionsHtml } = await renderedInstructions(view, m.id);
      const pdf = /\.pdf$/i.test(out);
      if (pdf && !direct) {
        printPage(await invoke<string>("assignment_export", { id: m.id, student: who, output: null, assignmentHtml, instructionsHtml }), view.title);
        return;
      }
      await invoke<string>("assignment_export", { id: m.id, student: who, output: out, assignmentHtml, instructionsHtml });
      addActivity(`Exported ${view.title} with the answers`);
      showToast(`Saved: ${out}`);
      revealItemInDir(out).catch(() => {});
    } catch (er) { showToast(errorText(er)); } finally { setBusy(false); }
  };
  return (
    <section class="card assignment-panel" data-tour="assignment.card" aria-label="Assignment" style="margin: 6px; padding: 10px">
      <strong>{view.title}</strong>
      {view.instructions && <More label="Instructions"><MarkdownView md={view.instructions} id={m.id} class="small assignment-instructions" /></More>}
      {view.assistantOff && <p class="muted small" role="note">The AI assistant is turned off for this assignment.</p>}
      {!view.modelUnchanged && <p class="small err" role="note">The model has changed since the assignment was made; a submission shows this.</p>}
      <ol class="assignment-parts">
        {view.parts.map((p, i) => (
          <li class="ap-part">
            <span class="ap-num">{i + 1}.</span>
            <span class="ap-text">
              <button class="link-btn ap-name" title={`${p.part}: its instructions and choices`} disabled={!p.preset} onClick={() => start(p.part)}>{p.part}</button>
              <span class={p.complete ? "ap-status ok" : "ap-status"} title={!p.complete && p.left?.length ? `Left: ${joinWords(p.left)}` : undefined}>{p.complete ? "Completed"
                : p.observe ? (p.snapshots ? `${p.snapshots} snapshot${p.snapshots === 1 ? "" : "s"}` : "not started")
                : !p.experiment ? "not started" : p.results ? `${p.runs} run${p.runs === 1 ? "" : "s"} done` : "set up, not run yet"}</span>
            </span>
            {p.observe
              ? <button class="btn small ap-btn" disabled={!p.preset} onClick={() => start(p.part)}>{p.snapshots ? "Open" : "Start"}</button>
              : p.experiment
              ? <button class="btn small ap-btn" data-tour="assignment.start" onClick={() => start(p.part)}>Open</button>
              : <button class="btn small ap-btn" data-tour="assignment.start" disabled={busy || !p.preset} onClick={() => start(p.part)}>Start</button>}
          </li>
        ))}
      </ol>
      <div style="display: flex; gap: 4px; flex-wrap: wrap">
        <input type="text" data-tour="assignment.name" aria-label="Your name" placeholder="Your name" value={student} style="flex: 1; min-width: 100px"
          onInput={(ev) => setStudent((ev.target as HTMLInputElement).value)} />
        <button class="btn small primary" data-tour="assignment.submit" disabled={busy || !allDone} title={allDone ? undefined : `Every part completed first: ${notDone}`} onClick={submit}>Submit…</button>
        <button class="btn small" disabled={busy} title="The whole assignment with your answers so far, as a PDF or a web page"
          onClick={() => void exportAll()}>Export…</button>
        <button class="btn small" disabled={busy} title="The instructions, each part and its questions, as a PDF"
          onClick={() => void saveHandout(view.title, view.instructions, view.parts.map((p) => p.part), view.credit, view.author ?? "")}>Handout (PDF)…</button>
      </div>
      <SavedLine />
      {view.author && <p class="muted small" style="margin: 6px 0 0">Assignment by {view.author}</p>}
      {view.credit && <p class="muted small" style="margin: 2px 0 0">{view.credit}</p>}
      {instructorMode.value && <button class="btn small" style="margin-top: 6px" title="Make a Logos assignment, filled in from this one"
        onClick={() => openDoc({ id: "assignment-make", kind: "assignment" })}>Edit this assignment…</button>}
    </section>
  );
}
