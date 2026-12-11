import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../ipc";
import { listenToFlow, updateReporters } from "../live";
import { chartChanged, decideProposals, flashed, waitingProposals } from "../concept";
import { forgetChart, onChart, showChart, shownChart } from "../charts";
import { type Drawn, type Proposal, edgeKey, mergeProposed } from "../proposals";
import { noteDraft, notePreview, sizeNotes } from "../textui";
import { type Diagram, type FlowView } from "../types";
import { renamed } from "./helpers";
import { type S0 } from "./context";

/** The last diagram read for each open model, kept while the tab is closed, so a rename made
 * in the Code tab is noticed when the Flowchart is shown again. */
const lastRead = new Map<number, Diagram>();

/** When each open model's code or widgets last changed, so Undo in the Flowchart takes back
 * the later of a model change and a chart edit. */
export const modelChangedAt = new Map<number, number>();

/** Reading the model's flowchart from the host: the chart as drawn (with any proposed edits made), read again when the code or the widgets change, and the positions moved but not yet read back. */
export function useChartDiagram(c: Pick<S0, "m">) {
  const { m } = c;
  const [view, setView] = useState<FlowView | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Positions moved but not yet read back from the host.
  const [moved, setMoved] = useState<Record<string, { x: number; y: number }>>({});
  const seenModel = useRef<{ id?: number; code?: string; widgets?: unknown }>({});

  // Each read is numbered, so a slow one doesn't put back the chart shown before a switch.
  const reads = useRef(0);
  const load = async () => {
    if (!m) return;
    const read = ++reads.current;
    try {
      // The chart picked, or the one last open for the model; the main chart when that one is
      // gone.
      const asked = shownChart(m.id, m.path);
      let v = await invoke<FlowView>("flow_read", { id: m.id, chart: asked }).catch((e) => {
        if (!asked) throw e;
        forgetChart(m.id, m.path);
        return invoke<FlowView>("flow_read", { id: m.id, chart: null });
      });
      if (read !== reads.current) return;
      showChart(m.id, m.path, v.chart.name);
      const moves = renamed(lastRead.get(m.id) ?? null, v.diagram);
      if (moves.length > 0) {
        for (const [from, to] of moves) await invoke("flow_rename", { id: m.id, from, to });
        v = await invoke<FlowView>("flow_read", onChart(m.id));
        if (read !== reads.current) return;
      }
      lastRead.set(m.id, v.diagram);
      setView(v);
      waitingProposals.value = { model: m.id, chart: v.chart.name, view: v.proposals ?? null };
      updateReporters(v.diagram);
      setMoved({});
      if (!noteDraft.value?.editing) noteDraft.value = null;
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  useEffect(() => listenToFlow(), []);
  // Proposals as the assistant makes them, approvals, and its edits under Auto.
  useEffect(() => { if (chartChanged.value > 0) void load(); }, [chartChanged.value]);

  // Read again after the code or the widgets change, once typing pauses.
  useEffect(() => {
    const t = setTimeout(() => void load(), view ? 400 : 0);
    return () => clearTimeout(t);
  }, [m?.id, m?.code, m?.widgets]);
  useEffect(() => {
    const seen = seenModel.current;
    if (m && seen.id === m.id && (seen.code !== m.code || seen.widgets !== m.widgets)) modelChangedAt.set(m.id, Date.now());
    seenModel.current = { id: m?.id, code: m?.code, widgets: m?.widgets };
  }, [m?.id, m?.code, m?.widgets]);

  // While proposals wait, the canvas draws the chart with them made, and what they remove.
  const merged = useMemo(() => view?.proposals && view.proposed ? mergeProposed(view.diagram, view.proposed, view.proposals.items) : null, [view]);
  const items: Proposal[] = view?.proposals?.items ?? [];
  const d0 = merged?.diagram ?? view?.diagram ?? null;
  // Each note is the size of its text, as it is typed or scaled.
  const d = useMemo(() => d0 && sizeNotes(d0), [d0, noteDraft.value, notePreview.value]);
  const proposedBlock = (id: string): Drawn | undefined => merged?.blocks.get(id);
  const proposedEdge = (e: { from: string; to: string }): Drawn | undefined => merged?.edges.get(edgeKey(e.from, e.to));
  const decide = async (approve: number[], dismiss: number[]) => { if (m) await decideProposals(m.id, approve, dismiss); };
  const fl = flashed.value;
  return { view, error, moved, setMoved, load, merged, items, d, proposedBlock, proposedEdge, decide, fl };
}
