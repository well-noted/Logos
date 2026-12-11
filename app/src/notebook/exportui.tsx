// The notebook's Export button and the ODD cells' Mark checked and Copy to the Info
// tab; the logic is in export.ts.

import { useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { render } from "../info/tab";
import { addActivity, model, setInfo, showToast } from "../state";
import { featureOn } from "../features";
import { type ExportCell, type ExportFacts, exportHtml, infoWithOdd, isDrafted, isStale, markChecked } from "./export";
import { $t } from "../i18n";

/** Export…: the notebook as HTML with a Methods section, the results as CSV and JSON and their
 *  dictionary beside it, and on request an RO-Crate package. */
export function ExportButton({ path, cells, busy, titleOf }: { path: string; cells: ExportCell[]; busy: boolean; titleOf: (kind: string) => string }) {
  const [open, setOpen] = useState(false);
  const [roCrate, setRoCrate] = useState(false);
  const [working, setWorking] = useState(false);
  const run = async () => {
    const m = model.value;
    if (!m) return;
    setWorking(true);
    try {
      const facts = await invoke<ExportFacts>("notebook_export_prepare", { id: m.id, path });
      const html = exportHtml(cells, facts, render, titleOf);
      const files = await invoke<string[]>("notebook_export_write", { id: m.id, path, html, facts, roCrate });
      const names = [...files.map((f) => f.split(/[\\/]/).pop() ?? f), ...facts.written];
      addActivity(`Exported ${path}: ${names.join(", ")}`);
      showToast(`Exported beside the notebook: ${names.join(", ")}`);
      setOpen(false);
    } catch (e) {
      showToast(`Can't export: ${errorText(e)}`);
    } finally {
      setWorking(false);
    }
  };
  return (
    <>
      <button class="btn small" title="Write the notebook as a web page with a Methods section, and its results as CSV and JSON" disabled={busy} onClick={() => setOpen(true)}>Export…</button>
      {open && (
        <div class="overlay" onClick={() => setOpen(false)} onKeyDown={(e) => { if (e.key === "Escape") setOpen(false); }}>
          <div class="settings confirm" role="dialog" aria-modal="true" aria-labelledby="nbx-h" onClick={(e) => e.stopPropagation()}>
            <header><h2 id="nbx-h">Export the notebook</h2></header>
            <div class="body">
              <p style="margin: 0">Beside the notebook, Logos writes:</p>
              <ul style="margin: 0">
                <li>a web page (.html) with the notebook's results and a Methods section written from what Logos knows: the engine and versions, the seeds, the experiment's design, the data files' sources, the language model calls;</li>
                <li>the results as CSV and JSON, and a data dictionary of their columns.</li>
              </ul>
              <label><input type="checkbox" checked={roCrate} onChange={(e) => setRoCrate((e.target as HTMLInputElement).checked)} />{" "}
                Also make an RO-Crate package (.zip) with the model, its data and the results, for sharing or archiving</label>
              <p class="muted" style="margin: 0">Run the notebook first, so the page has its charts and tables.</p>
              <div class="actions" style="justify-content: flex-end">
                <button class="btn" onClick={() => setOpen(false)}>Cancel</button>
                <button class="btn primary" disabled={working} onClick={() => void run()}>{working ? "Exporting…" : "Export"}</button>
              </div>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

/** With the `llm-and-publishing` feature, records checked ODD elements in the ODD kept beside the model
 *  (crates/logos-app/src/odd.rs); without it, does nothing. */
async function recordChecked(cells: { source: string; odd?: string | null }[]): Promise<void> {
  const m = model.value;
  if (!featureOn("llm-and-publishing") || !m) return;
  try {
    for (const c of cells) {
      if (c.odd) await invoke("odd_check", { id: m.id, element: c.odd, source: c.source });
    }
  } catch (e) {
    showToast(`The ODD beside the model wasn't updated: ${errorText(e)}`);
  }
}

/** Above an ODD element's cell: drafted, stale or checked, and Mark checked. */
export function OddBar({ element, source, busy, onSource }: { element?: string | null; source: string; busy: boolean; onSource: (s: string) => void }) {
  const drafted = isDrafted(source);
  const stale = isStale(source);
  const state = stale ? "The model changed since it was checked" : drafted ? "Drafted, not checked yet" : "Checked";
  const check = () => {
    const next = markChecked(source);
    onSource(next);
    void recordChecked([{ source: next, odd: element }]);
  };
  return (
    <div class="nb-analysis">
      <span class="nb-analysis-title">ODD element</span>
      <span class={drafted ? "nb-odd-drafted" : "nb-odd-checked"}>{state}</span>
      {drafted && <button class="link-btn" disabled={busy} title={`Removes the ${stale ? "line saying what changed" : "drafted line"}; edit the text first if it needs it`}
        onClick={(e) => { e.stopPropagation(); check(); }}>{stale ? "Mark checked again" : "Mark checked"}</button>}
    </div>
  );
}

/** Copies the checked ODD elements into the Info tab's "ODD protocol" section. */
export function OddCopyButton({ cells, busy }: { cells: { source: string; odd?: string | null }[]; busy: boolean }) {
  const copy = async () => {
    const m = model.value;
    if (!m) return;
    const next = infoWithOdd(m.info ?? "", cells);
    if (!next) {
      showToast($t("nbexportui.no_odd_element_is_checked_yet"));
      return;
    }
    if (next.drafted > 0) {
      const ok = await ask(`${next.drafted === 1 ? "1 element is" : `${next.drafted} elements are`} still drafted and will be left out. Copy the ${next.copied} checked ${next.copied === 1 ? "element" : "elements"} into the Info tab?`,
        { title: "Copy to the Info tab", kind: "info", okLabel: "Copy", cancelLabel: "Cancel" });
      if (!ok) return;
    }
    await setInfo(next.info);
    // The checked text as copied, edits after Mark checked included.
    await recordChecked(cells.filter((c) => c.odd && !isDrafted(c.source)));
    addActivity(`Copied ${next.copied} ODD elements into the Info tab`);
    showToast(`Copied ${next.copied} ODD ${next.copied === 1 ? "element" : "elements"} into the Info tab's "ODD protocol" section. Save the model to keep it.`);
  };
  const any = cells.some((c) => c.odd);
  if (!any) return null;
  const checked = cells.filter((c) => c.odd && !isDrafted(c.source)).length;
  return <button class="btn small" disabled={busy} title="Copy the checked ODD elements into the model's Info tab" onClick={() => void copy()}>
    Copy ODD to the Info tab ({checked} checked)</button>;
}
