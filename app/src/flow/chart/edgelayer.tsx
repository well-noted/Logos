import { endText } from "../loop";
import { beforeEnd, edgeSlider, edgeValue, isConceptEdge } from "../shapes";
import { MarkGlyph } from "../concept";
import { edgeKey } from "../proposals";
import { proposalTitle, clip, edgePath, edgeTitle } from "./helpers";
import { SignBadge } from "./marks";
import { type FlowCtx } from "./context";

/** The lines of the diagram: the model's calls, reads and writes, the concept chart's lines, and the time step's loop. */
export function EdgeLayer({ c }: { c: FlowCtx }) {
  const {
    view, items, d, proposedEdge, fl, setSelected, selEdge, setSelEdge, setFocusEdge, host, chart, byId, kindOfId, rect, near,
    isRunningEdge, drawn, chartEdge, loop, routes, feedback
  } = c;
  return (
    <g class="fc-edges">
      {drawn.map((e, i) => {
        const a = rect(e.from)!, b = rect(e.to)!;
        const dim = near && !(near.ids.has(e.from) || near.ids.has(e.to));
        const rt = routes.get(String(i));
        const fb = feedback.get(String(i));
        // A routed line: solid when a step changes a state, dashed when a value is used.
        const how = rt ? ` fc-route ${rt.write ? "fc-write" : "fc-read"}` : "";
        const arrow = rt ? `url(#fc-arrow-${rt.write ? "write" : "read"})` : `url(#fc-arrow-${e.kind})`;
        if (isConceptEdge(e.kind)) {
          const cg = chartEdge(e, a, b);
          const g = rt ? { ...cg, d: rt.d, end: rt.end } : fb ? { ...cg, d: fb.d, end: fb.end } : cg;
          const on = selEdge?.from === e.from && selEdge.to === e.to;
          const pe = proposedEdge(e);
          return (
            <g class={`fc-cedge${on ? " selected" : ""}${dim && !on ? " dim" : ""}${pe ? ` proposal proposal-${pe.status}` : ""}${fl?.edges.includes(edgeKey(e.from, e.to)) ? " flash" : ""}`}>
              <path class={`fc-edge fc-e-${e.kind}${how}`} d={g.d} marker-end={arrow} />
              <path class="fc-edgehit" data-screen-only d={g.d}
                onPointerDown={(ev) => {
                  ev.stopPropagation();
                  // An edge only a proposal adds is approved or dismissed, not edited.
                  if (pe?.status === "added") return;
                  setSelected(null); setSelEdge({ from: e.from, to: e.to }); setFocusEdge(null); host.current?.focus();
                }}>
                <title>{edgeTitle(e, byId, d)}{pe ? `\n${proposalTitle(pe, items, view?.proposals?.by)}` : ""}</title>
              </path>
              {(e.kind === "yes" || e.kind === "no") && <text class={`fc-elabel fc-e-${e.kind}`} x={g.start.x + 6} y={g.start.y + 4}>{e.kind}</text>}
              {e.kind === "outcome" && (() => {
                // The answer beside where its line leaves the diamond, on the line's outer side.
                const left = g.start.x < a.x + a.w / 2 - 1;
                return <text class="fc-elabel fc-e-outcome" text-anchor={left ? "end" : "start"} x={g.start.x + (left ? -4 : 4)} y={g.start.y + 10}>{e.label}</text>;
              })()}
              {e.sign && (() => {
                const at = rt ? rt.mark ?? beforeEnd(rt.d, 18) ?? rt.end : fb ? fb.mark ?? fb.end : g.end;
                return <SignBadge sign={e.sign} x={at.x} y={at.y} />;
              })()}
              {edgeValue(kindOfId, e) && edgeSlider(e, chart) && (
                <MarkGlyph mark="slider" badge x={g.end.x + (e.sign ? 20 : 6)} y={g.end.y - 15}
                  title={`Its ${edgeValue(kindOfId, e)} is a slider on the Interface`} />
              )}
            </g>
          );
        }
        return (
          <path class={`fc-edge fc-e-${e.kind}${how}${e.conditional ? " cond" : ""}${e.planned ? " planned" : ""}${dim && !isRunningEdge(e) ? " dim" : ""}${isRunningEdge(e) ? " running" : ""}`}
            d={rt?.d ?? edgePath(a, b)} marker-end={arrow}>
            <title>{edgeTitle(e, byId, d)}</title>
          </path>
        );
      })}
      {loop && (
        <g class="fc-loop">
          {loop.into.map((l) => <path class="fc-edge fc-e-leadsTo" d={l.d} marker-end="url(#fc-arrow-leadsTo)"><title>go runs this first each {chart.timeUnit}</title></path>)}
          {loop.back.map((l, i) => (
            <>
              <path class="fc-edge fc-e-leadsTo fc-loopback" d={l.d} marker-end="url(#fc-arrow-leadsTo)">
                <title>{`Then the next ${chart.timeUnit}: go runs the sequence again`}</title>
              </path>
              {loop.last[i].branch && <text class={`fc-elabel fc-e-${loop.last[i].branch}`} x={l.start[0] - 22} y={l.start[1] - 4}>{loop.last[i].branch}</text>}
            </>
          ))}
          {loop.back.length > 0 && <text class="fc-looplabel" x={loop.label[0]} y={loop.label[1]}>next {chart.timeUnit}</text>}
          {loop.end && (
            <g class="fc-runend">
              {/* Each part of the end condition, in turn: "no" is the next time step, back in go. */}
              {loop.end.diamonds.map((q, i) => (
                <>
                  <path class="fc-edge fc-e-leadsTo fc-loopback" d={q.no} marker-end="url(#fc-arrow-leadsTo)" />
                  <path class="fc-edge fc-e-yes" d={q.yes} marker-end="url(#fc-arrow-leadsTo)" />
                  <polygon class="fc-runend-shape" points={q.shape} />
                  <text class="fc-runend-q" x={q.center[0]} y={q.center[1] + 4} text-anchor="middle">{clip(loop.asks.questions[i], 20)}<title>{loop.asks.questions[i]}</title></text>
                  <text class="fc-elabel fc-e-no" x={q.noLabel[0]} y={q.noLabel[1]}>no</text>
                  <text class="fc-elabel fc-e-yes" x={q.yesLabel[0]} y={q.yesLabel[1]}>yes</text>
                </>
              ))}
              <rect class="fc-runend-stop" x={loop.end.finish[0] - 36} y={loop.end.finish[1]} width="72" height="24" rx="12" />
              <text class="fc-runend-q" x={loop.end.finish[0]} y={loop.end.finish[1] + 16} text-anchor="middle">End</text>
              {loop.asks.notes.map((n, i) => (
                <text class="fc-runend-why" x={loop.end!.note[0]} y={loop.end!.note[1] + 14 * i} text-anchor="end">{n}</text>
              ))}
              <title>{`The run ends ${loop.ends.map((e) => endText(e, view?.tickUnit ?? chart.timeUnit, true, chart.timeUnit)).join("; or ")}`}</title>
            </g>
          )}
        </g>
      )}
    </g>
  );
}
