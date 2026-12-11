// The Flowchart tab's state, hook by hook, and what its parts read of it.

import type { model } from "../../state";
import type { useChartDiagram } from "./diagram";
import type { useChartOptions } from "./options";
import type { useChartSelection } from "./selection";
import type { useChartDialogs } from "./dialogstate";
import type { useChartOverlays } from "./overlaystate";
import type { useChartViewport } from "./viewport";
import type { useChartScene } from "./scene";
import type { chartGeometry } from "./geometry";
import type { useFitToWindow } from "./fit";
import type { useChartEdits } from "./edits";
import type { useChartReshaping } from "./reshaping";
import type { useNoteEditing } from "./notes";
import type { useChartPointer } from "./pointer";
import type { useCanvasKeys } from "./keys";
import type { useFlowClipboard } from "./clipboard";
import type { useFlowExport } from "./export";
import type { useInspectorSide } from "./inspectorside";
import type { chartFacts } from "./facts";

/** The model that is open. */
export type OpenModel = NonNullable<typeof model.value>;

/** The Flowchart's state is built hook by hook, and each hook takes what the ones before it made. These
 * types name what is known at each step, so a hook asks for exactly what it reads. */
export type S0 = { m: typeof model.value };
export type S1 = S0 & ReturnType<typeof useChartDiagram> & ReturnType<typeof useChartOptions> & ReturnType<typeof useChartSelection> & ReturnType<typeof useChartDialogs> & ReturnType<typeof useChartOverlays> & ReturnType<typeof useChartViewport>;
export type S2 = S1 & ReturnType<typeof useChartScene>;
export type S3 = S2 & ReturnType<typeof chartGeometry>;
export type S4 = S3 & ReturnType<typeof useFitToWindow>;
export type S5 = S4 & ReturnType<typeof useChartEdits>;
export type S6 = S5 & ReturnType<typeof useChartReshaping>;
export type S7 = S6 & ReturnType<typeof useNoteEditing>;
export type S8 = S7 & ReturnType<typeof useChartPointer>;
export type S9 = S8 & ReturnType<typeof useCanvasKeys>;
export type S10 = S9 & ReturnType<typeof useFlowClipboard>;
export type S11 = S10 & ReturnType<typeof useFlowExport>;
export type S12 = S11 & ReturnType<typeof useInspectorSide>;

/** Everything the Flowchart's parts read: the hooks' state and the facts worked out for the drawing. */
export type FlowCtx = Omit<S12, "m"> & { m: OpenModel } & ReturnType<typeof chartFacts>;
