// The Calibration section's state, hook by hook, and what its parts read of it.

import type { ExperimentLike } from "./support";
import type { useCalibrationState } from "./state";
import type { useSavedCalibrations } from "./saved";
import type { useCalibrationSpec } from "./spec";
import type { useCalibrationRun } from "./run";
import type { useWeightMixes } from "./mixes";
import type { calibrationFacts } from "./facts";

/** The state is built hook by hook, and each hook takes what the ones before it made. These types name what is known
 * at each step, so a hook asks for exactly what it reads. */
export type S0 = { exp: ExperimentLike; setValues?: (variable: string, values: string[]) => Promise<boolean> };
export type S1 = S0 & ReturnType<typeof useCalibrationState>;
export type S2 = S1 & ReturnType<typeof useSavedCalibrations>;
export type S3 = S2 & ReturnType<typeof useCalibrationSpec>;
export type S4 = S3 & ReturnType<typeof useCalibrationRun>;
export type S5 = S4 & ReturnType<typeof useWeightMixes>;

/** Everything the parts read: the hooks' state and the facts worked out for the drawing. */
export type CalibrationCtx = S5 & ReturnType<typeof calibrationFacts>;
