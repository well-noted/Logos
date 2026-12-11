import { nearestSide, pathEnds, SIDES, sidePoint, conceptKindOf, isConceptEdge } from "../shapes";
import { type FlowCtx } from "./context";

/** With Ctrl held, the grips at each end of a chart line, to drag the end to another side or block. */
export function GripLayer({ c }: { c: FlowCtx }) {
  const { proposedEdge, endDrag, zoom, conceptView, rect, drawn, chartEdge, routes, feedback, linking, onGripDown, lineTargetAt } = c;
  return (
    <>
      {(linking || endDrag) && conceptView && (() => {
        // With Ctrl held, each end of a chart line can be dragged to another side or block:
        // over the blocks, so the grip takes the press.
        const lines = drawn.flatMap((e, i) => {
          if (!isConceptEdge(e.kind) || proposedEdge(e)?.status === "added") return [];
          const rt = routes.get(String(i)), fb = feedback.get(String(i));
          const ends = pathEnds(rt?.d ?? fb?.d ?? chartEdge(e, rect(e.from)!, rect(e.to)!).d);
          return ends ? [{ e, ends }] : [];
        });
        const dragged = endDrag && lines.find((l) => l.e.from === endDrag.from && l.e.to === endDrag.to);
        const over = endDrag ? lineTargetAt(endDrag) : undefined;
        const overRect = over && conceptKindOf(over) && !["note", "agent"].includes(conceptKindOf(over)!) ? rect(over.id) : null;
        const near = overRect && endDrag ? nearestSide(overRect, endDrag, 22 / zoom) : null;
        return (
          <g class="fc-grips" data-screen-only>
            {dragged && endDrag && (() => {
              const fixed = endDrag.end === "from" ? dragged.ends.to : dragged.ends.from;
              return <path class="fc-edge fc-connecting" d={`M${fixed.x} ${fixed.y}L${endDrag.x} ${endDrag.y}`} />;
            })()}
            {overRect && SIDES.map((sd) => {
              const q = sidePoint(overRect, sd);
              return <circle class={`fc-port${sd === near ? " near" : ""}`} cx={q.x} cy={q.y} r={6 / Math.max(zoom, 0.5)} />;
            })}
            {!endDrag && lines.flatMap(({ e, ends }) => (["from", "to"] as const).map((end) => (
              <circle class="fc-endgrip" cx={ends[end].x} cy={ends[end].y} r={6 / Math.max(zoom, 0.5)}
                onPointerDown={(ev) => onGripDown(ev as unknown as PointerEvent, e, end)}>
                <title>Drag to another side of the block, or to another block, to join the line there</title>
              </circle>
            )))}
          </g>
        );
      })()}
    </>
  );
}
