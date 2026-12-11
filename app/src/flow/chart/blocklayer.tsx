import { Sparkline } from "../live";
import { CONCEPT_LABEL, MARK_LABEL, blockMark, conceptKindOf } from "../shapes";
import { ConceptShape, MarkGlyph, colorStyle } from "../concept";
import { NoteHandles } from "../textui";
import { AGENT_HEADER, KIND_LABEL, openLocation } from "../types";
import { proposalTitle, clip, subtitle } from "./helpers";
import { WarnMark } from "./marks";
import { drawRows } from "./rows";
import { type FlowCtx } from "./context";

/** The blocks of the diagram: the concept chart's shapes, and the blocks read from the code. */
export function BlockLayer({ c }: { c: FlowCtx }) {
  const {
    view, items, d, proposedBlock, fl, selected, setSelected, picked, setPicked, select, setRenaming, noteEdit, setBlockMenu, zoom, host,
    chart, byId, vars, top, pos, hasCode, hasConcepts, isFlowStep, near, runningIds, shownValue, startsRow, conceptRunning, editNote,
    styleNote, onHandleDown, onPointerDown
  } = c;
  return (
    <>
      {top.map((b) => {
        const p = pos(b);
        const dim = near && !near.out.has(b.id);
        const ck = conceptKindOf(b);
        if (ck) {
          const cv = b.code ? shownValue(b.code) : undefined;
          const pr = proposedBlock(b.id);
          const added = pr?.status === "added";
          return (
            <g class={`fc-block fc-cblock fc-ck-${ck}${selected === b.id ? " selected" : ""}${picked.includes(b.id) ? " picked" : ""}${dim ? " dim" : ""}${conceptRunning(b) ? " running" : ""}${b.code ? " built" : ""}${pr ? ` proposal proposal-${pr.status}` : ""}${fl?.blocks.includes(b.id) ? " flash" : ""}`} style={colorStyle(chart, ck)}
              transform={`translate(${p.x} ${p.y})`} tabIndex={0} role="button"
              aria-label={`${pr ? `Proposed: ${pr.status === "added" ? "new" : pr.status === "removed" ? "to remove" : "changed"} ` : ""}${CONCEPT_LABEL[ck]} ${b.name}`} aria-pressed={selected === b.id}
              onPointerDown={(e) => { if (added) e.stopPropagation(); else onPointerDown(e as unknown as PointerEvent, b.id); }}
              onDblClick={(e) => { e.stopPropagation(); if (added) return; if (ck === "note") { editNote(b); return; } select(b.id); setRenaming(b.id); }}
              onContextMenu={(e) => {
                // A right-click on a step opens what can be done with it, or with the steps picked.
                e.preventDefault();
                e.stopPropagation();
                if (added || !isFlowStep(b)) return;
                if (!picked.includes(b.id)) { setPicked([]); select(b.id); }
                const r = host.current!.getBoundingClientRect();
                setBlockMenu({ left: e.clientX - r.left, top: e.clientY - r.top });
              }}
              onKeyDown={(e) => {
                if (added) return;
                if ((e.key === "Enter" || e.key === " ") && selected !== b.id) { e.preventDefault(); e.stopPropagation(); select(b.id); }
              }}>
              {pr && <title>{proposalTitle(pr, items, view?.proposals?.by)}</title>}
              {ck === "agent" ? (
                // An agent type is a container: its states are its rows.
                <>
                  <rect class="fc-cshape" width={b.width} height={b.height} rx="4" />
                  <path class="fc-ctitle" d={`M0 0H${b.width}V${AGENT_HEADER}H0Z`} />
                  <text class="fc-cname" x="10" y="20">{clip(b.name, 18)}<title>{b.name}{b.description ? `\n${b.description}` : ""}</title></text>
                  <text class="fc-ckind" x={b.width - 8} y="20" text-anchor="end">{cv ? `now ${cv.text}` : "agent type"}</text>
                  {drawRows(c, b, vars.get(b.id) ?? [])}
                </>
              ) : <ConceptShape b={b} kind={ck} chart={chart} d={d!} value={cv?.text} run={b.code ? byId.get(b.code)?.entry : undefined}
                proc={b.code?.startsWith("proc:") ? byId.get(b.code)?.name : undefined} />}
              {blockMark(b) && (
                <MarkGlyph mark={blockMark(b)!} badge x={-5} y={-5}
                  title={blockMark(b) === "slider" ? `${ck === "agent" ? "How many there are at the start" : "Its starting value"}: a slider on the Interface` : MARK_LABEL.random} />
              )}
              {b.code && <text class="fc-codemark" data-screen-only x={b.width - 6} y={11} text-anchor="end">{"</>"}<title>Built into the code</title></text>}
              <WarnMark b={b} />
              {ck === "note" && selected === b.id && picked.length < 2 && !pr && !noteEdit && <NoteHandles b={b} zoom={zoom} onStyle={(s) => styleNote(b.id, s)} />}
              {ck !== "note" && !added && ([[b.width, ck === "agent" ? AGENT_HEADER / 2 : b.height / 2], [b.width / 2, b.height]] as const).map(([cx, cy]) => (
                <circle class="fc-handle" data-screen-only cx={cx} cy={cy} r="6" onPointerDown={(e) => onHandleDown(e as unknown as PointerEvent, b.id)}>
                  <title>Drag to another block to join them, or to empty space to add one</title>
                </circle>
              ))}
            </g>
          );
        }
        const fixed = b.id === "agent:PATCHES" ? " fc-patches" : b.id === "agent:OBSERVER" ? " fc-globals" : "";
        const cls = `fc-block fc-${b.kind}${fixed}${b.state === "planned" ? " planned" : ""}${b.entry ? " entry" : ""}${selected === b.id ? " selected" : ""}${picked.includes(b.id) ? " picked" : ""}${dim && !runningIds.has(b.id) ? " dim" : ""}${b.hidden ? " hidden" : ""}${runningIds.has(b.id) ? " running" : ""}`;
        const val = shownValue(b.id);
        const rows = b.kind === "agent" ? vars.get(b.id) ?? [] : [];
        return (
          <g class={cls} transform={`translate(${p.x} ${p.y})`} tabIndex={0} role="button"
            aria-label={`${KIND_LABEL[b.kind]} ${b.name}`} aria-pressed={selected === b.id}
            onPointerDown={(e) => onPointerDown(e as unknown as PointerEvent, b.id)}
            onDblClick={() => b.location && openLocation(b.location)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") { e.preventDefault(); setSelected(b.id); }
              if (e.key === "Escape") setSelected(null);
            }}>
            <rect class="fc-box" width={b.width} height={b.height} rx={b.kind === "process" || b.kind === "reporter" ? 6 : b.kind === "data" ? 2 : 4} />
            {b.kind === "agent" ? (
              <>
                {/* Globals have a double outline; patches a tiled title. */}
                {fixed === " fc-globals" && <rect class="fc-inner" x="3" y="3" width={b.width - 6} height={b.height - 6} rx="2" />}
                <rect class="fc-head" width={b.width} height={AGENT_HEADER} rx="4" />
                {fixed === " fc-patches" && <rect class="fc-tiles" width={b.width} height={AGENT_HEADER} rx="4" fill="url(#fc-tiles)" />}
                <text class="fc-name" x="10" y="20">{clip(b.name, 16)}<title>{b.name}</title></text>
                {val ? (
                  <>
                    <Sparkline data={val.history} x={b.width - 96} y={9} w={40} h={14} />
                    <text class="fc-value" x={b.width - 8} y="20" text-anchor="end">{clip(val.text, 8)}<title>{`count ${b.name}: ${val.text}`}</title></text>
                  </>
                ) : !fixed && (
                  <text class="fc-kind" x={b.width - 8} y="20" text-anchor="end">agents</text>
                )}
                {drawRows(c, b, rows)}
                <WarnMark b={b} />
              </>
            ) : (
              <>
                <text class="fc-name" x="10" y="16">{clip(b.name, 21)}<title>{b.name}</title></text>
                {val ? (
                  <>
                    <text class="fc-value" x="10" y="30">{clip(val.text, 12)}<title>{val.text}</title></text>
                    <Sparkline data={val.history} x={b.width - 70} y={20} w={60} h={12} />
                  </>
                ) : <text class="fc-kind" x="10" y="29">{startsRow(b) ? clip(`sets ${startsRow(b)} at the start`, 30) : subtitle(b, d)}</text>}
              </>
            )}
            {b.note && <circle class="fc-notemark" cx={b.width - 7} cy={7} r="3"><title>{b.note}</title></circle>}
            {fixed && (hasConcepts || !hasCode) && ([[b.width, AGENT_HEADER / 2], [b.width / 2, b.height]] as const).map(([cx, cy]) => (
              <circle class="fc-handle" data-screen-only cx={cx} cy={cy} r="6" onPointerDown={(e) => onHandleDown(e as unknown as PointerEvent, b.id)}>
                <title>{`Drag to a state, process or decision to make it belong to ${b.name}, or to empty space to add a state`}</title>
              </circle>
            ))}
            {b.kind === "process" && b.state === "bound" && (
              <circle class="fc-handle" data-screen-only cx={b.width} cy={b.height / 2} r="6" onPointerDown={(e) => onHandleDown(e as unknown as PointerEvent, b.id)}>
                <title>{`Drag to a step for ${b.name} to run it, or to patches, globals or an agent type to set one of its variables in ${b.name}`}</title>
              </circle>
            )}
          </g>
        );
      })}
    </>
  );
}
