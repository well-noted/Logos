import { SETUP_W, SetupBox } from "../../flow/setupbox";
import { ChartDefs } from "./chartdefs";
import { ChartEdges } from "./chartedges";
import { ChartBlocks } from "./chartblocks";
import { type FlowViewCtx } from "./context";

/** The canvas a finger moves: the drawing, panned and zoomed, and its zoom readout. */
export function ChartCanvas({ c }: { c: FlowViewCtx }) {
  const {
    zoom, panX, panY, host, setMoved, setDragging, pointers, gesture, d, byId, conceptView, entryId, top, rect, laneHeads, stopHold,
    onDown, onMove, onUp
  } = c;
  return (
    <div class="fc-canvas" ref={host} onPointerDown={(e) => onDown(e as unknown as PointerEvent)}
      onPointerMove={(e) => onMove(e as unknown as PointerEvent)} onPointerUp={(e) => onUp(e as unknown as PointerEvent)}
      onPointerCancel={(e) => {
        pointers.current.delete(e.pointerId);
        stopHold();
        const g = gesture.current;
        g.moved = true;
        if (g.drag) { setMoved((m) => { const { [g.drag!.id]: _, ...rest } = m; return rest; }); g.drag = null; setDragging(null); }
      }}
      onContextMenu={(e) => e.preventDefault()}>
      {top.length === 0 && <p class="fc-empty muted">This model has no declarations or procedures yet.</p>}
      <svg class="fc-svg" role="img" aria-label="Flowchart">
        <ChartDefs />
        <g transform={`translate(${panX} ${panY}) scale(${zoom})`}>
          {!conceptView && laneHeads.map((h) => <text class="fc-lane" x={h.x} y={h.y}>{h.label}</text>)}
          <ChartEdges c={c} />
          <ChartBlocks c={c} />
          {conceptView && d.setup && entryId && rect(entryId) && (() => {
            const g = rect(entryId)!;
            return <SetupBox view={d.setup} x={g.x - SETUP_W - 60} y={g.y} nameOf={(o) => byId.get(o)?.name ?? o.replace(/^agent:/, "").toLowerCase()} />;
          })()}
        </g>
      </svg>
      <span class="fc-zoom muted small" aria-live="polite">{Math.round(zoom * 100)}%</span>
    </div>
  );
}
