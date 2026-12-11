// The phone's Flowchart state, hook by hook, and what its parts read of it.

import type { Level } from "../state";
import type { useFlowViewState } from "./state";
import type { useFlowData } from "./data";
import type { useFlowDerived } from "./derived";
import type { useFlowViewport } from "./viewport";
import type { useFlowGestures } from "./gestures";
import type { useFlowActions } from "./actions";
import type { flowViewFacts } from "./facts";

/** The state is built hook by hook, and each hook takes what the ones before it made. These types name what is known
 * at each step, so a hook asks for exactly what it reads. */
export type S0 = { id: number; level: Level; onShowCode: (offset: number) => void };
export type S1 = S0 & ReturnType<typeof useFlowViewState>;
export type S2 = S1 & ReturnType<typeof useFlowData>;
export type S3 = S2 & ReturnType<typeof useFlowDerived>;
export type S4 = S3 & ReturnType<typeof useFlowViewport>;
export type S5 = S4 & ReturnType<typeof useFlowGestures>;
export type S6 = S5 & ReturnType<typeof useFlowActions>;

/** What is known once the parts that need data, d can rely on it. */
export type Base = Omit<S6, "data" | "d"> & { data: NonNullable<S6["data"]> } & { d: NonNullable<S6["d"]> };

/** Everything the parts read: the hooks' state and the facts worked out for the drawing. */
export type FlowViewCtx = Base & ReturnType<typeof flowViewFacts>;
