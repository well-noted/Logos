// The Info tab's Cite button: the model's own citation as BibTeX, RIS or CITATION.cff, copied to the
// clipboard and saved as a file (open formats that Zotero, Mendeley, EndNote and Paperpile read).
// The record is read from the Info's "How to cite" line (src/citation/format.ts); the dialog fills in what
// it lacks, and can write the result back into that line so the Info stays the one source.

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { addActivity, model, setInfo, showToast } from "../state";
import { featureOn } from "../features";
import {
  type CitationFormat, type CitationRecord, FORMATS, chooseRecord, describedToRecord, fileName, gaps, problems, render,
  replaceHowToCite, type DescribedFields,
} from "./format";
import { $t } from "../i18n";

/** Today's date where the person is, not in UTC. */
const today = () => {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};

/** `path` with its file name replaced by `name`: where the model lives is the best place to offer. */
function inModelFolder(modelPath: string, name: string): string {
  const cut = Math.max(modelPath.lastIndexOf("/"), modelPath.lastIndexOf("\\"));
  return cut < 0 ? name : `${modelPath.slice(0, cut + 1)}${name}`;
}

const FIELD_NAMES: Record<string, string> = { authors: "authors", title: "title", year: "year (four digits)", version: "version", url: "repository address", date: "release date (YYYY-MM-DD)" };

export function CiteButton() {
  const [open, setOpen] = useState(false);
  const m = model.value;
  if (!m) return null;
  return (
    <>
      <button class="btn small" aria-haspopup="dialog" title="Export this model's citation for Zotero, Mendeley, EndNote or Paperpile (BibTeX, RIS or CITATION.cff)" onClick={() => setOpen(true)}>
        Cite…
      </button>
      {open && <CiteDialog onClose={() => setOpen(false)} />}
    </>
  );
}

function CiteDialog({ onClose }: { onClose: () => void }) {
  const m = model.value;
  const [format, setFormat] = useState<CitationFormat>("bibtex");
  const [edited, setEdited] = useState<Partial<CitationRecord>>({});
  const [declared, setDeclared] = useState<Partial<CitationRecord>>({});
  const [busy, setBusy] = useState(false);
  const first = useRef<HTMLTextAreaElement>(null);

  // When the app is built with publishing support, the model's publishing description (logos.toml [publication] and [[authors]]) is a
  // source too; a model without one just doesn't have it.
  useEffect(() => {
    if (!m || !featureOn("llm-and-publishing")) return;
    invoke<{ description: DescribedFields }>("publish_describe", { id: m.id })
      .then((d) => setDeclared(describedToRecord(d.description)))
      .catch(() => undefined);
  }, [m?.id]);
  useEffect(() => { first.current?.focus(); }, []);

  const chosen = useMemo(
    () => chooseRecord({ info: m?.info ?? "", name: m?.name ?? "", edited, declared, today: today() }),
    [m?.info, m?.name, edited, declared],
  );
  if (!m) return null;
  const r = chosen.record;
  const stop = problems(r);
  const missing = gaps(r);
  const dateAssumed = chosen.assumed.includes("date");
  const text = stop.length ? "" : render(format, r, { omitDate: dateAssumed });
  const set = (patch: Partial<CitationRecord>) => setEdited((e) => ({ ...e, ...patch }));
  const f = FORMATS.find((x) => x.format === format)!;
  const names = (xs: string[]) => xs.map((x) => FIELD_NAMES[x] ?? x).join(", ");

  const copy = async (): Promise<boolean> => {
    try { await navigator.clipboard.writeText(text); return true; } catch { return false; }
  };
  const exportIt = async (alsoSave: boolean) => {
    if (!text) return;
    setBusy(true);
    try {
      const copied = await copy();
      if (!alsoSave) { showToast(copied ? `Copied the ${f.label} citation` : "The clipboard wasn't available: use Save…"); return; }
      const out = await saveDialog({
        defaultPath: inModelFolder(m.path, fileName(format, r)),
        filters: [{ name: f.label, extensions: [f.ext] }],
      });
      if (typeof out !== "string") { if (copied) showToast(`Copied the ${f.label} citation (no file saved)`); return; }
      // `flow_export` writes the text it is given to the chosen path (its SVG branch is plain text).
      await invoke("flow_export", { path: out, svg: text });
      addActivity(`Exported the citation as ${out}`);
      showToast(`${copied ? "Copied and saved" : "Saved"} the ${f.label} citation: ${out.split(/[\\/]/).pop()}`);
      onClose();
    } catch (e) {
      showToast(`Can't export the citation: ${errorText(e)}`);
    } finally {
      setBusy(false);
    }
  };
  const intoInfo = () => {
    setInfo(replaceHowToCite(m.info, r));
    showToast($t("citationexport.the_how_to_cite_line_in"));
  };
  const row = (label: string, key: "title" | "year" | "version" | "url" | "doi" | "license" | "date", hint?: string) => (
    <label style="display: grid; grid-template-columns: 9rem 1fr; gap: 0.5rem; align-items: center">
      <span>{label}</span>
      <input type="text" value={String(r[key] ?? "")} placeholder={hint} onInput={(e) => set({ [key]: (e.target as HTMLInputElement).value })} />
    </label>
  );
  const why = (k: keyof CitationRecord) => chosen.from[k] && `${chosen.assumed.includes(k) ? "assumed: " : ""}${chosen.from[k]}`;

  return (
    <div class="overlay" onClick={onClose} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); onClose(); } }}>
      <div class="settings confirm" role="dialog" aria-modal="true" aria-labelledby="cite-h" style="max-width: 46rem; width: 94vw" onClick={(e) => e.stopPropagation()}>
        <header><h2 id="cite-h">Export this model's citation</h2></header>
        <div class="body" style="display: grid; gap: 0.6rem">
          <p class="muted" style="margin: 0">
            Read from the Info tab's How to cite line. Change what is wrong here; nothing in the model changes unless you choose "Write into Info".
          </p>
          <div role="radiogroup" aria-label="Format" style="display: flex; gap: 1rem; flex-wrap: wrap">
            {FORMATS.map((x) => (
              <label key={x.format} title={x.detail}>
                <input type="radio" name="cite-format" checked={format === x.format} onChange={() => setFormat(x.format)} /> {x.label}
              </label>
            ))}
          </div>
          <label style="display: grid; grid-template-columns: 9rem 1fr; gap: 0.5rem">
            <span>Authors<br /><small class="muted">one per line</small></span>
            <textarea ref={first} rows={Math.max(2, r.authors.length)} value={r.authors.join("\n")}
              onInput={(e) => set({ authors: (e.target as HTMLTextAreaElement).value.split("\n") })} />
          </label>
          {row("Title", "title")}
          {row("Year", "year")}
          {row("Version", "version", "1.0.0")}
          {row("Repository", "url", "https://github.com/well-noted/…")}
          {row("DOI", "doi", "optional")}
          {row("License", "license", "an SPDX id, such as GPL-3.0-or-later")}
          {row("Release date", "date", "YYYY-MM-DD")}
          <p class="muted" style="margin: 0; font-size: 0.85em">
            From: {(["authors", "title", "year", "version", "url", "license", "date"] as (keyof CitationRecord)[])
              .filter((k) => why(k)).map((k) => `${k} ${why(k)}`).join("; ")}.
          </p>
          {stop.length > 0 && <p role="alert" style="margin: 0">Still needed before it can be exported: {names(stop)}.</p>}
          {dateAssumed && format !== "cff" && <p class="muted" style="margin: 0">The release date is today's, assumed: {f.label} leaves it out. Type a date to include it.</p>}
          {stop.length === 0 && missing.length > 0 && <p style="margin: 0">Left out for now: {names(missing)}. A reference manager will show these as empty.</p>}
          <pre aria-label={`${f.label} preview`} tabIndex={0} style="margin: 0; max-height: 14rem; overflow: auto; white-space: pre-wrap; user-select: text">{text || "—"}</pre>
          <div class="actions" style="justify-content: flex-end; flex-wrap: wrap">
            <button class="btn" disabled={busy || !m.info.trim() || stop.length > 0} title="Make the Info tab's How to cite line say what is above" onClick={intoInfo}>Write into Info</button>
            <button class="btn" disabled={busy || !text} onClick={() => void exportIt(false)}>Copy</button>
            <button class="btn primary" disabled={busy || !text} onClick={() => void exportIt(true)}>Copy and save…</button>
            <button class="btn" onClick={onClose}>Close</button>
          </div>
        </div>
      </div>
    </div>
  );
}
