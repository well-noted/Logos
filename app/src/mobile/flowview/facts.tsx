import { type Block } from "../../flow/types";
import { conceptKindOf } from "../../flow/shapes";
import { AGENT_HEADER, ROW_HEIGHT, clip, Sparkline } from "./support";
import { type Base } from "./context";

/** Worked out each time the chart is drawn: how a variable's row looks, the block selected, and what the proposals allow. */
export function flowViewFacts(c: Pick<Base, "level" | "data" | "selected" | "proposedBlock" | "byId" | "shownValue">) {
  const { level, data, selected, proposedBlock, byId, shownValue } = c;
  // ---- drawing -----------------------------------------------------------------------------
  const drawRows = (b: Block, rows: Block[]) => rows.map((v, i) => {
    const state = conceptKindOf(v) === "state";
    const vv = shownValue(v.code ?? v.id);
    const pr = proposedBlock(v.id);
    return (
      <g data-block={v.id} class={`fc-row${state ? " fc-srow" : ""}${v.behavior ? " fc-behavior" : ""}${selected === v.id ? " selected" : ""}${v.state === "planned" ? " planned" : ""}${pr ? ` proposal proposal-${pr.status}` : ""}`}
        transform={`translate(0 ${AGENT_HEADER + ROW_HEIGHT * i})`}>
        <rect width={b.width} height={ROW_HEIGHT} class="fc-rowbg" />
        {state && <rect class="fc-rowmark" width="4" height={ROW_HEIGHT} />}
        <text class={state ? "fc-sname" : "fc-var"} x="12" y="15">{clip(v.name, vv ? 13 : 22)}</text>
        {vv && <Sparkline data={vv.history} x={b.width - 92} y={5} w={36} h={12} />}
        {vv && <text class="fc-value" x={b.width - 8} y="15" text-anchor="end">{clip(vv.text, 8)}</text>}
      </g>
    );
  });

  const sel = selected ? byId.get(selected) : undefined;

  const waiting = data.proposals;

  const canWatch = level !== "view";
  return { drawRows, sel, waiting, canWatch };
}
