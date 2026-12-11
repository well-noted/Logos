// The model's Flowchart on a phone: the diagram as the desktop draws it, with one
// finger to move it and two to zoom, and a block moved by holding it and then dragging (at Edit);
// watching the flow (the steps running and the blocks' values); and the chart edits waiting for
// approval, as cards under it. The drawing
// follows `flow/chart` with the desktop's own helpers (shapes, routes between the lanes, the
// time step's loop, notes, the Setup box), without what edits the chart; keep it in step with
// `flow/chart` by hand when the drawing there changes.

import { type Level } from "./state";
import { useFlowViewState } from "./flowview/state";
import { useFlowData } from "./flowview/data";
import { useFlowDerived } from "./flowview/derived";
import { useFlowViewport } from "./flowview/viewport";
import { useFlowGestures } from "./flowview/gestures";
import { useFlowActions } from "./flowview/actions";
import { flowViewFacts } from "./flowview/facts";
import { ChartPicker } from "./flowview/chartpicker";
import { FlowTools } from "./flowview/flowtools";
import { ChartNotices } from "./flowview/chartnotices";
import { ChartCanvas } from "./flowview/chartcanvas";
import { WatchBar } from "./flowview/watchbar";
import { DetailsSlot } from "./flowview/detailsslot";
import { ProposalCards } from "./flowview/proposalcards";
import { type FlowViewCtx } from "./flowview/context";

export function FlowView(props: { id: number; level: Level; onShowCode: (offset: number) => void }) {
  const c1 = { ...props, ...useFlowViewState(props) };
  const c2 = { ...c1, ...useFlowData(c1) };
  const c3 = { ...c2, ...useFlowDerived(c2) };
  const c4 = { ...c3, ...useFlowViewport(c3) };
  const c5 = { ...c4, ...useFlowGestures(c4) };
  const c6 = { ...c5, ...useFlowActions(c5) };
  const { error, data, d } = c6;
  if (error) return <p class="err" role="alert">{error}</p>;
  if (!data || !d) return <p class="muted">Loading…</p>;
  const base = { ...c6, data, d };
  const c: FlowViewCtx = { ...base, ...flowViewFacts(base) };
  return (
    <div class="stack flow-view">
      <ChartPicker c={c} />
      <FlowTools c={c} />
      <ChartNotices c={c} />
      <ChartCanvas c={c} />
      <WatchBar c={c} />
      <DetailsSlot c={c} />
      <ProposalCards c={c} />
    </div>
  );
}
