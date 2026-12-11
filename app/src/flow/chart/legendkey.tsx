import { LegendEntry } from "./marks";
import { type FlowCtx } from "./context";

/** The key of shapes and lines, in the corner of the canvas. */
export function LegendKey({ c }: { c: FlowCtx }) {
  const { legendRef, chart, legend, keyOpen } = c;
  return (
    <>
      {legend && legend.items.length > 0 && (
        // Folded, it is still drawn out of sight, so export has it.
        <svg class="fc-legend" width={legend.width + 16} height={legend.height + 8} aria-hidden="true" style={keyOpen ? undefined : { visibility: "hidden" }}>
          <g ref={legendRef} transform="translate(8 4)">
            {legend.items.map((it) => <LegendEntry it={it} chart={chart} />)}
          </g>
        </svg>
      )}
    </>
  );
}
