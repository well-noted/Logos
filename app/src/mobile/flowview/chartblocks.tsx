import { conceptKindOf } from "../../flow/shapes";
import { AGENT_HEADER, clip, subtitle, Sparkline, ConceptShape } from "./support";
import { type FlowViewCtx } from "./context";

/** The blocks of the chart: the concept chart's shapes, and the blocks read from the code. */
export function ChartBlocks({ c }: { c: FlowViewCtx }) {
  const { selected, dragging, d, proposedBlock, chart, byId, vars, top, near, runningIds, conceptRunning, shownValue, drawRows } = c;
  return (
    <>
      {top.map((b) => {
        const dim = near && !near.out.has(b.id);
        const ck = conceptKindOf(b);
        if (ck) {
          const cv = b.code ? shownValue(b.code) : undefined;
          const pr = proposedBlock(b.id);
          return (
            <g data-block={b.id} class={`fc-block fc-cblock fc-ck-${ck}${selected === b.id ? " selected" : ""}${dragging === b.id ? " dragging" : ""}${dim ? " dim" : ""}${conceptRunning(b) ? " running" : ""}${b.code ? " built" : ""}${pr ? ` proposal proposal-${pr.status}` : ""}`}
              style={chart.colors?.[ck] ? { "--fc-c": chart.colors[ck] } : undefined} transform={`translate(${b.x} ${b.y})`}>
              {ck === "agent" ? (
                <>
                  <rect class="fc-cshape" width={b.width} height={b.height} rx="4" />
                  <path class="fc-ctitle" d={`M0 0H${b.width}V${AGENT_HEADER}H0Z`} />
                  <text class="fc-cname" x="10" y="20">{clip(b.name, 18)}</text>
                  <text class="fc-ckind" x={b.width - 8} y="20" text-anchor="end">{cv ? `now ${cv.text}` : "agent type"}</text>
                  {drawRows(b, vars.get(b.id) ?? [])}
                </>
              ) : <ConceptShape b={b} kind={ck} chart={chart} d={d} value={cv?.text} run={b.code ? byId.get(b.code)?.entry : undefined}
                proc={b.code?.startsWith("proc:") ? byId.get(b.code)?.name : undefined} />}
              {b.warning && <g class="fc-warnmark" transform={`translate(${b.width} 0)`}><circle r="8" /><text y="4" text-anchor="middle">!</text></g>}
            </g>
          );
        }
        const fixed = b.id === "agent:PATCHES" ? " fc-patches" : b.id === "agent:OBSERVER" ? " fc-globals" : "";
        const val = shownValue(b.id);
        return (
          <g data-block={b.id} class={`fc-block fc-${b.kind}${fixed}${b.state === "planned" ? " planned" : ""}${b.entry ? " entry" : ""}${selected === b.id ? " selected" : ""}${dragging === b.id ? " dragging" : ""}${dim && !runningIds.has(b.id) ? " dim" : ""}${runningIds.has(b.id) ? " running" : ""}`}
            transform={`translate(${b.x} ${b.y})`}>
            <rect class="fc-box" width={b.width} height={b.height} rx={b.kind === "process" || b.kind === "reporter" ? 6 : b.kind === "data" ? 2 : 4} />
            {b.kind === "agent" ? (
              <>
                {fixed === " fc-globals" && <rect class="fc-inner" x="3" y="3" width={b.width - 6} height={b.height - 6} rx="2" />}
                <rect class="fc-head" width={b.width} height={AGENT_HEADER} rx="4" />
                {fixed === " fc-patches" && <rect class="fc-tiles" width={b.width} height={AGENT_HEADER} rx="4" fill="url(#fc-tiles)" />}
                <text class="fc-name" x="10" y="20">{clip(b.name, 16)}</text>
                {val ? (
                  <>
                    <Sparkline data={val.history} x={b.width - 96} y={9} w={40} h={14} />
                    <text class="fc-value" x={b.width - 8} y="20" text-anchor="end">{clip(val.text, 8)}</text>
                  </>
                ) : !fixed && <text class="fc-kind" x={b.width - 8} y="20" text-anchor="end">agents</text>}
                {drawRows(b, vars.get(b.id) ?? [])}
              </>
            ) : (
              <>
                <text class="fc-name" x="10" y="16">{clip(b.name, 21)}</text>
                {val ? (
                  <>
                    <text class="fc-value" x="10" y="30">{clip(val.text, 12)}</text>
                    <Sparkline data={val.history} x={b.width - 70} y={20} w={60} h={12} />
                  </>
                ) : <text class="fc-kind" x="10" y="29">{subtitle(b, d)}</text>}
              </>
            )}
            {b.note && <circle class="fc-notemark" cx={b.width - 7} cy={7} r="3" />}
            {b.warning && <g class="fc-warnmark" transform={`translate(${b.width} 0)`}><circle r="8" /><text y="4" text-anchor="middle">!</text></g>}
          </g>
        );
      })}
    </>
  );
}
