import { conceptEdge, isConceptEdge } from "../../flow/shapes";
import { clip, edgePath } from "./support";
import { type FlowViewCtx } from "./context";

/** The lines of the chart, and the time step's loop with the run's end. */
export function ChartEdges({ c }: { c: FlowViewCtx }) {
  const { proposedEdge, chart, rect, near, isRunningEdge, drawn, loop, routes } = c;
  return (
    <g class="fc-edges">
      {drawn.map((e, i) => {
        const a = rect(e.from)!, b = rect(e.to)!;
        const dim = near && !(near.ids.has(e.from) || near.ids.has(e.to));
        const rt = routes.get(String(i));
        const how = rt ? ` fc-route ${rt.write ? "fc-write" : "fc-read"}` : "";
        const arrow = rt ? `url(#fc-arrow-${rt.write ? "write" : "read"})` : `url(#fc-arrow-${e.kind})`;
        if (isConceptEdge(e.kind)) {
          const cg = conceptEdge(a, b, chart.direction, e.kind === "yes" || e.kind === "no");
          const g = rt ? { ...cg, d: rt.d, end: rt.end } : cg;
          const pe = proposedEdge(e);
          return (
            <g class={`fc-cedge${dim ? " dim" : ""}${pe ? ` proposal proposal-${pe.status}` : ""}`}>
              <path class={`fc-edge fc-e-${e.kind}${how}`} d={g.d} marker-end={arrow} />
              {(e.kind === "yes" || e.kind === "no") && <text class={`fc-elabel fc-e-${e.kind}`} x={g.start.x + 6} y={g.start.y + 4}>{e.kind}</text>}
              {e.sign && <text class="fc-esign fc-e-influences" x={g.end.x + 6} y={g.end.y - 4}>{e.sign === "+" ? "+" : "−"}</text>}
            </g>
          );
        }
        return (
          <path class={`fc-edge fc-e-${e.kind}${how}${e.conditional ? " cond" : ""}${e.planned ? " planned" : ""}${dim && !isRunningEdge(e) ? " dim" : ""}${isRunningEdge(e) ? " running" : ""}`}
            d={rt?.d ?? edgePath(a, b)} marker-end={arrow} />
        );
      })}
      {loop && (
        <g class="fc-loop">
          {loop.into.map((l) => <path class="fc-edge fc-e-leadsTo" d={l.d} marker-end="url(#fc-arrow-leadsTo)" />)}
          {loop.back.map((l, i) => (
            <>
              <path class="fc-edge fc-e-leadsTo fc-loopback" d={l.d} marker-end="url(#fc-arrow-leadsTo)" />
              {loop.last[i].branch && <text class={`fc-elabel fc-e-${loop.last[i].branch}`} x={l.start[0] - 22} y={l.start[1] - 4}>{loop.last[i].branch}</text>}
            </>
          ))}
          {loop.back.length > 0 && <text class="fc-looplabel" x={loop.label[0]} y={loop.label[1]}>next {chart.timeUnit}</text>}
          {loop.end && (
            <g class="fc-runend">
              {loop.end.diamonds.map((q, i) => (
                <>
                  <path class="fc-edge fc-e-leadsTo fc-loopback" d={q.no} marker-end="url(#fc-arrow-leadsTo)" />
                  <path class="fc-edge fc-e-yes" d={q.yes} marker-end="url(#fc-arrow-leadsTo)" />
                  <polygon class="fc-runend-shape" points={q.shape} />
                  <text class="fc-runend-q" x={q.center[0]} y={q.center[1] + 4} text-anchor="middle">{clip(loop.asks.questions[i], 20)}</text>
                  <text class="fc-elabel fc-e-no" x={q.noLabel[0]} y={q.noLabel[1]}>no</text>
                  <text class="fc-elabel fc-e-yes" x={q.yesLabel[0]} y={q.yesLabel[1]}>yes</text>
                </>
              ))}
              <rect class="fc-runend-stop" x={loop.end.finish[0] - 36} y={loop.end.finish[1]} width="72" height="24" rx="12" />
              <text class="fc-runend-q" x={loop.end.finish[0]} y={loop.end.finish[1] + 16} text-anchor="middle">End</text>
              {loop.asks.notes.map((n, i) => (
                <text class="fc-runend-why" x={loop.end!.note[0]} y={loop.end!.note[1] + 14 * i} text-anchor="end">{n}</text>
              ))}
            </g>
          )}
        </g>
      )}
    </g>
  );
}
