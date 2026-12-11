// Calibration: finding the parameter values that make the model's
// metrics match observed values, in waves of runs chosen from the results so far. Each wave
// runs the experiment with its parameter sets; the calibration's folder keeps every wave and
// calibration.json, which a notebook draws. A new calibration starts with no parameter and no
// observed value: only the user knows what to fit and what was observed.
//
// Beyond one best fit (Janssen's textbook, ch. 13, and Janssen, DeCaro and Lee 2022): the fit
// index, patterns each run passes or fails, the runs of the best setting, the methods side by
// side on one sample, settings or paradigms that fit about as well as the best, how firmly the
// data fix each estimate, and calibrations compared with a penalty for their parameters.

import { type ExperimentLike } from "./parts/support";
import { useCalibrationState } from "./parts/state";
import { useSavedCalibrations } from "./parts/saved";
import { useCalibrationSpec } from "./parts/spec";
import { useCalibrationRun } from "./parts/run";
import { useWeightMixes } from "./parts/mixes";
import { calibrationFacts } from "./parts/facts";
import { CalHeader } from "./parts/calheader";
import { MethodFields } from "./parts/methodfields";
import { ParameterTable } from "./parts/parametertable";
import { WeightMixes } from "./parts/weightmixes";
import { TargetTable } from "./parts/targettable";
import { PatternTable } from "./parts/patterntable";
import { SeriesTable } from "./parts/seriestable";
import { JudgingForm } from "./parts/judgingform";
import { RunPanel } from "./parts/runpanel";
import { Results } from "./parts/results";
import { type CalibrationCtx } from "./parts/context";

export function CalibrationSection(props: { exp: ExperimentLike; setValues?: (variable: string, values: string[]) => Promise<boolean> }) {
  const c1 = { ...props, ...useCalibrationState(props) };
  const c2 = { ...c1, ...useSavedCalibrations(c1) };
  const c3 = { ...c2, ...useCalibrationSpec(c2) };
  const c4 = { ...c3, ...useCalibrationRun(c3) };
  const c5 = { ...c4, ...useWeightMixes(c4) };
  const c: CalibrationCtx = { ...c5, ...calibrationFacts(c5) };
  return (
    <div data-tour="experiments.calibration">
      <CalHeader c={c} />
      <MethodFields c={c} />
      <ParameterTable c={c} />
      <WeightMixes c={c} />
      <TargetTable c={c} />
      <PatternTable c={c} />
      <SeriesTable c={c} />
      <JudgingForm c={c} />
      <RunPanel c={c} />
      <Results c={c} />
    </div>
  );
}
