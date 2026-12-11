import { EDGE_KINDS } from "./support";

/** The arrowheads and the tiles the chart's lines and boxes refer to. */
export function ChartDefs() {
  return (
    <defs>
      {(["write", "read"] as const).map((k) => (
        <marker id={`fc-arrow-${k}`} class={`fc-${k}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M0 0L10 5L0 10z" class="fc-arrowhead" />
        </marker>
      ))}
      <pattern id="fc-tiles" width="8" height="8" patternUnits="userSpaceOnUse"><path class="fc-tileline" d="M8 0H0V8" /></pattern>
      {EDGE_KINDS.map((k) => (
        <marker id={`fc-arrow-${k}`} class={`fc-e-${k}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M0 0L10 5L0 10z" class="fc-arrowhead" />
        </marker>
      ))}
    </defs>
  );
}
