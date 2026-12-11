import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../ipc";
import { addActivity } from "../../state";
import { type ShareGroup, costOf, dimsOf, mixWeights, nestedMixes } from "../logic";
import { ask } from "@tauri-apps/plugin-dialog";
import { type View } from "./support";
import { type S4 } from "./context";

/** The model's mixes of weights, and the choosers for which breeds and paradigms share them. */
export function useWeightMixes(c: Pick<S4,
  "exp" | "m" | "spec" | "setRunning" | "setRunningSpec" | "setShown" | "setError" | "setNested" | "loadSaved" | "set" | "reps" | "crossed">) {
  const { exp, m, spec, setRunning, setRunningSpec, setShown, setError, setNested, loadSaved, set, reps, crossed } = c;
  // A heterogeneous mix's weights, from the model's sliders `<breed>-weight-<paradigm>`.
  const mixes = mixWeights((m.widgets ?? []).map((w) => ("variable" in w.data ? w.data.variable : "")).filter(Boolean));

  const groupOf = (breed: string) => (spec.shares ?? []).find((g) => g.label === `${breed} mix`);

  const setMix = (breed: string, all: string[], on: string[]) => {
    const others = (spec.shares ?? []).filter((g) => g.label !== `${breed} mix`);
    const group: ShareGroup = { label: `${breed} mix`, weights: all.filter((w) => on.includes(w)), off: all.filter((w) => !on.includes(w)) };
    set({ shares: on.length ? [...others, group] : others });
  };

  const paradigmOf = (w: string) => /-weight-(.+)$/.exec(w)?.[1] ?? w;

  // Each mix's runs need the paradigm chooser at "heterogeneous-mix".
  const mixChooser = (breed: string) => {
    const v = `${mixes.find((x) => x.breed === breed)?.prefix ?? ""}${breed}-paradigm`;
    const values = exp.variables.find(([n]) => n.toLowerCase() === v)?.[1];
    return { variable: v, ok: !!values && values.length === 1 && values[0].replace(/"/g, "") === "heterogeneous-mix" };
  };

  const runNested = async (group: ShareGroup) => {
    const specs = nestedMixes(spec, group, paradigmOf);
    const total = specs.reduce((n, s) => n + costOf(s.method, dimsOf(s), reps, crossed).runs, 0);
    const ok = await ask(`Calibrate ${specs.length} mixes in turn, from ${paradigmOf(group.weights[0])} alone to all ${group.weights.length} decision models? `
      + `That is ${total.toLocaleString()} runs in all. Each is saved, with its AIC, BIC and holdout fit, in Saved calibrations.`,
      { title: "Compare mixes", kind: "info", okLabel: "Start", cancelLabel: "Cancel" });
    if (!ok) return;
    setError(null);
    for (const [i, s] of specs.entries()) {
      setNested(`Mix ${i + 1} of ${specs.length}: ${s.label}`);
      try {
        const id = await invoke<number>("calibration_start", { id: m.id, name: exp.name, spec: s, resume: null });
        let v = await invoke<View>("calibration_get", { id });
        setRunning(v); setRunningSpec(s); setShown(null);
        while (v.state === "running") {
          await new Promise((r) => setTimeout(r, 1500));
          v = await invoke<View>("calibration_get", { id });
          setRunning(v);
        }
        if (v.state !== "finished") { setError(v.error ?? `The calibration of ${s.label} ${v.state}.`); break; }
      } catch (e) { setError(errorText(e)); break; }
    }
    setNested(null);
    addActivity(`Compared mixes of ${exp.name}`);
    loadSaved();
  };
  return { mixes, groupOf, setMix, paradigmOf, mixChooser, runNested };
}
