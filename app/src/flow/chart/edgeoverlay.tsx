import { edgeSlider, edgeValue } from "../shapes";
import { ChartPanel, EdgeBar } from "../concept";
import { edgeKey } from "../proposals";
import { type FlowCtx } from "./context";

/** The bar over a selected line of the chart, and the chart's settings panel. */
export function EdgeOverlay({ c }: { c: FlowCtx }) {
  const { d, chartOpen, setChartOpen, focusEdge, screen, chart, byId, kindOfId, rect, chartEdge, edit, removeSelected, selEdgeFull } = c;
  return (
    <>
      {selEdgeFull && (() => {
        const a = rect(selEdgeFull.from), b = rect(selEdgeFull.to);
        if (!a || !b) return null;
        const g = chartEdge(selEdgeFull, a, b);
        const s = screen({ x: (g.start.x + g.end.x) / 2, y: (g.start.y + g.end.y) / 2 });
        return (
          <EdgeBar left={s.left + 12} top={s.top + 8} edge={selEdgeFull} fromDecision={byId.get(selEdgeFull.from)?.kind === "decision"}
            focusLabel={focusEdge === edgeKey(selEdgeFull.from, selEdgeFull.to)}
            value={edgeValue(kindOfId, selEdgeFull)} slider={edgeSlider(selEdgeFull, chart)}
            onEdit={(x) => void edit([{ op: "changeEdge", from: selEdgeFull.from, to: selEdgeFull.to, ...x }])}
            onRemove={() => void removeSelected()} />
        );
      })()}
      {chartOpen && d && (
        <ChartPanel chart={chart} saved={!!d.chart} onClose={() => setChartOpen(false)}
          onChange={(c) => void edit([{ op: "chart", settings: c }])} />
      )}
    </>
  );
}
