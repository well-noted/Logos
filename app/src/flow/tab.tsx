// The Flowchart tab: a diagram of the model read from its code, with
// agent types and their variables, parameters, procedures, data files and outputs, and the
// calls, reads and writes between them. The code is the truth; `<model>.flow.json` keeps
// only where the user put the blocks, hidden blocks, notes, and planned blocks that have no
// code yet. Adding to the model from here is in plan.tsx; drawing a concept chart of a
// system before it has code is in concept.tsx; a model's other charts, and the
// picker that switches between them, are in charts.tsx.

import { model } from "../state";
import { RunBar } from "./live";
import { useChartDiagram } from "./chart/diagram";
import { useChartOptions } from "./chart/options";
import { useChartSelection } from "./chart/selection";
import { useChartDialogs } from "./chart/dialogstate";
import { useChartOverlays } from "./chart/overlaystate";
import { useChartViewport } from "./chart/viewport";
import { useChartScene } from "./chart/scene";
import { useSelectionGuards } from "./chart/guards";
import { chartGeometry } from "./chart/geometry";
import { useFitToWindow } from "./chart/fit";
import { useChartEdits } from "./chart/edits";
import { useChartReshaping } from "./chart/reshaping";
import { useNoteEditing } from "./chart/notes";
import { useChartPointer } from "./chart/pointer";
import { useCanvasKeys } from "./chart/keys";
import { useFlowClipboard } from "./chart/clipboard";
import { useFlowExport } from "./chart/export";
import { useInspectorSide } from "./chart/inspectorside";
import { chartFacts } from "./chart/facts";
import { Toolbar } from "./chart/toolbar";
import { ScheduleStrip } from "./chart/schedule";
import { Notices } from "./chart/notices";
import { ProposalNote } from "./chart/proposalnote";
import { Inspector } from "./chart/inspector";
import { Dialogs } from "./chart/dialogs";
import { Canvas } from "./chart/canvas";
import { type FlowCtx } from "./chart/context";

export function FlowchartTab() {
  const m = model.value;
  const diagram = useChartDiagram({ m });
  const options = useChartOptions();
  const selection = useChartSelection();
  const dialogs = useChartDialogs();
  const overlays = useChartOverlays();
  const viewport = useChartViewport();
  // Each step takes what the ones before it made, as one object (`c1`, `c2`, ...).
  const c1 = { m, ...diagram, ...options, ...selection, ...dialogs, ...overlays, ...viewport };
  const scene = useChartScene(c1);
  const c2 = { ...c1, ...scene };
  useSelectionGuards(c2);
  const c3 = { ...c2, ...chartGeometry(c2) };
  const c4 = { ...c3, ...useFitToWindow(c3) };
  const c5 = { ...c4, ...useChartEdits(c4) };
  const c6 = { ...c5, ...useChartReshaping(c5) };
  const c7 = { ...c6, ...useNoteEditing(c6) };
  const c8 = { ...c7, ...useChartPointer(c7) };
  const c9 = { ...c8, ...useCanvasKeys(c8) };
  const c10 = { ...c9, ...useFlowClipboard(c9) };
  const c11 = { ...c10, ...useFlowExport(c10) };
  const c12 = { ...c11, ...useInspectorSide(c11) };
  if (!m) return null;
  const ctx: FlowCtx = { ...c12, m, ...chartFacts({ ...c12, m }) };
  const { watchOn, d } = ctx;
  return (
    <div class="split">
      <Toolbar c={ctx} />
      {watchOn && <RunBar diagram={d} />}
      <ScheduleStrip c={ctx} />
      <Notices c={ctx} />
      <ProposalNote c={ctx} />
      <div class="fc-main">
        <Canvas c={ctx} />
        <Inspector c={ctx} />
      </div>
      <Dialogs c={ctx} />
    </div>
  );
}
