// The Info toolbar's "Import references" button and the citation warning list (docs/citations.md).
import { signal } from "@preact/signals";
import { useRef } from "preact/hooks";
import { Icon } from "../icons";
import { model, setInfo, showToast } from "../state";
import { decodeReferences, MAX_BYTES, parseReferences } from "./parse";
import { checkCitations, citeWarnings, importSummary, mergeReferences, type Skipped } from "./record";

/** What the last import skipped and noted; kept until the next import. */
const lastImport = signal<{ skipped: Skipped[]; notes: string[] }>({ skipped: [], notes: [] });

/** The toolbar button. */
export function ImportReferences() {
  const pick = useRef<HTMLInputElement>(null);
  const load = async (file: File) => {
    const forModel = model.value?.id;
    if (file.size > MAX_BYTES) { showToast(`${file.name} is ${Math.round(file.size / 1048576)} MB; references files over ${MAX_BYTES / 1048576} MB are not read. Export fewer entries.`); return; }
    const decoded = decodeReferences(new Uint8Array(await file.arrayBuffer()));
    if (model.value?.id !== forModel) { showToast(`${file.name} was not imported: another model was opened meanwhile.`); return; }
    const r = parseReferences(decoded.text);
    lastImport.value = { skipped: r.skipped, notes: decoded.note ? [decoded.note, ...r.notes] : r.notes };
    if (!r.entries.length) { showToast(`${file.name}: no references found${r.skipped[0] ? ` (${r.skipped[0].where} ${r.skipped[0].why})` : ""}.`); return; }
    const merged = mergeReferences(model.value?.info ?? "", r.entries);
    setInfo(merged.info);
    showToast(importSummary(merged.added, merged.updated, merged.unchanged, r.skipped));
  };
  return (
    <>
      <button class="btn small" onClick={() => pick.current?.click()}
        title="Add references from a BibTeX, RIS or CSL-JSON file (Zotero, Mendeley, EndNote and Paperpile export these)">
        <Icon name="file" /> Import references
      </button>
      <input ref={pick} type="file" accept=".bib,.bibtex,.ris,.json,.txt" hidden aria-label="References file"
        onChange={(e) => { const f = (e.target as HTMLInputElement).files?.[0]; (e.target as HTMLInputElement).value = ""; if (f) void load(f); }} />
    </>
  );
}

/** The warning list under the toolbar: citations without entries, entries without citations,
 * and what the last import skipped. Nothing when there is nothing to say. */
export function CiteNotes() {
  const m = model.value;
  if (!m) return null;
  const skipped = lastImport.value;
  const warnings = [...citeWarnings(checkCitations(m.info)),
    ...skipped.skipped.map((s) => `Skipped at ${s.where}: ${s.why}.`), ...skipped.notes];
  if (!warnings.length) return null;
  return (
    <div class="info-hints" role="note" aria-label="Notes on the references">
      <b>References:</b>
      <ul>{warnings.map((w, i) => <li key={i}>{w}</li>)}</ul>
    </div>
  );
}
