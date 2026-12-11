import { invoke } from "@tauri-apps/api/core";
import { confirmDialog } from "../../shell/dialog";
import { errorText } from "../../ipc";
import { history, showToast } from "../../state";
import { undoInterface } from "../../interface/editor";
import { type AddRequest, unplan } from "../plan";
import {
  type ConceptKind, type Rect, conceptKindOf, isBranch, isConcept, nextConceptId, nextOutcomeLabel, nextPlace, shapeHeight, shapeOf,
  storedAs,
} from "../shapes";
import { type ConceptEdit, type QuickAddRequest, chartStep, pushChartStep, editChart, undoChart, userChart } from "../concept";
import { onChart } from "../charts";
import { keepInView } from "../view";
import { $t } from "../../i18n";
import { type Block, type BlockChange, snap } from "../types";
import { modelChangedAt } from "./diagram";
import { type S4 } from "./context";

/** Everything that changes the chart or the model from the canvas: saving moves, editing the concept chart, adding and removing blocks, Undo and Redo. */
export function useChartEdits(c: Pick<S4,
  "load" | "d" | "setViewChoice" | "selected" | "picked" | "setPicked" | "selEdge" | "setSelEdge" | "select" | "selectBranch" |
  "setAdding" | "setRemoving" | "setQuick" | "setNoteEdit" | "setLastKind" | "lastProcess" | "setLastProcess" | "setConnecting" | "zoom" |
  "pan" | "host" | "fitted" | "middle" | "chart" | "byId" | "top" | "pos" | "isFlowStep" | "rect" | "m">) {
  const {
    load, d, setViewChoice, selected, picked, setPicked, selEdge, setSelEdge, select, selectBranch, setAdding, setRemoving, setQuick,
    setNoteEdit, setLastKind, lastProcess, setLastProcess, setConnecting, zoom, pan, host, fitted, middle, chart, byId, top, pos,
    isFlowStep, rect, m
  } = c;
  const save = async (changes: BlockChange[]) => {
    if (!m) return;
    try {
      await invoke("flow_change", { ...onChart(m.id), changes });
      await load();
    } catch (e) {
      showToast(errorText(e));
    }
  };

  /** Moves or hides blocks as one step of the chart's Undo: an empty chart edit gives the file
   * as it was. `edits` are chart edits made in the same step. */
  const changeBlocks = async (changes: BlockChange[], edits: ConceptEdit[] = []) => {
    if (!m) return;
    let before: string | null = null;
    const at = onChart(m.id);
    try { before = await invoke<string>("flow_concept", { ...at, edits }); } catch (e) { if (edits.length) { showToast(errorText(e)); return; } }
    try {
      if (changes.length) await invoke("flow_change", { ...at, changes });
      if (before) pushChartStep(m.id, before, at.chart);
      await load();
    } catch (e) {
      showToast(errorText(e));
    }
  };

  /** After the chart picker switched or changed charts: nothing stays picked, and the chart
   * read is fitted to the canvas. */
  const switchedChart = () => {
    select(null);
    setPicked([]);
    setNoteEdit(null);
    setConnecting(null);
    fitted.current = false;
    void load();
  };

  const resetLayout = async () => {
    if (!m) return;
    try {
      await invoke("flow_reset_layout", onChart(m.id));
      await load();
      fitted.current = false;
    } catch (e) {
      showToast(errorText(e));
    }
  };
  const forgetMissing = async () => {
    if (!m) return;
    try { await invoke("flow_forget_missing", onChart(m.id)); await load(); } catch (e) { showToast(errorText(e)); }
  };

  /** Edits the concept chart; the first edit of a chart gives it the user's default settings. */
  const edit = async (edits: ConceptEdit[]): Promise<boolean> => {
    if (!m) return false;
    const all: ConceptEdit[] = !d?.chart && !edits.some((e) => e.op === "chart") ? [{ op: "chart", settings: userChart() }, ...edits] : edits;
    const ok = await editChart(m.id, all);
    if (ok) await load();
    return ok;
  };

  /** Opens the box that adds a block at `at`. The canvas never moves for it: a place out of view
   * is moved into view instead (`keepInView`), so blocks already placed stay where they are on
   * the screen and a click that follows lands where the user points. */
  const openQuick = (at: { x: number; y: number }, kind?: ConceptKind, from?: string, outcome?: boolean) => {
    const el = host.current;
    if (el) {
      const kept = keepInView(at, { panX: pan.x, panY: pan.y, zoom, width: el.clientWidth, height: el.clientHeight });
      at = { x: snap(kept.x), y: snap(kept.y) };
    }
    setQuick({ at, kind, from, outcome, left: pan.x + at.x * zoom, top: pan.y + at.y * zoom });
  };

  /** Adds a step that is another outcome of a decision: beside its other branches, one step
   * on, named in the box; then the outcome's label is selected to type. */
  const addOutcome = (id: string) => {
    const b = byId.get(id);
    if (!b || !d) return;
    const p = pos(b);
    const ends = d.edges.filter((e) => e.from === id && isBranch(e.kind)).map((e) => rect(e.to)).filter((r): r is Rect => !!r);
    const at = chart.direction === "down"
      ? { x: Math.max(p.x, ...ends.map((r) => r.x + r.w + 60)), y: p.y + b.height + 60 }
      : { x: p.x + b.width + 60, y: Math.max(p.y, ...ends.map((r) => r.y + r.h + 40)) };
    openQuick({ x: snap(at.x), y: snap(at.y) }, lastProcess, id, true);
  };

  const addConcept = async (kind: ConceptKind, name: string, req: QuickAddRequest) => {
    setQuick(null);
    if (!d) return;
    const id = nextConceptId(d.blocks.map((b) => b.id));
    const s = storedAs(kind);
    const edits: ConceptEdit[] = [{ op: "add", block: { id, kind: s.kind, role: s.role, name, x: req.at.x, y: req.at.y } }];
    const from = req.from ? byId.get(req.from) : undefined;
    const joined = !!from && kind !== "note" && conceptKindOf(from) !== "note";
    if (joined && req.outcome) {
      const labels = d.edges.filter((e) => e.from === from.id && isBranch(e.kind)).map((e) => e.kind === "outcome" ? e.label ?? "" : e.kind);
      edits.push({ op: "addOutcome", from: from.id, to: id, label: nextOutcomeLabel(labels) });
    } else if (joined) edits.push({ op: "connect", from: from.id, to: id });
    setLastKind(kind);
    if (kind === "natural" || kind === "social") setLastProcess(kind);
    const branch = joined && from.kind === "decision" && kind !== "agent" && kind !== "state";
    if (await edit(edits)) { if (branch) selectBranch(from.id, id); else select(id); }
    host.current?.focus();
  };

  /** Enter on a block: the next block in the sequence, below it (or to its right). After a
   * decision or an agent type it is a process, after the others the same kind again. */
  const addNext = (b: Block, k: ConceptKind) => {
    const kind: ConceptKind = k === "decision" || k === "agent" ? lastProcess : k;
    const others = top.filter((o) => o.id !== b.id).map((o) => ({ ...pos(o), w: o.width, h: o.height }));
    const at = nextPlace({ ...pos(b), w: b.width, h: b.height }, shapeHeight(shapeOf(chart, kind)), chart.direction, others);
    openQuick(at, kind, b.id);
  };

  const removeSelected = async () => {
    if (!m || !d) return;
    // Several picked: one question, then the chart's items go and the code's are hidden, as one
    // step of Undo.
    if (picked.length > 1) {
      const items = picked.map((id) => byId.get(id)).filter((b): b is Block => !!b);
      const chartIds = items.filter((b) => isConcept(b.id)).map((b) => b.id);
      const code = items.filter((b) => !isConcept(b.id));
      const r = await confirmDialog({
        title: `Remove ${items.length} items?`,
        message: `${chartIds.length ? `${chartIds.length} of the chart's blocks and notes are removed.` : ""}${code.length ? ` ${code.length} blocks of the code are hidden from the diagram; the code doesn't change.` : ""} Undo takes it back.`.trim(),
        okLabel: "Remove",
      });
      if (!r.ok) return;
      await changeBlocks(code.map((b) => ({ id: b.id, hidden: true })), chartIds.length ? [{ op: "remove", ids: chartIds }] : []);
      setPicked([]);
      select(null);
      host.current?.focus();
      return;
    }
    if (selEdge) {
      if (await edit([{ op: "disconnect", from: selEdge.from, to: selEdge.to }])) setSelEdge(null);
      return;
    }
    const b = selected ? byId.get(selected) : undefined;
    if (!b) return;
    // A block with code asks first: hide it or remove its code too. A concept block built into code asks the same.
    if (conceptKindOf(b) && b.code && byId.has(b.code)) { setRemoving({ id: b.id, name: b.name, code: b.code, concept: true }); return; }
    if (conceptKindOf(b)) { if (await edit([{ op: "remove", ids: [b.id] }])) select(null); }
    else if (b.state === "planned") { await unplan(m.id, [b.id]); select(null); await load(); }
    else { setRemoving({ id: b.id, name: b.name, code: b.id, concept: false, variable: b.kind === "variable" }); return; }
    host.current?.focus();
  };

  /** Undo and Redo in the Flowchart take back the later of the last chart edit and the last
   * model change. */
  const undo = async (redo: boolean) => {
    if (!m) return;
    const chartAt = chartStep(m.id, redo);
    const canModel = redo ? history.value.canRedo : history.value.canUndo;
    if (chartAt !== null && (!canModel || chartAt >= (modelChangedAt.get(m.id) ?? 0))) {
      await undoChart(m.id, redo);
      await load();
    } else if (canModel) {
      await undoInterface(redo);
    }
  };

  const add = (r: Omit<AddRequest, "at">) => setAdding({ ...r, at: middle() });

  /** Drafts the chart's steps from what go does (flow::draft), as one change Undo takes back. */
  const draftChart = async () => {
    if (!m || !d) return;
    const steps = d.blocks.filter(isFlowStep).length;
    if (steps && !window.confirm(`Draft the chart's steps again from what go does? Its ${steps} steps are replaced; its states, agent types and notes stay, and the code doesn't change. Undo takes it back.`)) return;
    try {
      const edits = await invoke<ConceptEdit[]>("flow_draft", onChart(m.id));
      if (!edits.length) { showToast($t("flowchart.the_code_has_no_go_procedure")); return; }
      if (await edit(edits)) {
        setViewChoice("concept");
        setPicked([]);
        select(null);
        const n = edits.filter((x) => x.op === "add").length;
        showToast(`Drafted ${n} blocks from go. Shift-click or shift-drag to pick steps, then merge, break apart, make a note or remove them; Undo takes the draft back.`);
      }
    } catch (err) {
      showToast(errorText(err));
    }
  };
  return { save, changeBlocks, switchedChart, resetLayout, forgetMissing, edit, openQuick, addOutcome, addConcept, addNext, removeSelected, undo, add, draftChart };
}
