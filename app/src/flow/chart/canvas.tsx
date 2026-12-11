import { snap } from "../types";
import { LegendKey } from "./legendkey";
import { ReshapeBar } from "./reshapebar";
import { BlockMenu } from "./blockmenu";
import { AddBoxes } from "./addboxes";
import { NoteOverlay } from "./noteoverlay";
import { EdgeOverlay } from "./edgeoverlay";
import { ChartSvg } from "./chartsvg";
import { type FlowCtx } from "./context";

/** The canvas: the diagram, and everything that floats over it while the chart is edited. */
export function Canvas({ c }: { c: FlowCtx }) {
  const {
    error, d, host, toDiagram, onWheel, hasCode, hasConcepts, openQuick, newText, linking, onPointerDown, onPointerMove, onPointerUp,
    onCanvasKey
  } = c;
  return (
    <div class={`fc-canvas${linking ? " fc-linking" : ""}`} ref={host} tabIndex={-1}
      onPointerDown={(e) => onPointerDown(e)} onPointerMove={onPointerMove} onPointerUp={onPointerUp} onWheel={onWheel}
      onContextMenu={(e) => {
        // A right-click on empty canvas adds a block there.
        if (!d || (e.target as Element).closest?.(".fc-block, .fc-cedge, .fc-pbtn")) return;
        e.preventDefault();
        const p = toDiagram(e.clientX, e.clientY);
        openQuick({ x: snap(p.x - 90), y: snap(p.y - 20) });
      }}
      onDblClick={(e) => {
        // A double-click on empty canvas writes text there.
        if (!d || (e.target as Element).closest?.(".fc-block, .fc-cedge, .fc-pbtn, .fq-pop, .fq-edgebar, .fq-panel, .fn-editor, .fc-legend")) return;
        newText(toDiagram(e.clientX, e.clientY), true);
      }}
      onKeyDown={onCanvasKey}>
      {!d && !error && <p class="fc-empty">Reading the model...</p>}
      {d && !hasCode && !hasConcepts && (
        <p class="fc-empty">
          The model has no declarations or procedures yet.<br />
          Right-click to draw a concept chart: N natural process, S social process, D decision, V state, A agent type, T note, X text.<br />
          Double-click to write text anywhere.<br />
          Drag from patches or globals to add a state they own.
        </p>
      )}
      <ChartSvg c={c} />
      <LegendKey c={c} />
      <ReshapeBar c={c} />
      <BlockMenu c={c} />
      <AddBoxes c={c} />
      <NoteOverlay c={c} />
      <EdgeOverlay c={c} />
    </div>
  );
}
