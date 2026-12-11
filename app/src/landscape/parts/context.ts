// The Landscape tab's state, hook by hook, and what its parts read of it.

import type { model } from "../../state";
import type { useLandscapeState } from "./state";
import type { useModelReads } from "./reads";
import type { useLandscapeDrawing } from "./drawing";
import type { useNameLabels } from "./namelabels";
import type { useTurtleCards } from "./turtlecards";
import type { useOverlayDrawing } from "./overlays";
import type { useTimeline } from "./timeline";
import type { useReferenceRun } from "./reference";
import type { useGisLayers } from "./gis";
import type { useLegendPanelFeed } from "./legendfeed";
import type { useKeptRuns } from "./keptruns";
import type { landscapeFacts } from "./facts";

/** The model that is open. */
export type OpenModel = NonNullable<typeof model.value>;

/** The tab's state is built hook by hook, and each hook takes what the ones before it made. These types name what is known
 * at each step, so a hook asks for exactly what it reads. */
export type S0 = {};
export type S1 = S0 & ReturnType<typeof useLandscapeState>;
export type S2 = S1 & ReturnType<typeof useModelReads>;
export type S3 = S2 & ReturnType<typeof useLandscapeDrawing>;
export type S4 = S3 & ReturnType<typeof useNameLabels>;
export type S5 = S4 & ReturnType<typeof useTurtleCards>;
export type S6 = S5 & ReturnType<typeof useOverlayDrawing>;
export type S7 = S6 & ReturnType<typeof useTimeline>;
export type S8 = S7 & ReturnType<typeof useReferenceRun>;
export type S9 = S8 & ReturnType<typeof useGisLayers>;
export type S10 = S9 & ReturnType<typeof useLegendPanelFeed>;
export type S11 = S10 & ReturnType<typeof useKeptRuns>;

/** Everything the tab's parts read: the hooks' state and the facts worked out for the drawing. */
export type LandCtx = Omit<S11, "m"> & { m: OpenModel } & ReturnType<typeof landscapeFacts>;
