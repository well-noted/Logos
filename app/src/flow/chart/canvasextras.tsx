import { CHART_SETUP, hasStart } from "../setup";
import { SETUP_W, SetupBox } from "../setupbox";
import { isConceptEdge } from "../shapes";
import { edgePath } from "./helpers";
import { ProposalButtons } from "./marks";
import { type FlowCtx } from "./context";

/** What else the diagram draws: the Setup box, the picking box, the chart's setup block, and the buttons of proposed edits. */
export function CanvasExtras({ c }: { c: FlowCtx }) {
  const {
    merged, items, d, proposedEdge, decide, box, byId, conceptView, entryId, top, pos, setupBox, rect, drawn, chartEdge, onHandleDown
  } = c;
  return (
    <>
      {conceptView && d?.setup && entryId && rect(entryId) && (() => {
        // Beside go, to its left: what setup starts the model with.
        const g = rect(entryId)!;
        return <SetupBox view={d.setup!} x={g.x - SETUP_W - 60} y={g.y}
          nameOf={(o) => byId.get(o)?.name ?? o.replace(/^agent:/, "").toLowerCase()} />;
      })()}
      {box && (
        <rect class="fc-pickbox" x={Math.min(box.x0, box.x1)} y={Math.min(box.y0, box.y1)}
          width={Math.abs(box.x1 - box.x0)} height={Math.abs(box.y1 - box.y0)} />
      )}
      {setupBox && (
        <g class="fc-chartsetup" data-screen-only>
          {/* Its lines to the states the chart says what they start at. */}
          {(d?.blocks ?? []).filter(hasStart).map((s) => { const r = rect(s.id); return r && <path class="fc-edge fc-e-writes planned" d={edgePath(setupBox, r)} />; })}
          <g class="fc-block fc-process planned" transform={`translate(${setupBox.x} ${setupBox.y})`} role="img" aria-label="Setup">
            <rect class="fc-box" width={setupBox.w} height={setupBox.h} rx="6" />
            <text class="fc-name" x="10" y="16">setup</text>
            <text class="fc-kind" x="10" y="29">sets what states start at</text>
            <circle class="fc-handle" cx={setupBox.w} cy={setupBox.h / 2} r="6" onPointerDown={(e) => onHandleDown(e as unknown as PointerEvent, CHART_SETUP)}>
              <title>Drag to patches, globals or an agent type to give it a state that starts at a value</title>
            </circle>
          </g>
        </g>
      )}
      {merged && (
        <g class="fc-pbtns" data-screen-only>
          {top.filter((b) => merged.blocks.has(b.id)).map((b) => {
            const p = pos(b);
            return <ProposalButtons x={p.x + b.width + 6} y={p.y - 4} pr={merged.blocks.get(b.id)!} items={items} onDecide={decide} />;
          })}
          {drawn.filter((e) => isConceptEdge(e.kind) && proposedEdge(e)).map((e) => {
            const g = chartEdge(e, rect(e.from)!, rect(e.to)!);
            return <ProposalButtons x={(g.start.x + g.end.x) / 2 + 8} y={(g.start.y + g.end.y) / 2 - 20} pr={proposedEdge(e)!} items={items} onDecide={decide} />;
          })}
        </g>
      )}
    </>
  );
}
