// Concept charts in the Flowchart: drawing a chart of a system on
// the canvas before the model has code. The blocks are natural and social processes, states,
// yes/no decisions, agent types and notes; the edges are the order within one time step, a
// decision's branches, and influences. Everything here edits `<model>.flow.json` through
// `flow_concept`, never the model. The shapes and other pure parts are in shapes.ts.

import { useEffect, useRef, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "../icons";
import { errorText } from "../ipc";
import { addActivity, model, saveSettings, settings, showToast } from "../state";
import { askAssistant } from "../assistant/panel";
import { aiOn } from "../settings/aisettings";
import { fixWarningMessage } from "./warnings";
import { CHANGE_KINDS, type ChangeKind, type ProposalsView } from "./proposals";
import { onChart, shownCharts } from "./charts";
import type { Block, Diagram, Edge } from "./types";
import {
  CONCEPT_EDGE_LABEL, CONCEPT_KINDS, CONCEPT_LABEL, DEFAULT_SHAPES, KIND_KEY, SHAPES, SHAPE_LABEL, TITLE_BAR,
  type ChartSettings, type ConceptEdgeKind, type ConceptKind, type ConceptMark, type Shape, type Side, type Sign,
  chartFrom, charsPerLine, conceptKindOf, lineBaselines, nameFrom, shapeOf, shapePath, singularOf, wrapLabel,
} from "./shapes";
import type { NoteStyle } from "./text";
import { NoteShape } from "./textui";
import { $t } from "../i18n";

/** What `logos_project::flow::ConceptEdit` takes. */
export type ConceptEdit =
  | { op: "add"; block: { id: string; kind: string; role?: string | null; name: string; owner?: string | null; x: number; y: number; description?: string | null; code?: string | null; style?: NoteStyle; detail?: string; slider?: boolean; conventions?: string[] } }
  | { op: "parts"; id: string; parts: string[] }
  | { op: "change"; id: string; name?: string; kind?: ConceptKind; owner?: string; description?: string; detail?: string; slider?: boolean; conventions?: string[]; code?: string; style?: NoteStyle }
  | { op: "remove"; ids: string[] }
  | { op: "connect"; from: string; to: string; kind?: ConceptEdgeKind; sign?: Sign; label?: string }
  | { op: "changeEdge"; from: string; to: string; kind?: ConceptEdgeKind; sign?: Sign; clearSign?: boolean; slider?: boolean; clearSlider?: boolean; label?: string }
  | { op: "disconnect"; from: string; to: string }
  | { op: "attach"; from: string; to: string; fromSide?: Side; toSide?: Side }
  | { op: "addOutcome"; from: string; to: string; label: string }
  | { op: "relabelOutcome"; from: string; label: string; newLabel: string }
  | { op: "removeOutcome"; from: string; label: string }
  | { op: "chart"; settings: ChartSettings }
  | { op: "layout" };

// ---- the user's defaults (Settings) ------------------------------------------------------

/** The user's defaults for new charts, kept in the app settings as `flowchart`. */
export const userChart = (): ChartSettings => chartFrom(settings.value.flowchart);
export const saveUserChart = (c: ChartSettings) => saveSettings({ flowchart: c });

// ---- undo for chart edits ----------------------------------------------------------------

// Each chart of a model has its own history (charts.tsx), by model id and chart name; a
// chart not named yet (before the Flowchart first reads it) is the main chart, "".
interface Entry { text: string; at: number }
const histories = new Map<string, { undo: Entry[]; redo: Entry[] }>();
/** Bumped when a history changes, so buttons that read it are drawn again. */
export const chartHistory = signal(0);

const historyKey = (id: number, chart?: string | null) => `${id}\n${chart ?? onChart(id).chart ?? ""}`;
const historyOf = (id: number, chart?: string | null) => {
  const key = historyKey(id, chart);
  let h = histories.get(key);
  if (!h) { h = { undo: [], redo: [] }; histories.set(key, h); }
  return h;
};

/** A chart was renamed: its history goes along. */
export function renameChartHistory(id: number, from: string, to: string) {
  const h = histories.get(historyKey(id, from));
  if (h) { histories.delete(historyKey(id, from)); histories.set(historyKey(id, to), h); }
  chartHistory.value++;
}

/** The model was read again from its files: no chart's history describes them any more. */
export function forgetChartHistories(id: number) {
  for (const k of [...histories.keys()]) if (k.startsWith(`${id}
`)) histories.delete(k);
  chartHistory.value++;
}

/** A chart was deleted: its history goes too. */
export function dropChartHistory(id: number, chart: string) {
  histories.delete(historyKey(id, chart));
  chartHistory.value++;
}

/** When the last edit to the chart shown that Undo (or Redo) would take back was made, if
 * there is one. */
export function chartStep(id: number, redo: boolean): number | null {
  void chartHistory.value;
  void shownCharts.value;
  const s = historyOf(id)[redo ? "redo" : "undo"];
  return s.length ? s[s.length - 1].at : null;
}

/** Puts a chart edit made elsewhere in its chart's Undo history: one the user approved, or one
 * the assistant made under Auto. `before` is the diagram file as it was; `chart` the
 * chart's name, the chart shown if left out. */
export function pushChartStep(id: number, before: string, chart?: string | null) {
  const h = historyOf(id, chart);
  h.undo.push({ text: before, at: Date.now() });
  if (h.undo.length > 200) h.undo.shift();
  h.redo = [];
  chartHistory.value++;
}

/** Applies chart edits to the chart shown; false (after a message) when they were refused. */
export async function editChart(id: number, edits: ConceptEdit[]): Promise<boolean> {
  const at = onChart(id);
  try {
    pushChartStep(id, await invoke<string>("flow_concept", { ...at, edits }), at.chart);
    return true;
  } catch (e) {
    showToast(errorText(e));
    return false;
  }
}

/** Takes back the last edit to the chart shown, or makes it again. */
export async function undoChart(id: number, redo: boolean): Promise<void> {
  const at = onChart(id);
  const h = historyOf(id, at.chart);
  const from = redo ? h.redo : h.undo, to = redo ? h.undo : h.redo;
  const e = from.pop();
  if (!e) return;
  try {
    const was = await invoke<string>("flow_restore", { ...at, text: e.text });
    to.push({ text: was, at: Date.now() });
  } catch (err) {
    from.push(e);
    showToast(errorText(err));
  }
  chartHistory.value++;
}

// ---- the assistant's proposed edits -------------------------------------------

/** The chart edits waiting for the chart the open model's Flowchart shows, kept fresh from the
 * host's events. */
export const waitingProposals = signal<{ model: number; chart?: string | null; view: ProposalsView | null } | null>(null);
/** Bumped when the open model's proposals or its chart changed from Rust, so the Flowchart
 * reads its diagram again. */
export const chartChanged = signal(0);
/** Blocks and edges (`from>to`) an Auto edit just changed, outlined for a moment. */
export const flashed = signal<{ blocks: string[]; edges: string[] } | null>(null);

export async function refreshProposals(id: number) {
  const at = onChart(id);
  try {
    waitingProposals.value = { model: id, chart: at.chart, view: await invoke<ProposalsView | null>("flow_proposals", at) };
  } catch {
    waitingProposals.value = { model: id, chart: at.chart, view: null };
  }
}

/** The proposals waiting for the chart a model's Flowchart shows, as last read. */
export function proposalsOf(id: number): ProposalsView | null {
  const w = waitingProposals.value;
  return w && w.model === id && (w.chart ?? null) === onChart(id).chart ? w.view : null;
}

/** Approves and dismisses proposals (the host takes along what they need and what needs
 * them); an approval is one step in the chart's Undo history. */
export async function decideProposals(id: number, approve: number[], dismiss: number[]): Promise<boolean> {
  const at = onChart(id);
  try {
    const v = await invoke<{ before?: string | null; approved: string[]; dismissed: string[] }>("flow_proposals_decide", { ...at, approve, dismiss });
    if (v.before !== null && v.before !== undefined) pushChartStep(id, v.before, at.chart);
    if (v.approved.length) addActivity(`Approved ${v.approved.length === 1 ? "a chart edit" : `${v.approved.length} chart edits`}: ${v.approved.join("; ")}`, "assistant");
    if (v.dismissed.length) addActivity(`Dismissed ${v.dismissed.length === 1 ? "a chart edit" : `${v.dismissed.length} chart edits`}: ${v.dismissed.join("; ")}`, "assistant");
    await refreshProposals(id);
    chartChanged.value++;
    return true;
  } catch (e) {
    showToast(errorText(e));
    await refreshProposals(id);
    chartChanged.value++;
    return false;
  }
}

/** Listens for proposals as the assistant makes them and for chart edits made from Rust
 * (Auto), which go into the chart's Undo history and are outlined for a moment. */
export function listenToProposals() {
  void listen<{ id: number; chart?: string }>("flow-proposals", (e) => {
    if (model.value?.id !== e.payload.id) return;
    void refreshProposals(e.payload.id);
    chartChanged.value++;
  });
  void listen<{ id: number; chart?: string; actor: string; before: string; summary: string[]; blocks: string[]; edges: [string, string][] }>("flow-chart-edited", (e) => {
    const c = e.payload;
    // An edit the host doesn't name a chart for is to the chart shown.
    const shown = onChart(c.id).chart;
    pushChartStep(c.id, c.before, c.chart ?? shown);
    addActivity(`The ${c.actor} changed the ${c.chart && c.chart !== shown ? `chart "${c.chart}"` : "concept chart"}: ${c.summary.join("; ")}`, c.actor);
    if (model.value?.id !== c.id || (c.chart && shown && c.chart !== shown)) return;
    flashed.value = { blocks: c.blocks, edges: c.edges.map(([a, b]) => `${a}>${b}`) };
    setTimeout(() => { flashed.value = null; }, 2500);
    chartChanged.value++;
  });
}

// ---- names -------------------------------------------------------------------------------


/** How a concept chart names an owner. */
export function ownerName(d: Diagram | null, id?: string | null): string {
  if (!id) return "";
  if (id === "agent:OBSERVER") return "globals";
  if (id === "agent:PATCHES") return "patches";
  return d?.blocks.find((b) => b.id === id)?.name ?? id.replace(/^agent:/, "").toLowerCase();
}

/** The owners a block can have: the chart's agent types, those in the code, the patches and
 * globals. */
export function ownerChoices(d: Diagram): { id: string; name: string }[] {
  const out = [{ id: "agent:OBSERVER", name: "globals" }, { id: "agent:PATCHES", name: "patches" }];
  for (const b of d.blocks) {
    if (b.kind === "agent" && b.id !== "agent:OBSERVER" && b.id !== "agent:PATCHES") out.push({ id: b.id, name: b.name });
  }
  return out;
}

const PLACEHOLDER: Record<ConceptKind, string> = {
  natural: "Fish grow", social: "Sell the catch", state: "Fish stock", decision: "Go out fishing?", agent: "Fishers", note: "A note",
};

// ---- drawing -----------------------------------------------------------------------------

/** A small picture of a shape, for the legend and the pickers. */
export function ShapeMark({ shape, kind, color, x = 0, y = 0, w = 22, h = 13 }: {
  shape: Shape; kind: ConceptKind; color?: string; x?: number; y?: number; w?: number; h?: number;
}) {
  return (
    <g class={`fc-cblock fc-ck-${kind}`} transform={`translate(${x} ${y})`} style={color ? { "--fc-c": color } : undefined}>
      <path class="fc-cshape" d={shapePath(shape, w, h)} />
      {shape === "titled" && <path class="fc-ctitle" d={`M0 0H${w}V${Math.round(h / 3)}H0Z`} />}
    </g>
  );
}

/** A chart's mark, 14 by 10: a slider (a track and a knob) or a die. As a badge it
 * has a background, so it reads over a block's corner or an edge. */
export function MarkGlyph({ mark, x = 0, y = 0, badge = false, title }: { mark: ConceptMark; x?: number; y?: number; badge?: boolean; title?: string }) {
  return (
    <g class={`fc-mark fc-mark-${mark}`} transform={`translate(${x} ${y})`}>
      {badge && <rect class="fc-markbg" x={-3} y={-3} width={20} height={16} rx={4} />}
      {mark === "slider" ? (
        <>
          <path class="fc-glyph" d="M0 5H14" />
          <path class="fc-glyph fc-glyphset" d="M0 5H9" />
          <circle class="fc-glyphfill" cx={9} cy={5} r={3} />
        </>
      ) : (
        <>
          <rect class="fc-glyph" x={2} y={0} width={10} height={10} rx={2} />
          <circle class="fc-glyphfill" cx={4.6} cy={2.6} r={1.1} />
          <circle class="fc-glyphfill" cx={7} cy={5} r={1.1} />
          <circle class="fc-glyphfill" cx={9.4} cy={7.4} r={1.1} />
        </>
      )}
      {title && <title>{title}</title>}
    </g>
  );
}

/** The inside of a concept block: its shape, name and kind, or its value while the model runs
 * when the block has been built into code. */
export function ConceptShape({ b, kind, chart, d, value, run, proc }: {
  b: Block; kind: ConceptKind; chart: ChartSettings; d: Diagram; value?: string;
  /** What runs the block's code apart from `go`: a button, an experiment (a user action is
   * told apart from the sequence). */
  run?: string;
  /** The procedure a built step stands for, shown in place of its kind, which its shape says
   * already (a step is the procedure the lines run through). */
  proc?: string;
}) {
  // A note is text, boxed or plain, in its own style.
  if (kind === "note" && value === undefined) return <NoteShape b={b} chart={chart} />;
  const shape = shapeOf(chart, kind);
  const w = b.width, h = b.height;
  const sub = value !== undefined ? `now ${value}`
    : [proc ?? (kind === "note" ? null : CONCEPT_LABEL[kind].toLowerCase()),
      run ? `run by a ${run.split(",")[0].trim()}` : b.owner ? ownerName(d, b.owner) : null].filter(Boolean).join(" · ");
  if (shape === "titled") {
    return (
      <>
        <path class="fc-cshape" d={shapePath(shape, w, h)} />
        <path class="fc-ctitle" d={`M0 0H${w}V${TITLE_BAR}H0Z`} />
        <text class="fc-cname" x={w / 2} y={16} text-anchor="middle">{wrapLabel(b.name, 22, 1)[0]}<title>{b.name}</title></text>
        <text class="fc-ckind" x={w / 2} y={TITLE_BAR + (h - TITLE_BAR) / 2 + 4} text-anchor="middle">{sub}</text>
      </>
    );
  }
  const lines = wrapLabel(b.name, charsPerLine(shape), kind === "note" ? 3 : 2);
  const ys = lineBaselines(h, lines.length + (sub ? 1 : 0));
  return (
    <>
      <path class="fc-cshape" d={shapePath(shape, w, h)} />
      {shape === "note" && <path class="fc-cfold" d={`M${w - 14} 0V14H${w}`} />}
      <text class={kind === "note" ? "fc-cnote" : "fc-cname"} text-anchor="middle">
        {lines.map((l, i) => <tspan x={w / 2} y={ys[i]}>{l}</tspan>)}
        <title>{b.name}{b.description ? `\n${b.description}` : ""}</title>
      </text>
      {sub && <text class="fc-ckind" x={w / 2} y={ys[ys.length - 1]} text-anchor="middle">{sub}</text>}
    </>
  );
}

/** The style that gives a block its chart color, when the chart sets one. */
export function colorStyle(chart: ChartSettings, kind: ConceptKind): Record<string, string> | undefined {
  const c = chart.colors?.[kind];
  return c ? { "--fc-c": c } : undefined;
}

// ---- adding and renaming on the canvas ---------------------------------------------------

export interface QuickAddRequest {
  /** Where on the canvas (screen pixels from its top left) the box opens. */
  left: number;
  top: number;
  /** Where the block goes in the diagram. */
  at: { x: number; y: number };
  /** Set when the kind is known already (Enter on a block); otherwise a menu asks first. */
  kind?: ConceptKind;
  /** A block the new one follows or is joined from. */
  from?: string;
  /** The new block is another outcome of `from`, a decision. */
  outcome?: boolean;
}

/** The box for adding a block where the user right-clicked, or after the selected block:
 * first the kind (a key or a click), then the name; Enter adds it. A note, or text with no
 * box (X), is typed in place instead (`onText`). */
export function QuickAdd({ req, last, onAdd, onCancel, onText }: {
  req: QuickAddRequest; last: ConceptKind; onAdd: (kind: ConceptKind, name: string) => void; onCancel: () => void;
  onText?: (plain: boolean) => void;
}) {
  const [kind, setKindNow] = useState<ConceptKind | null>(req.kind ?? null);
  const setKind = (k: ConceptKind) => {
    if (k === "note" && onText && !done.current) { done.current = true; onText(false); } else setKindNow(k);
  };
  const [name, setName] = useState("");
  const menu = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => { (kind ? input.current : menu.current?.querySelector<HTMLElement>(`[data-kind="${last}"]`))?.focus(); }, [kind === null]);
  const byKey = (key: string) => CONCEPT_KINDS.find((k) => KIND_KEY[k] === key.toUpperCase());
  // Enter, Esc and leaving the box each end it once.
  const done = useRef(false);
  const cancel = () => { if (!done.current) { done.current = true; onCancel(); } };
  const commit = () => {
    if (done.current) return;
    done.current = true;
    if (kind && name.trim()) onAdd(kind, name.trim()); else onCancel();
  };
  // A click anywhere outside the box ends it, as leaving it does: what was typed is added.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const away = (e: PointerEvent) => { if (!box.current?.contains(e.target as Node)) commit(); };
    document.addEventListener("pointerdown", away, true);
    return () => document.removeEventListener("pointerdown", away, true);
  });
  return (
    <div ref={box} class="fq-pop" style={{ left: `${req.left}px`, top: `${req.top}px` }} onPointerDown={(e) => e.stopPropagation()}
      onDblClick={(e) => e.stopPropagation()} onWheel={(e) => e.stopPropagation()}>
      {!kind ? (
        <div ref={menu} role="menu" aria-label="Kind of block" class="fq-menu"
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Escape") { e.preventDefault(); cancel(); return; }
            const k = !e.ctrlKey && !e.metaKey && !e.altKey && byKey(e.key);
            if (k) { e.preventDefault(); setKind(k); }
            if (onText && !k && !e.ctrlKey && !e.metaKey && !e.altKey && e.key.toUpperCase() === "X" && !done.current) {
              e.preventDefault(); done.current = true; onText(true);
            }
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const items = [...(menu.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];
              const i = items.indexOf(document.activeElement as HTMLElement);
              items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
            }
          }}>
          {CONCEPT_KINDS.map((k) => (
            <button role="menuitem" data-kind={k} class="fq-item" onClick={() => setKind(k)}>
              <kbd>{KIND_KEY[k]}</kbd>{CONCEPT_LABEL[k]}
            </button>
          ))}
          {onText && (
            <button role="menuitem" data-kind="text" class="fq-item" onClick={() => { if (!done.current) { done.current = true; onText(true); } }}>
              <kbd>X</kbd>Text
            </button>
          )}
        </div>
      ) : (
        <div class="fq-name">
          <div class="fq-kinds" role="radiogroup" aria-label="Kind of block">
            {CONCEPT_KINDS.map((k) => (
              <button role="radio" aria-checked={kind === k} class="fq-chip" title={`${CONCEPT_LABEL[k]} (Alt+${KIND_KEY[k]})`}
                onPointerDown={(e) => e.preventDefault()} onClick={() => { setKind(k); input.current?.focus(); }}>{KIND_KEY[k]}</button>
            ))}
          </div>
          <input ref={input} type="text" class="fq-input" value={name} aria-label={`Name of the ${CONCEPT_LABEL[kind].toLowerCase()}`}
            placeholder={PLACEHOLDER[kind]} spellcheck={false}
            onInput={(e) => setName((e.target as HTMLInputElement).value)}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Enter") { e.preventDefault(); commit(); }
              if (e.key === "Escape") { e.preventDefault(); cancel(); }
              const k = e.altKey && byKey(e.key);
              if (k) { e.preventDefault(); setKind(k); }
            }}
            onBlur={() => commit()} />
          <div class="fq-hint">{CONCEPT_LABEL[kind]}. Enter adds it; Esc cancels.</div>
        </div>
      )}
    </div>
  );
}

/** A text box over a block to rename it. `onDone(null)` cancels. */
export function RenameBox({ left, top, width, value, onDone }: {
  left: number; top: number; width: number; value: string; onDone: (name: string | null) => void;
}) {
  const [v, setV] = useState(value);
  const ref = useRef<HTMLInputElement>(null);
  const done = useRef(false);
  const finish = (n: string | null) => { if (!done.current) { done.current = true; onDone(n); } };
  useEffect(() => { ref.current?.focus(); ref.current?.select(); }, []);
  return (
    <input ref={ref} class="fq-rename" type="text" value={v} aria-label="New name" spellcheck={false}
      style={{ left: `${left}px`, top: `${top}px`, width: `${width}px` }}
      onPointerDown={(e) => e.stopPropagation()}
      onInput={(e) => setV((e.target as HTMLInputElement).value)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") { e.preventDefault(); finish(v.trim() && v.trim() !== value ? v.trim() : null); }
        if (e.key === "Escape") { e.preventDefault(); finish(null); }
      }}
      onBlur={() => finish(v.trim() && v.trim() !== value ? v.trim() : null)} />
  );
}

/** The bar over a selected edge of a concept chart: its kind, an outcome's label, its sign,
 * whether the value it gives Build code (`value`: a rate, threshold or effect) is a slider, and
 * Remove. `focusLabel` puts the cursor in a new outcome's label. */
export function EdgeBar({ left, top, edge, fromDecision, value, slider, focusLabel, onEdit, onRemove }: {
  left: number; top: number; edge: Edge; fromDecision: boolean; value: "rate" | "threshold" | "effect" | null; slider: boolean; focusLabel?: boolean;
  onEdit: (e: { kind?: ConceptEdgeKind; sign?: Sign; clearSign?: boolean; slider?: boolean; clearSlider?: boolean; label?: string }) => void; onRemove: () => void;
}) {
  const kinds: ConceptEdgeKind[] = fromDecision ? ["yes", "no", "outcome", "leadsTo", "influences"] : ["leadsTo", "influences"];
  return (
    <div class="fq-edgebar" role="toolbar" aria-label="Edge" style={{ left: `${left}px`, top: `${top}px` }}
      onPointerDown={(e) => e.stopPropagation()}>
      {kinds.map((k) => (
        <button class="fc-chip" aria-pressed={edge.kind === k} onClick={() => onEdit({ kind: k })}
          title={k === "yes" ? "Yes (Y)" : k === "no" ? "No (N)" : k === "outcome" ? "One answer of a choice with more than two, named on its line" : CONCEPT_EDGE_LABEL[k]}>{CONCEPT_EDGE_LABEL[k]}</button>
      ))}
      {edge.kind === "outcome" && (
        <>
          <span class="sep" />
          <LabelBox key={`${edge.from}>${edge.to}`} value={edge.label ?? ""} focus={!!focusLabel} onDone={(label) => onEdit({ label })} />
        </>
      )}
      {edge.kind === "influences" && (
        <>
          <span class="sep" />
          <button class="fc-chip" aria-pressed={edge.sign === "+"} title="More of one means more of the other (+)" onClick={() => onEdit({ sign: "+" })}>+</button>
          <button class="fc-chip" aria-pressed={edge.sign === "-"} title="More of one means less of the other (-)" onClick={() => onEdit({ sign: "-" })}>−</button>
          <button class="fc-chip" aria-pressed={!edge.sign} title="No sign" onClick={() => onEdit({ clearSign: true })}>±</button>
        </>
      )}
      {value && (
        <>
          <span class="sep" />
          <button class="fc-chip" aria-pressed={!slider} title={`The ${value} is a value set in setup`} onClick={() => onEdit({ slider: false })}>Setup</button>
          <button class="fc-chip" aria-pressed={slider} title={`The ${value} is a slider on the Interface`} onClick={() => onEdit({ slider: true })}>
            <svg width="14" height="10" aria-hidden="true" style="vertical-align: -1px; margin-inline-end: 3px"><MarkGlyph mark="slider" /></svg>Slider
          </button>
          {edge.slider != null && (
            <button class="fc-chip" title="Use the chart's default (Chart, Rates and thresholds)" onClick={() => onEdit({ clearSlider: true })}>Chart's</button>
          )}
        </>
      )}
      <span class="sep" />
      <button class="icon-btn" aria-label="Remove the edge" title="Remove the edge (Delete)" onClick={onRemove}><Icon name="trash" /></button>
    </div>
  );
}

// ---- chart settings ----------------------------------------------------------------------

/** The time unit, direction, and a shape and color for each kind. Used for one chart (the
 * Flowchart's Chart button) and for the user's defaults (Settings). */
export function ChartEditor({ value, onChange, idPrefix }: { value: ChartSettings; onChange: (c: ChartSettings) => void; idPrefix: string }) {
  const [unit, setUnit] = useState(value.timeUnit);
  useEffect(() => setUnit(value.timeUnit), [value.timeUnit]);
  const set = (patch: Partial<ChartSettings>) => onChange({ ...value, ...patch });
  return (
    <div class="fq-chart">
      <div class="form-grid">
        <label for={`${idPrefix}-unit`}>One time step is a</label>
        <input id={`${idPrefix}-unit`} type="text" value={unit} placeholder="year" spellcheck={false}
          onInput={(e) => setUnit((e.target as HTMLInputElement).value)}
          onBlur={() => { if (unit.trim() && unit.trim() !== value.timeUnit) set({ timeUnit: unit.trim() }); }}
          onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />
        <label for={`${idPrefix}-dir`}>Sequence runs</label>
        <select id={`${idPrefix}-dir`} value={value.direction} onChange={(e) => set({ direction: (e.target as HTMLSelectElement).value as ChartSettings["direction"] })}>
          <option value="down">Top to bottom</option>
          <option value="right">Left to right</option>
        </select>
        <label for={`${idPrefix}-rates`}>Rates and thresholds</label>
        <select id={`${idPrefix}-rates`} value={value.rateSliders ? "sliders" : "setup"}
          title="What Build code makes of an influence's rate or a decision's threshold, unless its edge says otherwise"
          onChange={(e) => set({ rateSliders: (e.target as HTMLSelectElement).value === "sliders" || undefined })}>
          <option value="setup">Values set in setup</option>
          <option value="sliders">Sliders on the Interface</option>
        </select>
      </div>
      <table class="fq-shapes">
        <thead><tr><th>Kind</th><th>Shape</th><th>Color</th></tr></thead>
        <tbody>
          {CONCEPT_KINDS.map((k) => {
            const color = value.colors?.[k];
            return (
              <tr>
                <td>
                  <svg width="26" height="17" aria-hidden="true"><ShapeMark shape={shapeOf(value, k)} kind={k} color={color} x={2} y={2} /></svg>
                  {CONCEPT_LABEL[k]}
                </td>
                <td>
                  <select aria-label={`Shape of ${CONCEPT_LABEL[k].toLowerCase()}`} value={shapeOf(value, k)}
                    onChange={(e) => set({ shapes: { ...value.shapes, [k]: (e.target as HTMLSelectElement).value as Shape } })}>
                    {SHAPES.map((s) => <option value={s}>{SHAPE_LABEL[s]}{s === DEFAULT_SHAPES[k] ? " *" : ""}</option>)}
                  </select>
                </td>
                <td class="fq-color">
                  <input type="color" aria-label={`Color of ${CONCEPT_LABEL[k].toLowerCase()}`} value={color ?? "#808080"}
                    onChange={(e) => set({ colors: { ...value.colors, [k]: (e.target as HTMLInputElement).value } })} />
                  {color
                    ? <button class="link-btn small" onClick={() => { const c = { ...value.colors }; delete c[k]; set({ colors: c }); }}>Theme's</button>
                    : <span class="muted small">theme's</span>}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <p class="muted small" style="margin: 4px 0 0">* the suggested shape</p>
    </div>
  );
}

/** The Flowchart's chart settings, with the user's defaults a click away. */
export function ChartPanel({ chart, saved, onChange, onClose }: {
  chart: ChartSettings; saved: boolean; onChange: (c: ChartSettings) => void; onClose: () => void;
}) {
  return (
    <div class="fq-panel" role="dialog" aria-label="Chart settings" onPointerDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div class="fq-panelhead">
        <h3>This chart</h3>
        <button class="icon-btn" aria-label="Close chart settings" onClick={onClose}><Icon name="close" /></button>
      </div>
      {!saved && <p class="muted small">This chart uses your defaults until you change something here.</p>}
      <ChartEditor value={chart} onChange={onChange} idPrefix="fq-chart" />
      <div class="dialog-actions">
        <button class="btn small" onClick={() => onChange(userChart())} title="Use the shapes, colors and time unit from Settings">Use my defaults</button>
        <button class="btn small" onClick={() => { void saveUserChart(chart); showToast($t("flowconcept.new_charts_will_use_these_settings")); }}
          title="New charts will start with these settings">Save as my defaults</button>
      </div>
    </div>
  );
}

/** The setting for the assistant on the flowchart, kept as `chartAssistant`. */
export interface ChartApproval { choice: "manual" | "auto" | "byKind"; kinds: Partial<Record<ChangeKind, "manual" | "auto">> }

export function chartApproval(): ChartApproval {
  const v = settings.value.chartAssistant as Partial<ChartApproval> | undefined;
  const choice = v?.choice === "auto" || v?.choice === "byKind" ? v.choice : "manual";
  const kinds: ChartApproval["kinds"] = {};
  for (const k of CHANGE_KINDS) if (v?.kinds?.[k] === "auto") kinds[k] = "auto";
  return { choice, kinds };
}

// ---- details -----------------------------------------------------------------------------

/** Why a block's code is likely a mistake, with how to fix it, in a block's details; the
 * assistant can be asked to fix it. `subject`: the block's name. */
export function WarningNote({ warning, subject }: { warning: string; subject: string }) {
  const m = model.value;
  return (
    <div class="fc-dwarning" role="note">
      <p>
        {/* Code in the warning is between backticks. */}
        <strong>Warning:</strong> {warning.split("`").map((part, i) => (i % 2 ? <code>{part}</code> : part))}
      </p>
      {aiOn() && <button class="btn small" disabled={!m}
        title="Asks the assistant in the chat to make this change; it shows the change for you to approve unless its mode says otherwise"
        onClick={() => { if (m) askAssistant(m.id, fixWarningMessage(subject, warning)); }}>
        Fix with the assistant
      </button>}
    </div>
  );
}

/** An outcome's label, typed in place: Enter or leaving the box keeps it, Escape doesn't. */
function LabelBox({ value, focus, onDone }: { value: string; focus: boolean; onDone: (label: string) => void }) {
  const [v, setV] = useState(value);
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => setV(value), [value]);
  useEffect(() => { if (focus) { ref.current?.focus(); ref.current?.select(); } }, [focus]);
  const keep = () => { const t = v.trim(); if (t && t !== value) onDone(t); else setV(value); };
  return (
    <input ref={ref} class="fq-outcome" type="text" value={v} aria-label="Outcome" title="The answer this outcome stands for: Build code tests the decision's value against it"
      spellcheck={false} size={Math.max(6, Math.min(18, v.length + 1))}
      onInput={(e) => setV((e.target as HTMLInputElement).value)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") { e.preventDefault(); keep(); }
        if (e.key === "Escape") { e.preventDefault(); setV(value); (e.target as HTMLInputElement).blur(); }
      }}
      onBlur={keep} />
  );
}

/** The details of a concept block: its name, kind, owner and description, what it was built
 * into, and its edges. */
export function ConceptDetails({ block, diagram, onEdit, onSelect, onClose, onShowCode }: {
  block: Block; diagram: Diagram; onEdit: (edits: ConceptEdit[]) => Promise<boolean>; onSelect: (id: string) => void; onClose: () => void;
  onShowCode: () => void;
}) {
  const kind = conceptKindOf(block)!;
  const [name, setName] = useState(block.name);
  const [desc, setDesc] = useState(block.description ?? "");
  const [one, setOne] = useState(block.detail ?? "");
  useEffect(() => { setName(block.name); setDesc(block.description ?? ""); setOne(block.detail ?? ""); }, [block.id, block.name, block.description, block.detail]);
  const byId = new Map(diagram.blocks.map((b) => [b.id, b]));
  const label = (id: string) => byId.get(id)?.name ?? id;
  const list = (title: string, edges: Edge[], end: "from" | "to") => edges.length === 0 ? null : (
    <section>
      <h4>{title}</h4>
      <ul>
        {edges.map((e) => (
          <li>
            <button class="link-btn small" onClick={() => onSelect(e[end])}>{label(e[end])}</button>
            {e.sign && <span class="fc-as">{e.sign === "+" ? "+" : "−"}</span>}
          </li>
        ))}
      </ul>
    </section>
  );
  const out = (k: string) => diagram.edges.filter((e) => e.from === block.id && e.kind === k);
  const inc = (k: string) => diagram.edges.filter((e) => e.to === block.id && e.kind === k);
  const owners = ownerChoices(diagram);
  return (
    <aside class="fc-details" aria-label={`${block.name} details`}>
      <div class="fc-dhead">
        <div><div class="fc-dkind">{CONCEPT_LABEL[kind]}</div></div>
        <button class="icon-btn" aria-label="Close details" onClick={onClose}><Icon name="close" /></button>
      </div>
      {block.warning && <WarningNote warning={block.warning} subject={block.name} />}
      <div class="form-grid fq-form">
        <label for="fq-dname">{kind === "note" ? "Text" : "Name"}</label>
        {kind === "note" ? (
          // A note's text has lines of its own.
          <textarea id="fq-dname" class="fc-note" rows={3} value={name} spellcheck={false}
            onInput={(e) => setName((e.target as HTMLTextAreaElement).value)}
            onBlur={() => { if (name.trim() && name.trim() !== block.name) void onEdit([{ op: "change", id: block.id, name: name.trim() }]); }} />
        ) : (
          <input id="fq-dname" type="text" value={name} spellcheck={false}
            onInput={(e) => setName((e.target as HTMLInputElement).value)}
            onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }}
            onBlur={() => { if (name.trim() && name.trim() !== block.name) void onEdit([{ op: "change", id: block.id, name: name.trim() }]); }} />
        )}
        <label for="fq-dkind">Kind</label>
        <select id="fq-dkind" value={kind} onChange={(e) => void onEdit([{ op: "change", id: block.id, kind: (e.target as HTMLSelectElement).value as ConceptKind }])}>
          {CONCEPT_KINDS.map((k) => <option value={k}>{CONCEPT_LABEL[k]}</option>)}
        </select>
        {kind === "agent" && (
          <>
            <label for="fq-done">One of them</label>
            <input id="fq-done" type="text" value={one} spellcheck={false} placeholder={singularOf(nameFrom(block.name))}
              title="The name of one agent of this type, for the breed's singular"
              onInput={(e) => setOne((e.target as HTMLInputElement).value)}
              onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }}
              onBlur={() => { if (one.trim() !== (block.detail ?? "")) void onEdit([{ op: "change", id: block.id, detail: one.trim() }]); }} />
          </>
        )}
        {(kind === "state" || kind === "agent") && (
          <>
            <label for="fq-dslider">{kind === "state" ? "Starting value" : "How many at the start"}</label>
            <select id="fq-dslider" value={block.slider ? "slider" : "setup"}
              title="Whether Build code makes a slider for it on the Interface, or sets it in setup"
              onChange={(e) => void onEdit([{ op: "change", id: block.id, slider: (e.target as HTMLSelectElement).value === "slider" }])}>
              <option value="setup">A value set in setup</option>
              <option value="slider">{kind === "state" && nameFrom(block.name).endsWith("?") ? "A switch on the Interface" : "A slider on the Interface"}</option>
            </select>
          </>
        )}
        {(kind === "natural" || kind === "social") && (
          <>
            <label for="fq-drandom">Varies at random</label>
            <span>
              <input id="fq-drandom" type="checkbox" checked={block.conventions?.includes("random") ?? false}
                title="A state it changes takes a random value in its range each time step, or changes by a random amount"
                onChange={(e) => void onEdit([{ op: "change", id: block.id, conventions: (e.target as HTMLInputElement).checked ? ["random"] : [] }])} />
            </span>
          </>
        )}
        {kind !== "agent" && kind !== "note" && (
          <>
            <label for="fq-downer">{kind === "state" ? "Belongs to" : kind === "decision" ? "Decided by" : "Done by"}</label>
            <select id="fq-downer" value={block.owner ?? ""} onChange={(e) => void onEdit([{ op: "change", id: block.id, owner: (e.target as HTMLSelectElement).value }])}>
              <option value="">Not stated</option>
              {owners.map((o) => <option value={o.id}>{o.name}{byId.get(o.id)?.state === "bound" ? " (in the code)" : ""}</option>)}
            </select>
          </>
        )}
      </div>
      {kind !== "note" && (
        <section>
          <h4><label for="fq-ddesc">Description</label></h4>
          <textarea id="fq-ddesc" class="fc-note" rows={4} value={desc}
            placeholder={kind === "state" ? "What it measures, its unit, and what it starts at" : kind === "decision" ? "What the decider looks at to answer" : "What happens, and to what"}
            onInput={(e) => setDesc((e.target as HTMLTextAreaElement).value)}
            onBlur={() => { if (desc !== (block.description ?? "")) void onEdit([{ op: "change", id: block.id, description: desc }]); }} />
          <p class="muted small" style="margin: 2px 0 0">
            {kind === "state"
              ? "Kept in the diagram file. Build code uses what it says the state starts at (\"starts at 1000\"), and a range (\"from 0 to 1\") keeps the state inside it."
              : kind === "agent"
                ? "Kept in the diagram file. Build code uses how many it says there are at the start (\"20 at the start\")."
                : "Kept in the diagram file. Build code writes it as a comment."}
          </p>
        </section>
      )}
      {block.code && (
        <section>
          <h4>In the code</h4>
          <p class="small"><code>{block.code.replace(/^[a-z]+:(?:[^:]+:)?/, "").toLowerCase()}</code>
            {block.location && <> <button class="link-btn small" onClick={onShowCode}>Show in code</button></>}</p>
        </section>
      )}
      <div class="fc-dactions">
        <button class="btn small" onClick={() => void onEdit([{ op: "remove", ids: [block.id] }])}><Icon name="trash" /> Remove</button>
      </div>
      {list("Leads to", out("leadsTo"), "to")}
      {list("If yes", out("yes"), "to")}
      {list("If no", out("no"), "to")}
      {out("outcome").length > 0 && (
        <section>
          <h4>Outcomes</h4>
          <ul class="fc-outcomes">
            {out("outcome").map((e) => (
              <li>
                <LabelBox value={e.label ?? ""} focus={false}
                  onDone={(l) => void onEdit([{ op: "relabelOutcome", from: block.id, label: e.label ?? "", newLabel: l }])} />
                <span class="muted small">to</span>
                <button class="link-btn small" onClick={() => onSelect(e.to)}>{label(e.to)}</button>
                <button class="icon-btn" aria-label={`Remove the outcome ${e.label ?? ""}`} title="Remove the outcome"
                  onClick={() => void onEdit([{ op: "removeOutcome", from: block.id, label: e.label ?? "" }])}><Icon name="trash" /></button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {list("Comes after", [...inc("leadsTo"), ...inc("yes"), ...inc("no"), ...inc("outcome")], "from")}
      {list("Influences", out("influences"), "to")}
      {list("Influenced by", inc("influences"), "from")}
      <p class="muted small fq-keys">{kind === "note"
        ? "Double-click, Enter or F2 edits the text where it is; Escape finishes. Ctrl+B, I and U, and Ctrl+] and [ for the size, format it; its corner scales it. Delete removes."
        : "Enter adds the next block, F2 renames, Delete removes. Drag from the dot on a block's edge to join it to another."}</p>
    </aside>
  );
}
