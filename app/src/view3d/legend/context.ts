// The Legend and labels panel's state, hook by hook, and what its parts read of it.

import type { LegendPanelProps } from "./support";
import type { useLegendState } from "./state";
import type { useHintEditing } from "./editing";
import type { useKeyEditing } from "./keyediting";
import type { useTitleRules } from "./titlerules";
import type { useWaterEditing } from "./watering";
import type { useMoreTab } from "./moretabstate";
import type { useBodyFade } from "./bodyfade";

/** The state is built hook by hook, and each hook takes what the ones before it made. These types name what is known
 * at each step, so a hook asks for exactly what it reads. */
export type S0 = { props: LegendPanelProps };
export type S1 = S0 & ReturnType<typeof useLegendState>;
export type S2 = S1 & ReturnType<typeof useHintEditing>;
export type S3 = S2 & ReturnType<typeof useKeyEditing>;
export type S4 = S3 & ReturnType<typeof useTitleRules>;
export type S5 = S4 & ReturnType<typeof useWaterEditing>;
export type S6 = S5 & ReturnType<typeof useMoreTab>;
export type S7 = S6 & ReturnType<typeof useBodyFade>;

/** Everything the parts read: the hooks' state and the facts worked out for the drawing. */
export type LegendCtx = S7;
