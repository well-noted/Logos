import { Sparkline } from "../live";
import { MARK_LABEL, blockMark, conceptKindOf } from "../shapes";
import { MarkGlyph, colorStyle } from "../concept";
import { type Block, AGENT_HEADER, ROW_HEIGHT, linkKey } from "../types";
import { proposalTitle, clip } from "./helpers";
import { type FlowCtx } from "./context";

export function drawRows(c: FlowCtx, b: Block, rows: Block[]) {
  const { view, items, proposedBlock, fl, selected, select, setSetting, setRenaming, chart, shownValue, setBy, onHandleDown } = c;
  /** A container's rows: its variables, and the chart's states it owns, each with its marks and
   * value; a state's row can be selected, renamed and joined like a block. */
  return rows.map((v, i) => {
    const state = conceptKindOf(v) === "state";
    const vv = shownValue(v.code ?? v.id);
    const pr = proposedBlock(v.id);
    const added = pr?.status === "added";
    const sets = setBy(v);
    // A slider is said by the badge; varying at random keeps its mark.
    const mark = state && blockMark(v) !== "slider" ? blockMark(v) : null;
    return (
      <g class={`fc-row${state ? " fc-srow" : ""}${v.behavior ? " fc-behavior" : ""}${selected === v.id ? " selected" : ""}${v.state === "planned" ? " planned" : ""}${pr ? ` proposal proposal-${pr.status}` : ""}${fl?.blocks.includes(v.id) ? " flash" : ""}`}
        style={state ? colorStyle(chart, "state") : undefined} transform={`translate(0 ${AGENT_HEADER + ROW_HEIGHT * i})`}
        onPointerDown={(e) => {
          e.stopPropagation();
          setSetting(null);
          if (state && !added && linkKey(e)) { onHandleDown(e as unknown as PointerEvent, v.id); return; }
          select(v.id);
        }}
        onDblClick={(e) => { e.stopPropagation(); if (state && !added) { select(v.id); setRenaming(v.id); } }}>
        {pr && <title>{proposalTitle(pr, items, view?.proposals?.by)}</title>}
        <rect width={b.width} height={ROW_HEIGHT} class="fc-rowbg" />
        {state && <rect class="fc-rowmark" width="4" height={ROW_HEIGHT} />}
        <text class={state ? "fc-sname" : "fc-var"} x="12" y="15">{clip(v.name, vv ? 13 : sets ? 15 : mark ? 19 : 22)}<title>{v.name}{v.description ? `\n${v.description}` : ""}</title></text>
        {sets && !vv && (
          <g class={`fc-sets fc-sets-${sets.kind}`} transform={`translate(${b.width - (state && v.code ? 76 : 54)} 4)`}>
            <rect width="46" height="14" rx="7" />
            <text x="23" y="10.5" text-anchor="middle">{sets.kind}</text>
            <title>{sets.title}</title>
          </g>
        )}
        {mark && <MarkGlyph mark={mark} x={b.width - (v.code ? 44 : 22) - (sets ? 50 : 0)} y={6}
          title={mark === "slider" ? "Its starting value: a slider on the Interface" : MARK_LABEL.random} />}
        {state && v.code && !vv && <text class="fc-codemark" data-screen-only x={b.width - 8} y="15" text-anchor="end">{"</>"}<title>Built into the code</title></text>}
        {vv && <Sparkline data={vv.history} x={b.width - 92} y={5} w={36} h={12} />}
        {vv && <text class="fc-value" x={b.width - 8} y="15" text-anchor="end">{clip(vv.text, 8)}<title>{`${v.name}: ${vv.text}`}</title></text>}
        {state && !added && (
          <circle class="fc-handle" data-screen-only cx={b.width} cy={ROW_HEIGHT / 2} r="5" onPointerDown={(e) => onHandleDown(e as unknown as PointerEvent, v.id)}>
            <title>Drag to a process, a decision or another state to join them</title>
          </circle>
        )}
      </g>
    );
  });
}
