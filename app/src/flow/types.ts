// The Flowchart's data: what the host reads of a model's diagram, and the sizes and keys the drawing shares.

import { revealRange } from "../editor/code";
import { activeDoc, modelTab, openDoc } from "../state";
import { type RunEnd } from "./loop";
import { type SetupView } from "./setupbox";
import { type ChartSettings, type Side } from "./shapes";
import { type ChartRef } from "./charts";
import { type ProposalsView } from "./proposals";
import { type NoteStyle } from "./text";

export type BlockKind = "agent" | "variable" | "parameter" | "process" | "reporter" | "decision" | "metric" | "data" | "analysis" | "note" | "state";
export type EdgeKind = "calls" | "reads" | "writes" | "runsAfter" | "creates" | "removes" | "leadsTo" | "yes" | "no" | "outcome" | "influences";

export interface Location { file?: string; start: number; end: number }

export interface Block {
  /** For a variable or a concept chart's state: the agent block it is a row of. */
  container?: string | null;
  id: string; kind: BlockKind; name: string; owner?: string; detail?: string; group?: string;
  location?: Location; entry?: string; state: "bound" | "planned";
  x: number; y: number; width: number; height: number; hidden?: boolean; note?: string;
  /** For a process in a concept chart. */
  role?: "natural" | "social" | null;
  description?: string | null;
  /** For a concept block that was built: the block of the code it stands for. */
  code?: string | null;
  /** For a state or agent type in a concept chart: its starting value or count is a slider. */
  slider?: boolean;
  /** For a process in a concept chart: the conventions it follows ("random"). */
  conventions?: string[];
  /** Why the code behind the block is likely a mistake, with how to fix it: a breed standing in for the patches or the observer. */
  warning?: string | null;
  /** For a concept chart's note: how its text looks. */
  style?: NoteStyle | null;
  /** For a concept block standing for several steps of the code (merged): those steps. */
  parts?: string[];
  /** For an agent type's behavior row: the paradigm folded into it (flow/behavior.rs). */
  behavior?: Behavior | null;
}

/** A behavior paradigm, folded into one row of the agent type that behaves by it. */
export interface Behavior {
  paradigm?: string; paradigms?: string[]; options?: string[];
  settings: string[]; variables: string[]; procedures: string[]; outputs: string[];
}

export interface Edge {
  from: string; to: string; kind: EdgeKind; count: number; context?: string; conditional?: boolean; planned?: boolean;
  /** For a planned call, the caller's step it comes after. */
  after?: number | null;
  /** For an influence in a concept chart. */
  sign?: "+" | "-" | null;
  /** For an influence in a concept chart: whether its rate or threshold is a slider;
   * left out when the chart's default decides. */
  slider?: boolean | null;
  /** For a decision's outcome in a concept chart: the answer it stands for ("expand"). */
  label?: string | null;
  /** For a line of a concept chart: the sides of its blocks it joins, when the user chose them. */
  fromSide?: Side | null;
  toSide?: Side | null;
}

export interface Step { block: string; context?: string; conditional?: boolean }
export interface Schedule { entry: string; steps: Step[] }
export interface Diagram {
  blocks: Block[]; edges: Edge[]; schedules: Schedule[]; missing: string[]; chart?: ChartSettings | null;
  /** How a run ends: go stopping itself, and the experiments' limits (flow/ends.rs). */
  ends?: RunEnd[];
  /** What setup starts the model with, for the Setup box (flow/setup.rs). */
  setup?: SetupView | null;
}
export interface FlowView {
  diagram: Diagram; file: string; fileExists: boolean; problem?: string; unreadIncludes: string[];
  /** The chart read, and every chart of the model (charts.tsx). */
  chart: ChartRef; charts: ChartRef[];
  /** The main chart's time unit when this chart is another with its own: a tick of the model,
   * which the run's end counts in ("120 months") while this chart's step is its own unit. */
  tickUnit?: string;
  /** Chart edits waiting for the user, and the diagram with them made. */
  proposals?: ProposalsView | null; proposed?: Diagram | null;
}
export interface BlockChange { id: string; x?: number; y?: number; hidden?: boolean; note?: string }

// Sizes from logos_project::flow.
export const AGENT_HEADER = 32;
export const ROW_HEIGHT = 22;
export const GRID = 8;

export const EDGE_LABEL: Record<EdgeKind, string> = {
  calls: "Calls", runsAfter: "Run order", reads: "Reads", writes: "Writes", creates: "Creates", removes: "Removes",
  leadsTo: "Leads to", yes: "Yes", no: "No", outcome: "Outcome", influences: "Influences",
};
export const KIND_LABEL: Record<BlockKind, string> = {
  agent: "Agent type", variable: "Variable", parameter: "Parameter", process: "Process", reporter: "Reporter",
  decision: "Decision", metric: "Output", data: "Data file", analysis: "Analysis", note: "Note", state: "State",
};

/** Edge kinds drawn for every block; the others are drawn only for the selected block. */
export type EdgeShow = Record<EdgeKind, "all" | "selected">;
// Uses and changes are drawn for every block, on their tracks;
// the run order only for the selected block.
export const defaultShow: EdgeShow = {
  calls: "all", runsAfter: "selected", reads: "all", writes: "all", creates: "all", removes: "all",
  leadsTo: "all", yes: "all", no: "all", outcome: "all", influences: "all",
};

/** Block kinds that can be left out of the drawing. */
export type KindShow = Record<"parameter" | "reporter" | "metric" | "data" | "decision" | "analysis", boolean>;
export const defaultKinds: KindShow = { parameter: true, reporter: true, metric: true, data: true, decision: true, analysis: true };

/** An agent block's name. The observer's block is "globals", but code runs as the observer,
 * so that is its name unless `owns` asks for what owns a variable. */
export function agentName(d: Diagram | null, id?: string, owns = false): string {
  if (!id) return "";
  if (id === "agent:OBSERVER" && !owns) return "observer";
  return d?.blocks.find((b) => b.id === id)?.name ?? id.replace(/^agent:/, "").toLowerCase();
}

/** The patches and globals blocks, which every diagram has; a concept
 * block can belong to them, so on a concept chart they can be joined to. */
export const FIXED_OWNERS = new Set(["agent:PATCHES", "agent:OBSERVER"]);

/** The key that turns a drag on a block into joining it: Ctrl, or Cmd on macOS, where
 * Ctrl+click is a right click. */
export const IS_MAC = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
export const linkKey = (e: { ctrlKey: boolean; metaKey: boolean }) => (IS_MAC ? e.metaKey : e.ctrlKey);

/** The place a block is defined, in the Code tab or the included file's tab. */
export function openLocation(loc: Location) {
  if (loc.file) {
    openDoc({ id: `nls-${loc.file}`, kind: "nls", path: loc.file });
    return;
  }
  activeDoc.value = "model";
  modelTab.value = "code";
  // The Code tab makes its editor after it opens; try until it is there.
  let tries = 0;
  const reveal = () => { if (!revealRange(loc.start, loc.end) && ++tries < 40) setTimeout(reveal, 50); };
  setTimeout(reveal, 0);
}

export const snap = (v: number) => Math.round(v / GRID) * GRID;
