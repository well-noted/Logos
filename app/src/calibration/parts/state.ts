import { useState } from "preact/hooks";
import { model } from "../../state";
import { type Spec } from "../logic";
import { type Result, type View, type Saved, METHODS } from "./support";
import { type S0 } from "./context";

/** The section's state: the spec being edited, the calibration running, what is saved, and the result shown. */
export function useCalibrationState(c: Pick<S0, "exp">) {
  const { exp } = c;
  const m = model.value!;

  const [spec, setSpec] = useState<Spec>(() => ({
    method: METHODS[0].make(),
    parameters: [],
    targets: [],
    seed: 42,
    fit: "distance",
    summary: "mean-values",
    patterns: [],
  }));

  const [running, setRunning] = useState<View | null>(null);

  const [runningSpec, setRunningSpec] = useState<Spec | null>(null);

  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);

  const [saved, setSaved] = useState<Saved[]>([]);

  const [shown, setShown] = useState<{ folder: string; result: Result; spec: Spec } | null>(null);

  const [error, setError] = useState<string | null>(null);

  const prefix = exp.name.replace(/[^A-Za-z0-9_-]/g, "_") + "-calibration-";

  const patterns = spec.patterns ?? [];

  const [nested, setNested] = useState<string | null>(null);
  return { m, spec, setSpec, running, setRunning, runningSpec, setRunningSpec, progress, setProgress, saved, setSaved, shown, setShown, error, setError, prefix, patterns, nested, setNested };
}
