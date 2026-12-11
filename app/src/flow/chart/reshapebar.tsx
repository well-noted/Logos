import { type FlowCtx } from "./context";

/** Above the steps picked: what can be done with them. */
export function ReshapeBar({ c }: { c: FlowCtx }) {
  const { quick, renaming, screen, anyConcept, rect, targets, mergeTargets, canSplit, splitTarget, noteTargets, dropTargets } = c;
  return (
    <>
      {targets.length > 0 && anyConcept && !renaming && !quick && (() => {
        // Above the steps it works on: what can be done with them.
        const rs = targets.map(rect).filter((r): r is NonNullable<ReturnType<typeof rect>> => !!r);
        if (!rs.length) return null;
        const s = screen({ x: Math.min(...rs.map((r) => r.x)), y: Math.min(...rs.map((r) => r.y)) });
        return (
          <div class="fc-actionbar" role="toolbar" aria-label="Reshape the chart" style={{ left: `${Math.max(4, s.left)}px`, top: `${Math.max(4, s.top - 40)}px` }}
            onPointerDown={(e) => e.stopPropagation()}>
            {targets.length > 1 && <span class="fc-actioncount">{targets.length} steps</span>}
            <button class="btn small" disabled={targets.length < 2} onClick={mergeTargets}
              title={targets.length < 2 ? "Shift-click or shift-drag to pick more steps to merge" : "Merge into one concept that stands for all their code (M)"}>Merge</button>
            <button class="btn small" disabled={!canSplit} onClick={splitTarget}
              title={canSplit ? "Break into the steps of the code it stands for (B)" : "Stands for one procedure that runs no other"}>Break apart</button>
            <button class="btn small" onClick={noteTargets} title="Turn into a note beside the flow (N)">Make a note</button>
            <button class="btn small" onClick={dropTargets} title="Remove from the chart; the code stays, and Undo puts it back">Remove from chart</button>
          </div>
        );
      })()}
    </>
  );
}
