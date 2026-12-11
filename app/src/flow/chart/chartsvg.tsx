import { type EdgeKind, EDGE_LABEL } from "../types";
import { EdgeLayer } from "./edgelayer";
import { BlockLayer } from "./blocklayer";
import { CanvasExtras } from "./canvasextras";
import { GripLayer } from "./griplayer";
import { type FlowCtx } from "./context";

/** The drawing itself: marker and tile definitions, and the diagram's layers, panned and zoomed. */
export function ChartSvg({ c }: { c: FlowCtx }) {
  const { connecting, zoom, pan, svgRef, contentRef, conceptView, rect, laneHeads, m } = c;
  return (
    <svg class="fc-svg" ref={svgRef} role="img" aria-label={`Flowchart of ${m.name}`}>
      <defs>
        {(["write", "read"] as const).map((k) => (
          <marker id={`fc-arrow-${k}`} class={`fc-${k}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
            <path d="M0 0L10 5L0 10z" class="fc-arrowhead" />
          </marker>
        ))}
        <pattern id="fc-tiles" width="8" height="8" patternUnits="userSpaceOnUse">
          <path class="fc-tileline" d="M8 0H0V8" />
        </pattern>
        {(Object.keys(EDGE_LABEL) as EdgeKind[]).map((k) => (
          <marker id={`fc-arrow-${k}`} class={`fc-e-${k}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
            <path d="M0 0L10 5L0 10z" class="fc-arrowhead" />
          </marker>
        ))}
      </defs>
      <g ref={contentRef} transform={`translate(${pan.x} ${pan.y}) scale(${zoom})`}>
        {!conceptView && laneHeads.map((h) => <text class="fc-lane" x={h.x} y={h.y}>{h.label}</text>)}
        <EdgeLayer c={c} />
        {connecting && (() => {
          const a = rect(connecting.from);
          return a ? <path class="fc-edge fc-connecting" data-screen-only d={`M${a.x + a.w / 2} ${a.y + a.h / 2}L${connecting.x} ${connecting.y}`} /> : null;
        })()}
        <BlockLayer c={c} />
        <CanvasExtras c={c} />
        <GripLayer c={c} />
      </g>
    </svg>
  );
}
