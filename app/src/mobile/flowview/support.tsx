import { type Block, type Diagram } from "../../flow/types";
import { type Drawn, type ProposalsView } from "../../flow/proposals";
import {
  CONCEPT_LABEL, TITLE_BAR, type ChartSettings, type ConceptKind, charsPerLine, conceptKindOf, lineBaselines, shapeOf, shapePath,
  wrapLabel,
} from "../../flow/shapes";
import { NoteShape } from "../../flow/textui";

/** One of the model's charts: the first is `<model>.flow.json`, the main one is what Build code
 * builds from. */
export interface ChartRef { name: string; first: boolean; main: boolean }
export interface FlowData {
  diagram: Diagram; problem?: string; unreadIncludes: string[];
  /** The chart shown, and every chart of the model. */
  chart: ChartRef; charts: ChartRef[];
  /** The main chart's time unit, when another chart is shown: the run's end counts in it. */
  tickUnit?: string;
  proposals?: ProposalsView | null; proposed?: Diagram | null;
  /** Whether the flow is being watched, by the desktop or a phone. */
  watching: boolean;
  /** What each block shows while the flow is watched. */
  reporters: { reporter: string; block: string }[];
}
export type Value = { text: string; history: number[] };

// Sizes from logos_project::flow, as in flow/types.ts.
export const AGENT_HEADER = 32;
export const ROW_HEIGHT = 22;
export const HISTORY = 60;
/** How long a finger rests on a block before dragging moves it, and the grid it lands on. */
export const HOLD_MS = 450;
export const GRID = 8;
/** The chart chosen for each model while the page is open; the main chart until one is. */
export const chosen = new Map<number, string>();

export const KIND_LABEL: Record<string, string> = {
  agent: "Agent type", variable: "Variable", parameter: "Parameter", process: "Process", reporter: "Reporter",
  decision: "Decision", metric: "Output", data: "Data file", analysis: "Analysis", note: "Note", state: "State",
};
export const EDGE_KINDS = ["calls", "runsAfter", "reads", "writes", "creates", "removes", "leadsTo", "yes", "no", "influences"];

export const clip = (s: string, n: number) => (s.length > n ? s.slice(0, n - 1) + "…" : s);

/** A curve from the side of `a` facing `b` to the side of `b` facing `a` (flow/chart). */
export function edgePath(a: Rect, b: Rect): string {
  const ay = a.y + a.h / 2, by = b.y + b.h / 2;
  if (b.x >= a.x + a.w) {
    const x1 = a.x + a.w, x2 = b.x, c = Math.max(30, (x2 - x1) / 2);
    return `M${x1} ${ay}C${x1 + c} ${ay} ${x2 - c} ${by} ${x2} ${by}`;
  }
  if (b.x + b.w <= a.x) {
    const x1 = a.x, x2 = b.x + b.w, c = Math.max(30, (x1 - x2) / 2);
    return `M${x1} ${ay}C${x1 - c} ${ay} ${x2 + c} ${by} ${x2} ${by}`;
  }
  const x1 = a.x + a.w, x2 = b.x + b.w, c = 40 + Math.min(80, Math.abs(by - ay) / 4);
  return `M${x1} ${ay}C${x1 + c} ${ay} ${x2 + c} ${by} ${x2} ${by}`;
}
export interface Rect { x: number; y: number; w: number; h: number }

export function agentName(d: Diagram, id?: string | null): string {
  if (!id) return "";
  if (id === "agent:OBSERVER") return "observer";
  return d.blocks.find((b) => b.id === id)?.name ?? id.replace(/^agent:/, "").toLowerCase();
}

export function subtitle(b: Block, d: Diagram): string {
  if (b.entry) return b.entry;
  if ((b.kind === "process" || b.kind === "reporter") && b.owner) return `${b.kind === "reporter" ? "reporter, " : ""}${agentName(d, b.owner)}`;
  if (b.kind === "reporter") return "reporter";
  if (b.kind === "metric") return clip(b.detail?.replace(/^BehaviorSpace metric: .*/, "BehaviorSpace metric") ?? "output", 28);
  return clip(b.detail ?? (KIND_LABEL[b.kind] ?? b.kind).toLowerCase(), 28);
}

/** A small line of the recent numbers (flowlive.tsx). */
export function Sparkline({ data, x, y, w, h }: { data: number[]; x: number; y: number; w: number; h: number }) {
  if (data.length < 2) return null;
  const lo = Math.min(...data), hi = Math.max(...data);
  const span = hi - lo || 1;
  const pts = data.map((v, i) => `${x + (i / (data.length - 1)) * w},${y + h - ((v - lo) / span) * h}`).join(" ");
  return <polyline class="fc-spark" points={pts} />;
}

/** A concept block's shape and words (ConceptShape in flowconcept.tsx). */
export function ConceptShape({ b, kind, chart, d, value, run, proc }: {
  b: Block; kind: ConceptKind; chart: ChartSettings; d: Diagram; value?: string; run?: string; proc?: string;
}) {
  if (kind === "note" && value === undefined) return <NoteShape b={b} chart={chart} />;
  const shape = shapeOf(chart, kind);
  const w = b.width, h = b.height;
  const owner = b.owner === "agent:OBSERVER" ? "the world" : b.owner === "agent:PATCHES" ? "patches" : b.owner ? agentName(d, b.owner) : null;
  const sub = value !== undefined ? `now ${value}`
    : [proc ?? (kind === "note" ? null : CONCEPT_LABEL[kind].toLowerCase()),
      run ? `run by a ${run.split(",")[0].trim()}` : owner].filter(Boolean).join(" · ");
  if (shape === "titled") {
    return (
      <>
        <path class="fc-cshape" d={shapePath(shape, w, h)} />
        <path class="fc-ctitle" d={`M0 0H${w}V${TITLE_BAR}H0Z`} />
        <text class="fc-cname" x={w / 2} y={16} text-anchor="middle">{wrapLabel(b.name, 22, 1)[0]}</text>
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
      </text>
      {sub && <text class="fc-ckind" x={w / 2} y={ys[ys.length - 1]} text-anchor="middle">{sub}</text>}
    </>
  );
}
/** What a tapped block is: its kind, what it says about itself, and where its code is. */
export function Details({ b, d, value, drawn, canMove, onShowCode, onClose }: {
  b: Block; d: Diagram; value?: Value; drawn?: Drawn; canMove: boolean; onShowCode: (offset: number) => void; onClose: () => void;
}) {
  const ck = conceptKindOf(b);
  const kind = ck ? CONCEPT_LABEL[ck] : KIND_LABEL[b.kind] ?? b.kind;
  const owner = b.owner ? agentName(d, b.owner) : null;
  const code = b.code ? d.blocks.find((x) => x.id === b.code) : undefined;
  const where = (b.location && !b.location.file ? b.location : code?.location && !code.location.file ? code.location : null);
  const file = b.location?.file ?? code?.location?.file;
  const joined = d.edges.filter((e) => e.from === b.id || e.to === b.id).length;
  return (
    <section class="card stack details" aria-label={`${kind} ${b.name}`}>
      <div class="row">
        <div class="title grow">{b.name}</div>
        <button class="small" onClick={onClose}>Close</button>
      </div>
      <div class="muted small">{kind}{owner ? ` · ${owner}` : ""}{b.state === "planned" ? " · planned, no code yet" : ""}
        {b.entry ? ` · run by ${b.entry}` : ""}{joined ? ` · ${joined} line${joined === 1 ? "" : "s"}` : ""}</div>
      {drawn && <p class="small">{drawn.status === "added" ? "Proposed: new." : drawn.status === "removed" ? "Proposed: to remove." : `Proposed: changed. ${drawn.was ?? ""}`}</p>}
      {b.detail && <p class="small">{b.detail}</p>}
      {b.description && <p class="small">{b.description}</p>}
      {value && <p class="small">Now {value.text}</p>}
      {b.note && <p class="small">Note: {b.note}</p>}
      {b.warning && <p class="small err">{b.warning}</p>}
      {where && <button class="small" onClick={() => onShowCode(where.start)}>Show the code</button>}
      {!where && file && <p class="muted small">Its code is in {file}.</p>}
      {canMove && <p class="muted small">To move it, hold it until the phone buzzes, then drag.</p>}
    </section>
  );
}
