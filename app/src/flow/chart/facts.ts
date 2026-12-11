import { history, settings } from "../../state";
import { allPlanned } from "../plan";
import { watching } from "../live";
import { isConceptEdge, layoutLegend } from "../shapes";
import { chartStep } from "../concept";
import { type EdgeKind, EDGE_LABEL } from "../types";
import { legendMarks } from "./helpers";
import { type S12, type OpenModel } from "./context";

/** Worked out each time the Flowchart is drawn, once a model is open: the strip, the menus and the key. */
export function chartFacts(c: Pick<S12,
  "view" | "d" | "entry" | "selected" | "selEdge" | "legendBox" | "chart" | "byId" | "conceptView" | "entryId" | "top" | "visible" |
  "hasCode" | "hasConcepts" | "lv" | "drawn" | "routes"> & { m: OpenModel }) {
  const {
    view, d, entry, selected, selEdge, legendBox, chart, byId, conceptView, entryId, top, visible, hasCode, hasConcepts, lv, drawn, routes,
    m
  } = c;
  const planned = d ? allPlanned(d) : [];
  const hiddenCount = (d?.blocks ?? []).filter((b) => b.hidden).length;
  // The strip shows the procedures buttons and experiments run.
  const schedules = (d?.schedules ?? []).filter((s) => byId.get(s.entry)?.entry);
  // While a step is running, the strip shows its procedure.
  const schedule = (lv && schedules.find((s) => s.entry === lv.entry))
    ?? schedules.find((s) => s.entry === entry) ?? schedules.find((s) => s.entry === "proc:GO") ?? schedules[0];
  const sel = selected ? byId.get(selected) ?? null : null;
  // The edge chips: the kinds the diagram has.
  const edgeKinds = (Object.keys(EDGE_LABEL) as EdgeKind[]).filter((k) => (d?.edges ?? []).some((e) => e.kind === k));
  const canUndo = history.value.canUndo || chartStep(m.id, false) !== null;
  const canRedo = history.value.canRedo || chartStep(m.id, true) !== null;
  const selEdgeFull = selEdge ? d?.edges.find((e) => e.from === selEdge.from && e.to === selEdge.to && isConceptEdge(e.kind)) : undefined;
  // The legend lists what the page draws: its blocks, an agent's rows, and its lines.
  const legend = d ? layoutLegend(legendMarks(
    [...top.filter((b) => !(conceptView && b.id === entryId)), ...d.blocks.filter((b) => b.container && visible.has(b.container))],
    drawn.filter((_, i) => !routes.has(String(i))), [...routes.values()], chart, !hasCode && !hasConcepts), 640) : null;
  // The legend folds to the Key button, remembered in the settings.
  const keyOpen = settings.value.flowchartKey === true;
  legendBox.current = keyOpen && legend && legend.items.length > 0 ? { height: legend.height + 8 } : null;
  const watchOn = watching.value === m.id;
  // Build code and Fill in build from the main chart only (charts.tsx).
  const mainChart = view?.charts.find((c) => c.main);
  const isMain = !view || view.chart.main;
  return { planned, hiddenCount, schedules, schedule, sel, edgeKinds, canUndo, canRedo, selEdgeFull, legend, keyOpen, watchOn, mainChart, isMain };
}
