// Small pieces the classroom documents share: the model's globals, the folders beside the model, the More fold, and the marks.

import { useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { signal } from "@preact/signals";
import { ask, open as openDialog } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { addActivity, model, showToast } from "../state";
import { type Status } from "./assignmentimport";
import { type Global, type Preset, globalsOf, stopText, choosing, observing } from "./logic";

/** The model's presets, read with the experiments. */
export const presets = signal<Preset[]>([]);

export async function refreshPresets() {
  const m = model.value;
  if (!m) return;
  try { presets.value = await invoke<Preset[]>("presets_list", { id: m.id }); } catch { presets.value = []; }
}

export const globals = (): Global[] => globalsOf(model.value?.widgets ?? []);

/** `name` in the model's folder, for a save dialog's starting point. */
export function besideModel(name: string): string {
  const p = model.value?.path ?? "";
  const cut = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  return cut < 0 ? name : p.slice(0, cut + 1) + name;
}

/** `name` in the folder the assignment (*.lga) sits in: its model is unpacked into a folder
 * beside it, which a student wouldn't look in. */
export function besideAssignment(name: string): string {
  const p = model.value?.path ?? "";
  const parts = p.split(/[\\/]/);
  if (parts.length < 3) return besideModel(name);
  const sep = p.includes("\\") ? "\\" : "/";
  return [...parts.slice(0, -2), name].join(sep);
}

export const ASSIGNMENT_FILTER = { name: "Logos assignment (*.lga)", extensions: ["lga"] };

export const SUBMISSION_FILTER = { name: "Logos submission (*.lgs)", extensions: ["lgs"] };

const STATUS_LABEL: Record<Status, string> = { found: "Found", guessed: "Guessed", missing: "Missing" };

export function StatusChip({ status }: { status: Status }) {
  return <span class={`status-chip ${status}`}>{STATUS_LABEL[status]}</span>;
}

/** What isn't needed every time, folded; its contents made only once it is opened. Opens by
 * itself where `start` (an import that missed something, say). */
export function More({ start = false, label = "More", children }: { start?: boolean; label?: string; children: preact.ComponentChildren }) {
  const [open, setOpen] = useState(start);
  return (
    <details class="more" open={open} onToggle={(ev) => setOpen((ev.currentTarget as HTMLDetailsElement).open)}>
      <summary>{label}</summary>
      {open && children}
    </details>
  );
}

/** What the import guessed or missed, in a line; nothing when it found everything. */
export function Marks({ findings }: { findings: { what: string; status: Status }[] }) {
  const of = (s: Status) => [...new Set(findings.filter((f) => f.status === s).map((f) => f.what.toLowerCase()))];
  const guessed = of("guessed"), missing = of("missing");
  if (!guessed.length && !missing.length) return null;
  return (
    <p class="small marks">
      {missing.length > 0 && <><StatusChip status="missing" /> {missing.join(", ")} </>}
      {guessed.length > 0 && <><StatusChip status="guessed" /> {guessed.join(", ")}</>}
    </p>
  );
}

/** A part in a sentence, as the review reads it. */
export function partSummary(p: Preset): string {
  const q = p.questions.length ? `; ${p.questions.length} question${p.questions.length === 1 ? "" : "s"}` : "";
  if (observing(p)) return `Students run the model and take snapshots${p.snapshots?.length ? `: ${p.snapshots.map((s) => s.name).join(", ")}` : ""}${q}.`;
  const runs = `${p.repetitions} run${p.repetitions === 1 ? "" : "s"} per value, each ${stopText(p.stopTick)}`;
  if (choosing(p)) return `Students choose one of ${p.choices!.length} settings to vary (${p.choices!.map((c) => c.name).join(", ")}); ${runs}${q}.`;
  const v = p.parameters[0];
  return v ? `Varies ${v.name} over ${v.values.join(", ") || "values students choose"}; ${runs}${q}.` : `Varies nothing yet${q}.`;
}

/** The worked assignment in a submission, shown on the check page as the student exported it. */
export function DocumentFrame({ html, title }: { html: string; title: string }) {
  const [height, setHeight] = useState(600);
  return (
    <iframe class="document-frame" title={title} sandbox="allow-same-origin" srcdoc={html} style={`height: ${height}px`}
      onLoad={(ev) => {
        const d = (ev.currentTarget as HTMLIFrameElement).contentDocument;
        if (d) setHeight(d.documentElement.scrollHeight + 24);
      }} />
  );
}

/** Imports a Word document or a PDF as the instructions, after saying what each keeps. */
export function ImportButton({ onText }: { onText: (md: string) => void }) {
  const run = async () => {
    const m = model.value;
    if (!m) return;
    const ok = await ask(
      "Choose a Word document (.docx) or a PDF. Its text replaces the instructions written here, as a starting point to edit.\n\n"
        + "Word keeps headings, bulleted and numbered lists, bold, italic, links, tables and pictures.\n\n"
        + "A PDF gives its text and its pictures; its layout (columns, tables, fonts, spacing) is lost, so check the headings and lists after.",
      { title: "Import instructions", kind: "info", okLabel: "Choose a file…", cancelLabel: "Cancel" });
    if (!ok) return;
    const path = await openDialog({ multiple: false, filters: [{ name: "Word document or PDF (*.docx, *.pdf)", extensions: ["docx", "pdf"] }] });
    if (typeof path !== "string") return;
    try {
      onText(await invoke<string>("assignment_import", { id: m.id, path }));
      addActivity(`Imported instructions from ${path.split(/[\\/]/).pop()}`);
    } catch (er) { showToast(errorText(er)); }
  };
  return <button type="button" class="btn small" onMouseDown={(e) => e.preventDefault()} onClick={() => void run()}
    title="Start the instructions from a Word document or a PDF">Import from Word or PDF…</button>;
}
