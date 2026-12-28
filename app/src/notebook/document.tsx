// Notebook documents (.ipynb), laid out and driven
// like Jupyter: code cells with syntax highlighting and an In [n] prompt, Markdown cells shown
// rendered until edited, outputs below each cell, and Jupyter's two modes. In command mode (a
// cell selected, Esc) Enter edits, A and B insert above and below, D D deletes and the arrow
// keys move; in either mode Shift+Enter runs and moves on, Ctrl+Enter runs in place and
// Alt+Enter runs and inserts a cell below. Logos starts the Python or R kernel itself; agents edit
// the same cells through the capability layer, and R is installed on request.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import { EditorState, Prec } from "@codemirror/state";
import { EditorView, keymap, drawSelection, highlightSpecialChars } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { HighlightStyle, StreamLanguage, syntaxHighlighting, bracketMatching, indentOnInput } from "@codemirror/language";
import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import { python } from "@codemirror/legacy-modes/mode/python";
import { r as rMode } from "@codemirror/legacy-modes/mode/r";
import { tags as t } from "@lezer/highlight";
import { Icon } from "../icons";
import { errorText } from "../ipc";
import { renderNotebookMarkdown } from "./math";
import { activeDoc, addActivity, dirty, docs, model, showToast } from "../state";
import { type AnalysisCatalogOutput, type AnalysisItem, addExperimentMetrics } from "../experiments/panel";
import { AnalysisPicker, type Picked, bindingSummary, loadCatalog, pendingAnalysis, titleOf } from "./analysis";
import { sameAnalysis } from "./analysisnames";
import { type RunProgress, insertIndex, progressText } from "./progress";
import { ExportButton, OddBar, OddCopyButton } from "./exportui";
import { isDraft, observationsIn, prosePrompt, undraft } from "./observations";
import { askAssistant } from "../assistant/panel";
import { aiOn } from "../settings/aisettings";
import { $t } from "../i18n";

/** The generated cells whose code the researcher has opened, per notebook: a
 *  generated cell's code is folded until asked for. Kept in this computer's settings. */
const SHOWN_KEY = (path: string) => `logos.notebook.shownCode:${path}`;
function readShown(path: string): Set<string> {
  try { return new Set(JSON.parse(localStorage.getItem(SHOWN_KEY(path)) ?? "[]") as string[]); } catch { return new Set(); }
}
function writeShown(path: string, shown: Set<string>) {
  try { localStorage.setItem(SHOWN_KEY(path), JSON.stringify([...shown])); } catch { /* not kept */ }
}

export interface CellOutput {
  kind: "stream" | "execute_result" | "display_data" | "error" | string;
  text?: string | null;
  pngBase64?: string | null;
  ename?: string | null;
  evalue?: string | null;
}

export interface NotebookCell {
  index: number;
  id?: string | null;
  cellType: "code" | "markdown" | string;
  source: string;
  executionCount?: number | null;
  outputs: CellOutput[];
  /** The analysis a Logos-made cell draws. */
  analysis?: AnalysisItem | null;
  /** The results folder a Logos-made data cell reads. */
  data?: string | null;
  /** The ODD element a cell of "ODD from the model" drafts. */
  odd?: string | null;
}

export interface NotebookView { path: string; kernel: "python" | "r" | string; cells: NotebookCell[] }

export interface NotebookState { view: NotebookView; canUndo: boolean; canRedo: boolean; undoActor?: string | null }

type NotebookOp =
  | { op: "addCell"; cellType: string; source: string; index?: number | null }
  | { op: "setCell"; index: number; source: string }
  | { op: "moveCell"; from: number; to: number }
  | { op: "deleteCell"; index: number }
  | { op: "setKernel"; kernel: string };

interface RStatus { installed: boolean; path?: string | null }

/** Python and R colors from the theme's syntax tokens, as Jupyter colors keywords, strings,
 * numbers, comments and built-ins. */
const cellHighlight = HighlightStyle.define([
  { tag: [t.keyword, t.controlKeyword, t.operatorKeyword, t.definitionKeyword, t.moduleKeyword], color: "var(--syn-keyword)", fontWeight: "600" },
  { tag: [t.string, t.special(t.string)], color: "var(--syn-string)" },
  { tag: [t.number, t.bool, t.null, t.atom], color: "var(--syn-number)" },
  { tag: [t.comment, t.lineComment, t.blockComment], color: "var(--syn-comment)", fontStyle: "italic" },
  { tag: [t.function(t.variableName), t.standard(t.variableName)], color: "var(--syn-command)" },
  { tag: [t.definition(t.variableName), t.function(t.definition(t.variableName))], color: "var(--syn-procedure)" },
  { tag: [t.propertyName, t.attributeName], color: "var(--syn-reporter)" },
  { tag: [t.meta, t.annotation], color: "var(--syn-variable)" },
  { tag: [t.operator, t.bracket, t.paren, t.squareBracket], color: "var(--syn-bracket)" },
]);

const cellTheme = EditorView.theme({
  "&": { color: "var(--code-text)", backgroundColor: "transparent", fontSize: "var(--code-font-size, 13px)" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--code-font)", lineHeight: "1.5" },
  ".cm-content": { padding: "8px 0", caretColor: "var(--code-text)" },
  ".cm-line": { padding: "0 10px" },
  ".cm-cursor": { borderLeftColor: "var(--code-text)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": { backgroundColor: "var(--selection) !important" },
  ".cm-matchingBracket": { backgroundColor: "color-mix(in srgb, var(--focus) 25%, transparent)", outline: "none" },
});

const LANG = { python: StreamLanguage.define(python), r: StreamLanguage.define(rMode) };

// ---- one cell ---------------------------------------------------------------------------------

interface CellHandlers {
  onSelect: () => void;
  onEditMode: (editing: boolean) => void;
  onDraft: (source: string) => void;
  onCommit: (source: string) => void;
  onRun: (then: "stay" | "next" | "insert") => void;
}

/** The cell's source in CodeMirror, with Jupyter's run keys; Esc leaves edit mode. */
function CellEditor({ cell, kernel, focus, handlers }: { cell: NotebookCell; kernel: string; focus: boolean; handlers: CellHandlers }) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const h = useRef(handlers);
  h.current = handlers;
  useEffect(() => {
    const run = (then: "stay" | "next" | "insert") => () => {
      h.current.onCommit(view.current!.state.doc.toString());
      h.current.onRun(then);
      return true;
    };
    const lang = cell.cellType === "code" ? [kernel === "r" ? LANG.r : LANG.python] : [];
    const v = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: cell.source,
        extensions: [
          Prec.highest(keymap.of([
            { key: "Shift-Enter", run: run("next") },
            { key: "Ctrl-Enter", mac: "Cmd-Enter", run: run("stay") },
            { key: "Alt-Enter", run: run("insert") },
            { key: "Escape", run: () => { h.current.onCommit(v.state.doc.toString()); h.current.onEditMode(false); return true; } },
          ])),
          history(), drawSelection(), highlightSpecialChars(), indentOnInput(), bracketMatching(), closeBrackets(),
          keymap.of([...closeBracketsKeymap, ...defaultKeymap, ...historyKeymap, indentWithTab]),
          ...lang, syntaxHighlighting(cellHighlight), cellTheme, EditorView.lineWrapping,
          EditorView.updateListener.of((u) => {
            if (u.docChanged) h.current.onDraft(u.state.doc.toString());
            if (u.focusChanged) {
              if (u.view.hasFocus) { h.current.onSelect(); h.current.onEditMode(true); }
              else h.current.onCommit(u.state.doc.toString());
            }
          }),
        ],
      }),
    });
    view.current = v;
    return () => { v.destroy(); view.current = null; };
  }, [cell.cellType, kernel]);
  // Edits from elsewhere (an agent, undo) replace the text while the user isn't typing in it.
  useEffect(() => {
    const v = view.current;
    if (v && !v.hasFocus && v.state.doc.toString() !== cell.source) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: cell.source } });
    }
  }, [cell.source]);
  useEffect(() => { if (focus && view.current && !view.current.hasFocus) view.current.focus(); }, [focus]);
  return <div class="nb-editor" ref={host} aria-label={`Source of cell ${cell.index + 1}`} />;
}

function Outputs({ cell }: { cell: NotebookCell }) {
  if (cell.outputs.length === 0) return null;
  const isResult = (o: CellOutput) => o.kind === "execute_result";
  return (
    <div class="nb-outputs" role="region" aria-label={`Outputs of cell ${cell.index + 1}`}>
      {cell.outputs.map((o) => (
        <div class="nb-out-row">
          <div class="nb-prompt nb-prompt-out">{isResult(o) && cell.executionCount != null ? `[${cell.executionCount}]:` : ""}</div>
          {o.kind === "error" ? (
            <div class="nb-out nb-error" role="alert">
              <div class="nb-error-head">{o.ename}: {o.evalue}</div>
              {o.text && <pre>{o.text}</pre>}
            </div>
          ) : o.pngBase64 ? (
            <div class="nb-out nb-image"><img src={`data:image/png;base64,${o.pngBase64}`} alt={`Plot from cell ${cell.index + 1}`} /></div>
          ) : (
            <pre class={`nb-out nb-text${o.kind === "stream" ? "" : " nb-result"}`}>{(o.text ?? "").replace(/\n$/, "")}</pre>
          )}
        </div>
      ))}
    </div>
  );
}

function Cell({ cell, kernel, selected, editing, running, waiting, elapsed, folded, total, busy, handlers, onMove, onDelete, catalog, onChangeAnalysis, onToggleCode, onCheckOdd, onProse }: {
  cell: NotebookCell; kernel: string; selected: boolean; editing: boolean; running: boolean; waiting: boolean; elapsed: number;
  folded: boolean | null; total: number; busy: boolean;
  handlers: CellHandlers; onMove: (to: number) => void; onDelete: () => void;
  catalog: AnalysisCatalogOutput | null; onChangeAnalysis: () => void; onToggleCode: () => void; onCheckOdd: () => void;
  /** Asks the assistant to write the cell's observations as prose, when it printed some. */
  onProse: (() => void) | null;
}) {
  const md = cell.cellType === "markdown";
  const showRendered = md && !editing && cell.source.trim() !== "";
  // A generated cell (`folded` not null) shows its code only when asked, or while it's edited.
  const hidden = folded === true && !(selected && editing);
  const toggle = folded !== null && (
    <button class="link-btn" aria-expanded={!folded} onClick={(e) => { e.stopPropagation(); onToggleCode(); }}>
      {folded ? "Show code" : "Hide code"}
    </button>
  );
  return (
    <div class={`nb-cell${selected ? " selected" : ""}${selected && editing ? " editing" : ""}${md ? " nb-md" : " nb-code"}${running ? " running" : ""}${md && isDraft(cell.source) ? " nb-draft" : ""}`}
      role="group" aria-label={`Cell ${cell.index + 1}, ${md ? "Markdown" : "code"}`} aria-busy={running || undefined}
      onMouseDown={() => handlers.onSelect()}>
      <div class="nb-cell-bar" aria-hidden="true" />
      <div class="nb-cell-body">
        {md && isDraft(cell.source) && <div class="nb-draft-badge" title="Written by the assistant; it stops being a draft when you edit it">{$t("notebooks.draft")}</div>}
        {cell.analysis && (
          <div class="nb-analysis">
            <span class="nb-analysis-title">{titleOf(catalog, cell.analysis.kind)}</span>
            <span class="nb-analysis-binds mono" title={bindingSummary(cell.analysis)}>{bindingSummary(cell.analysis)}</span>
            <button class="link-btn" disabled={busy} onClick={(e) => { e.stopPropagation(); onChangeAnalysis(); }}>{$t("notebooks.change")}</button>
            {!hidden && toggle}
          </div>
        )}
        {cell.data && (
          <div class="nb-analysis">
            <span class="nb-analysis-title">{$t("notebooks.data")}</span>
            <span class="nb-analysis-binds mono" title={cell.data}>{$t("notebooks.loads_the_results_in_data", { data: cell.data })}</span>
            {!cell.analysis && !hidden && toggle}
          </div>
        )}
        {cell.odd && <OddBar source={cell.source} busy={busy} onCheck={onCheckOdd} />}
        <div class="nb-in-row">
          <div class="nb-prompt nb-prompt-in">
            {md ? "" : running ? (
              <>
                <span class="nb-spinner" role="img" aria-label={$t("notebooks.running")} />
                {elapsed >= 3 && <span class="nb-elapsed">{elapsed} s</span>}
              </>
            ) : waiting ? (
              <>[ ]:<span class="nb-waiting">{$t("notebooks.waiting")}</span></>
            ) : `[${cell.executionCount ?? " "}]:`}
            {!md && !running && (
              <button class="nb-run" title={$t("notebooks.run_this_cell_shift_enter")} aria-label={`Run cell ${cell.index + 1}`} disabled={busy}
                onClick={(e) => { e.stopPropagation(); handlers.onRun("stay"); }}>
                <Icon name="play" />
              </button>
            )}
          </div>
          {showRendered ? (
            <div class="nb-markdown" onDblClick={() => handlers.onEditMode(true)}
              dangerouslySetInnerHTML={{ __html: renderNotebookMarkdown(cell.source) }} />
          ) : hidden ? (
            <div class="nb-folded" onDblClick={() => onToggleCode()}>
              <span>Code made by Logos, {cell.source.split("\n").length} lines</span>
              {toggle}
            </div>
          ) : (
            <div class={`nb-input${md ? " nb-input-md" : ""}`}>
              <CellEditor cell={cell} kernel={kernel} focus={selected && editing} handlers={handlers} />
            </div>
          )}
        </div>
        {!md && <Outputs cell={cell} />}
        {onProse && (
          <div class="nb-observe">
            <button class="link-btn" disabled={busy} onClick={(e) => { e.stopPropagation(); onProse(); }}>{$t("notebooks.write_these_observations_as_prose")}</button>
            <span class="muted small">{$t("notebooks.the_assistant_adds_a_markdown_cell")}</span>
          </div>
        )}
      </div>
      <div class="nb-cell-tools" role="toolbar" aria-label={`Cell ${cell.index + 1} actions`}>
        <button class="icon-btn" title={$t("notebooks.move_up")} aria-label={`Move cell ${cell.index + 1} up`} disabled={busy || cell.index === 0} onClick={() => onMove(cell.index - 1)}><Icon name="arrowUp" /></button>
        <button class="icon-btn" title={$t("notebooks.move_down")} aria-label={`Move cell ${cell.index + 1} down`} disabled={busy || cell.index >= total - 1} onClick={() => onMove(cell.index + 1)}><Icon name="arrowDown" /></button>
        <button class="icon-btn" title={$t("notebooks.delete_cell_d_d")} aria-label={`Delete cell ${cell.index + 1}`} disabled={busy} onClick={onDelete}><Icon name="trash" /></button>
      </div>
    </div>
  );
}

// ---- the notebook -----------------------------------------------------------------------------

export function NotebookDoc({ path }: { path: string }) {
  const m = model.value;
  const [st, setSt] = useState<NotebookState | null>(null);
  const [busy, setBusy] = useState(false);
  /** The cell running, its place in Run all and whether its kernel is starting. */
  const [progress, setProgress] = useState<RunProgress | null>(null);
  /** The code cells Run all still has to run. */
  const [queued, setQueued] = useState<Set<number>>(new Set());
  const [, setTick] = useState(0);
  const stopping = useRef(false);
  const [selected, setSelected] = useState(0);
  /** Whether the researcher chose a cell, so an analysis goes below it rather than at the end. */
  const [chosen, setChosen] = useState(false);
  const [shown, setShown] = useState<Set<string>>(() => readShown(path));
  const [editing, setEditing] = useState(false);
  const [rStatus, setRStatus] = useState<RStatus | null>(null);
  const [installingR, setInstallingR] = useState(false);
  const [catalog, setCatalog] = useState<AnalysisCatalogOutput | null>(null);
  /** The analysis picker: closed, adding, or changing the analysis in a cell. */
  const [picker, setPicker] = useState<null | { index: number | null; item?: AnalysisItem; start?: string }>(null);
  // An extension's command opens the picker of the notebook on show on its template.
  const pending = pendingAnalysis.value;
  useEffect(() => {
    if (!pending) return;
    const d = docs.value.find((x) => x.id === activeDoc.value);
    if (d?.kind !== "notebook" || d.path !== path) return;
    pendingAnalysis.value = null;
    setPicker({ index: null, start: pending });
  }, [pending]);
  const page = useRef<HTMLDivElement>(null);
  const drafts = useRef<Map<number, string>>(new Map());
  const lastD = useRef(0);

  /** Marks the ODD cells the model changed under; `record` keeps their checked text. */
  const refreshOdd = async (record: boolean): Promise<NotebookState | null> => {
    if (!m) return null;
    try {
      const next = await invoke<NotebookState>("notebook_odd_refresh", { id: m.id, path, record });
      setSt(next);
      return next;
    } catch (e) { showToast(errorText(e)); return null; }
  };
  const load = () => {
    if (!m) return;
    invoke<NotebookState>("notebook_open", { id: m.id, path }).then(async (next) => {
      setSt(next);
      if (next.view.cells.some((c) => c.odd)) await refreshOdd(false);
    }).catch((e) => showToast(errorText(e)));
  };
  useEffect(load, [m?.id, path]);
  // A saved model may have changed what the ODD was drafted from.
  const hasOdd = !!st?.view.cells.some((c) => c.odd);
  const unsaved = dirty.value;
  useEffect(() => { if (hasOdd && !unsaved) void refreshOdd(false); }, [unsaved]);
  useEffect(() => {
    invoke<RStatus>("notebook_r_status").then(setRStatus).catch(() => {});
    loadCatalog().then(setCatalog).catch(() => {});
    const unlisten = listen<{ path: string; actor: string; summary: string; state: NotebookState }>("notebook-edited", (ev) => {
      if (ev.payload.path === path) {
        setSt(ev.payload.state);
        if (ev.payload.actor !== "user") addActivity(ev.payload.summary, ev.payload.actor);
      }
    });
    return () => { void unlisten.then((f) => f()); };
  }, [path]);
  // Command mode keeps the keyboard on the notebook.
  useEffect(() => { if (!editing) page.current?.focus({ preventScroll: true }); }, [editing, selected]);
  useEffect(() => {
    page.current?.querySelector(".nb-cell.selected")?.scrollIntoView({ block: "nearest" });
  }, [selected]);
  // The seconds a running cell has taken, counted once a second.
  useEffect(() => {
    if (!progress) return;
    const t = setInterval(() => setTick((n) => n + 1), 1000);
    return () => clearInterval(t);
  }, [progress !== null]);
  useEffect(() => { setShown(readShown(path)); }, [path]);

  if (!m) return null;
  if (!st) return <div class="doc-page"><p class="muted">{$t("notebooks.opening_path", { path: path })}</p></div>;
  const v = st.view;
  const count = v.cells.length;

  const edit = async (op: NotebookOp, what: string): Promise<NotebookState | null> => {
    try {
      const next = await invoke<NotebookState>("notebook_edit", { id: m.id, path, op });
      setSt(next);
      addActivity(what);
      return next;
    } catch (e) { showToast(errorText(e)); return null; }
  };

  /** For a cell whose output lists observations: asks the assistant to write them as prose. */
  const proseFor = (c: NotebookCell) => {
    if (!aiOn()) return null;
    const sentences = c.cellType === "code" ? observationsIn(c.outputs.map((o) => (o.kind === "stream" ? o.text : null))) : null;
    if (!sentences) return null;
    const title = c.analysis ? titleOf(catalog, c.analysis.kind) : `cell ${c.index + 1}`;
    return () => askAssistant(m.id, prosePrompt(path, c.index, title, sentences));
  };

  /** Saves a cell's text if it changed. */
  const commit = async (index: number, source: string) => {
    drafts.current.delete(index);
    const cell = st.view.cells[index];
    // An assistant's draft loses its draft line once the researcher changes it.
    if (cell && cell.source !== source) await edit({ op: "setCell", index, source: undraft(cell.source, source) }, `Edited cell ${index + 1} of ${path}`);
  };
  const flushDrafts = async () => {
    for (const [i, s] of [...drafts.current]) await commit(i, s);
  };

  const checkOdd = async (index: number) => {
    await flushDrafts();
    try {
      const r = await invoke<{ state: NotebookState; checked: boolean }>("notebook_odd_check", { id: m.id, path, index });
      setSt(r.state);
      if (r.checked) addActivity(`Marked cell ${index + 1} of ${path} checked`);
      else showToast("The model changed, so this element was not marked checked. Read it again, then mark it.");
    } catch (e) { showToast(errorText(e)); }
  };

  const insert = async (at: number, cellType: "code" | "markdown" = "code") => {
    await flushDrafts();
    const next = await edit({ op: "addCell", cellType, source: "", index: at }, "Added a " + cellType + " cell to " + path);
    if (next) { setSelected(at); setEditing(true); }
  };

  /** Adds the picked analysis below the selected cell, or makes a cell's analysis again. */
  const applyPicked = async (p: Picked) => {
    await flushDrafts();
    if (p.missing.length > 0) await addExperimentMetrics(p.experiment, p.missing);
    const title = titleOf(catalog, p.item.kind);
    if (picker?.index != null) {
      setSt(await invoke<NotebookState>("notebook_update_analysis", {
        id: m.id, path, index: picker.index, item: p.item, experiment: p.experiment,
      }));
      addActivity(`Changed ${title} in ${path}`);
    } else {
      const at = insertIndex(count, selected, chosen, v.cells.findIndex((c) => !!c.data));
      const before = count;
      const next = await invoke<NotebookState>("notebook_insert_analysis", {
        id: m.id, path, item: p.item, index: at, experiment: p.experiment, resultsDir: p.resultsDir,
      });
      setSt(next);
      // Select the analysis cell itself: the last one added.
      setSelected(at + (next.view.cells.length - before) - 1);
      addActivity(`Added ${title} to ${path}`);
    }
    setPicker(null);
    setEditing(false);
  };

  /** Runs one code cell, saying whether its kernel has to start first. */
  const runOne = async (index: number, step?: number, of?: number): Promise<NotebookState> => {
    const starting = !(await invoke<boolean>("notebook_kernel_running", { id: m.id, path }).catch(() => true));
    setProgress({ index, step, of, starting, since: Date.now() });
    const next = await invoke<NotebookState>("notebook_run", { id: m.id, path, index });
    setSt(next);
    return next;
  };
  /** After a run that failed: a stop the researcher asked for says so plainly. */
  const runFailed = (e: unknown) => {
    if (stopping.current) showToast($t("notebooks.stopped_the_kernel_was_restarted_so"));
    else showToast(errorText(e));
  };

  const runCell = async (index: number, then: "stay" | "next" | "insert") => {
    const cell = st.view.cells[index];
    if (!cell) return;
    await flushDrafts();
    if (cell.cellType === "code") {
      setBusy(true); stopping.current = false;
      try {
        await runOne(index);
        addActivity(`Ran cell ${index + 1} of ${path}`);
      } catch (e) { runFailed(e); }
      setBusy(false); setProgress(null);
    }
    // Markdown cells "run" by being shown rendered.
    if (then === "stay") { setEditing(false); return; }
    if (then === "insert" || index + 1 >= count) { await insert(index + 1); return; }
    setSelected(index + 1);
    setEditing(false);
  };

  /** Runs every code cell from the top in a new kernel, as Jupyter's Run all does, one cell at a
   *  time so the notebook can say which cell is running and stop between cells. */
  const runAll = async () => {
    await flushDrafts();
    const code = st.view.cells.filter((c) => c.cellType === "code").map((c) => c.index);
    setBusy(true); stopping.current = false; setQueued(new Set(code));
    try {
      await invoke("notebook_restart", { id: m.id, path });
      let failed: number | null = null;
      for (const [k, index] of code.entries()) {
        if (stopping.current) break;
        const next = await runOne(index, k + 1, code.length);
        setQueued((q) => { const n = new Set(q); n.delete(index); return n; });
        // As in Jupyter, a cell that ends in an error stops Run all, since the cells after it
        // usually need what it would have made.
        if (next.view.cells[index]?.outputs.some((o) => o.kind === "error")) { failed = index; break; }
      }
      if (failed !== null) {
        choose(failed);
        showToast(`Stopped at cell ${failed + 1}, which ended in an error. The cells after it didn't run.`);
      } else if (!stopping.current) addActivity(`Ran all cells of ${path}`);
    } catch (e) { runFailed(e); }
    setBusy(false); setProgress(null); setQueued(new Set());
  };

  /** Stops a run: the kernel is restarted, which ends the running cell. */
  const stop = async () => {
    stopping.current = true;
    try { await invoke("notebook_restart", { id: m.id, path }); } catch (e) { showToast(errorText(e)); }
  };

  const toggleCode = (c: NotebookCell) => {
    const key = c.id ?? String(c.index);
    const next = new Set(shown);
    if (next.has(key)) next.delete(key); else next.add(key);
    setShown(next);
    writeShown(path, next);
  };
  const choose = (index: number) => { setSelected(index); setChosen(true); };
  /** Where the same analysis already is in this notebook, for the picker. */
  const findExisting = (item: AnalysisItem) => {
    const c = v.cells.find((x) => x.analysis && sameAnalysis(x.analysis, item));
    return c ? { where: `cell ${c.index + 1}`, go: () => { setPicker(null); setEditing(false); choose(c.index); } } : null;
  };

  const remove = async (index: number) => {
    await flushDrafts();
    await edit({ op: "deleteCell", index }, `Deleted cell ${index + 1} from ${path}`);
    setSelected(Math.max(0, Math.min(index, count - 2)));
    setEditing(false);
  };

  const restart = async () => {
    try { await invoke("notebook_restart", { id: m.id, path }); showToast($t("notebooks.kernel_restarted")); } catch (e) { showToast(errorText(e)); }
  };
  const undo = async (redo: boolean) => {
    try { setSt(await invoke<NotebookState>("notebook_undo", { id: m.id, path, redo })); } catch (e) { showToast(errorText(e)); }
  };
  const changeKernel = async (kernel: string) => {
    if (kernel === "r" && rStatus && !rStatus.installed) {
      const ok = await ask(
        "R is not installed on this computer. Would you like Logos to install R and its Jupyter kernel (IRkernel) now?",
        { title: "Install R and IRkernel?", kind: "info", okLabel: "Install R", cancelLabel: "Not now" },
      );
      if (ok) {
        setInstallingR(true);
        try { showToast(await invoke<string>("notebook_install_r")); setRStatus(await invoke<RStatus>("notebook_r_status")); }
        catch (e) { showToast(errorText(e)); }
        setInstallingR(false);
      }
    }
    await edit({ op: "setKernel", kernel }, `Switched ${path} kernel to ${kernel}`);
  };

  /** Jupyter's command-mode keys. */
  const onKey = (e: KeyboardEvent) => {
    // With the analysis picker open, typing belongs to it: "a" and "b" here insert cells.
    if (editing || picker || e.target !== page.current) return;
    const k = e.key;
    if (busy && k !== "ArrowDown" && k !== "ArrowUp" && k !== "j" && k !== "k") return;
    if (k === "Enter" && e.shiftKey) { e.preventDefault(); void runCell(selected, "next"); }
    else if (k === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void runCell(selected, "stay"); }
    else if (k === "Enter" && e.altKey) { e.preventDefault(); void runCell(selected, "insert"); }
    else if (k === "Enter") { e.preventDefault(); setChosen(true); setEditing(true); }
    else if (k === "ArrowDown" || k === "j") { e.preventDefault(); choose(Math.min(count - 1, selected + 1)); }
    else if (k === "ArrowUp" || k === "k") { e.preventDefault(); choose(Math.max(0, selected - 1)); }
    else if (k === "a") { e.preventDefault(); void insert(selected); }
    else if (k === "t") { e.preventDefault(); setPicker({ index: null }); }
    else if (k === "b") { e.preventDefault(); void insert(selected + 1); }
    else if (k === "d") {
      e.preventDefault();
      const now = Date.now();
      if (now - lastD.current < 600) { lastD.current = 0; void remove(selected); } else lastD.current = now;
    }
  };

  const kernelLabel = v.kernel === "r" ? "R" : "Python 3";
  return (
    <div class="doc-page notebook-editor" tabIndex={-1} ref={page} onKeyDown={(e) => onKey(e as unknown as KeyboardEvent)}>
      <div class="nb-toolbar" role="toolbar" aria-label={$t("notebooks.notebook")}>
        <span class="nb-name"><Icon name="file" /> {v.path}</span>
        <span class="nb-toolbar-group">
          <button class="icon-btn" title={$t("notebooks.insert_a_code_cell_below_b")} aria-label={$t("notebooks.insert_a_code_cell_below")} disabled={busy} onClick={() => void insert(Math.min(count, selected + 1))}><Icon name="add" /></button>
          <button class="btn small" title={$t("notebooks.insert_a_markdown_cell_below")} disabled={busy} onClick={() => void insert(Math.min(count, selected + 1), "markdown")}>{$t("notebooks.markdown")}</button>
          <button class="btn small" title={$t("notebooks.add_an_analysis_of_an_experiment")} disabled={busy} onClick={() => setPicker({ index: null })}><Icon name="results" /> {$t("notebooks.analysis")}</button>
        </span>
        <span class="nb-toolbar-group">
          <button class="icon-btn" title={$t("notebooks.run_the_selected_cell_and_move")} aria-label={$t("notebooks.run_the_selected_cell")} disabled={busy || count === 0} onClick={() => void runCell(selected, "next")}><Icon name="play" /></button>
          <button class="btn small" title={$t("notebooks.run_every_cell_from_the_top")} disabled={busy || count === 0} onClick={() => void runAll()}>{$t("notebooks.run_all")}</button>
          {busy
            ? <button class="btn small" title={$t("notebooks.stop_the_running_cell_restarts_the")} onClick={() => void stop()}>{$t("notebooks.stop")}</button>
            : <button class="icon-btn" title={$t("notebooks.restart_the_kernel")} aria-label={$t("notebooks.restart_the_kernel")} onClick={() => void restart()}><Icon name="refresh" /></button>}
        </span>
        <span class="nb-toolbar-group">
          <button class="icon-btn" aria-label={$t("notebooks.undo")} title={st.undoActor ? `Undo (${st.undoActor})` : "Undo"} disabled={!st.canUndo || busy} onClick={() => void undo(false)}><Icon name="discard" /></button>
          <button class="icon-btn nb-redo" aria-label={$t("notebooks.redo")} title={$t("notebooks.redo")} disabled={!st.canRedo || busy} onClick={() => void undo(true)}><Icon name="discard" /></button>
        </span>
        <span class="nb-toolbar-group">
          <ExportButton path={path} cells={v.cells} busy={busy} titleOf={(kind) => titleOf(catalog, kind)} />
          <OddCopyButton cells={v.cells} busy={busy}
            refresh={async (record) => { await flushDrafts(); return (await refreshOdd(record))?.view.cells ?? null; }} />
        </span>
        <span class="grow" />
        <label class="nb-kernel" title="The kernel runs the code cells; Logos starts and manages it.">
          <span class={`nb-kernel-dot${busy ? " busy" : ""}`} aria-hidden="true" />
          <span class="sr-only">{$t("notebooks.kernel")}</span>
          <select value={v.kernel} disabled={busy || installingR} onChange={(e) => void changeKernel((e.target as HTMLSelectElement).value)}>
            <option value="python">{$t("notebooks.python_3")}</option>
            <option value="r">R</option>
          </select>
          <span class={`nb-kernel-state${busy ? " busy" : ""}`} role="status">{busy ? (progress ? progressText(progress, v.kernel === "r" ? "r" : "python") : "Busy") : "Idle"}</span>
        </label>
      </div>
      {v.kernel === "r" && rStatus && !rStatus.installed && (
        <div class="nb-banner" role="alert">
          <span>{$t("notebooks.r_isn_t_installed_on_this")}</span>
          <button class="btn primary small" disabled={installingR} onClick={() => void changeKernel("r")}>
            {installingR ? "Installing R and IRkernel…" : "Install R and IRkernel…"}
          </button>
        </div>
      )}
      {picker && (
        <AnalysisPicker mode="notebook" initial={picker.item ? { item: picker.item } : undefined} startKind={picker.start}
          findExisting={findExisting}
          placement={chosen && count > 0 ? `The cells go below cell ${selected + 1}.` : "The cells go at the end of the notebook."}
          onPick={applyPicked} onClose={() => { setPicker(null); page.current?.focus(); }} />
      )}
      <div class="nb-cells">
        {count === 0 && (
          <div class="nb-empty">
            <p>{$t("notebooks.this_notebook_has_no_cells")}</p>
            <button class="btn small primary" onClick={() => void insert(0)}><Icon name="add" /> {$t("notebooks.code_cell")}</button>
            <button class="btn small" onClick={() => void insert(0, "markdown")}><Icon name="add" /> {$t("notebooks.markdown_cell")}</button>
            <button class="btn small" onClick={() => setPicker({ index: null })}><Icon name="results" /> {$t("notebooks.analysis_of_results")}</button>
          </div>
        )}
        {v.cells.map((c) => (
          <Cell
            key={c.id ?? c.index}
            cell={c}
            kernel={v.kernel}
            selected={selected === c.index}
            editing={editing && selected === c.index}
            running={busy && progress?.index === c.index}
            waiting={queued.has(c.index) && progress?.index !== c.index}
            elapsed={progress ? Math.floor((Date.now() - progress.since) / 1000) : 0}
            folded={c.analysis || c.data ? !shown.has(c.id ?? String(c.index)) : null}
            onToggleCode={() => toggleCode(c)}
            total={count}
            busy={busy}
            handlers={{
              onSelect: () => { if (selected !== c.index || !chosen) { choose(c.index); setEditing(false); } },
              onEditMode: (on) => { choose(c.index); setEditing(on); },
              onDraft: (s) => { drafts.current.set(c.index, s); },
              onCommit: (s) => void commit(c.index, s),
              onRun: (then) => void runCell(c.index, then),
            }}
            onMove={(to) => { void flushDrafts().then(() => edit({ op: "moveCell", from: c.index, to }, `Moved a cell in ${path}`)); setSelected(to); }}
            onDelete={() => void remove(c.index)}
            catalog={catalog}
            onChangeAnalysis={() => setPicker({ index: c.index, item: c.analysis ?? undefined })}
            onCheckOdd={() => void checkOdd(c.index)}
            onProse={proseFor(c)}
          />
        ))}
        {count > 0 && (
          <div class="nb-add-row">
            <button class="btn small" onClick={() => void insert(count)}><Icon name="add" /> {$t("notebooks.code")}</button>
            <button class="btn small" onClick={() => void insert(count, "markdown")}><Icon name="add" /> {$t("notebooks.markdown")}</button>
          </div>
        )}
      </div>
      <p class="nb-foot muted small">
        {kernelLabel} kernel · a standard <span class="mono">{$t("notebooks.ipynb")}</span> file in the project folder that also opens in JupyterLab and VS Code ·
        Shift+Enter runs a cell · Esc, then A or B, inserts a cell · T adds an analysis · D D deletes it
      </p>
    </div>
  );
}
