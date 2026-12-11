import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../ipc";
import { addActivity } from "../../state";
import { type View, type Saved, editable } from "./support";
import { type S1 } from "./context";

/** Reading the calibrations saved for this experiment, and again when the model changes. */
export function useSavedCalibrations(c: Pick<S1,
  "exp" | "m" | "setSpec" | "running" | "setRunning" | "setProgress" | "setSaved" | "setError" | "prefix">) {
  const { exp, m, setSpec, running, setRunning, setProgress, setSaved, setError, prefix } = c;
  const loadSaved = () => {
    invoke<Saved[]>("calibration_list", { id: m.id })
      .then((all) => {
        const mine = all.filter((s) => s.folder.split("/").pop()!.startsWith(prefix));
        setSaved(mine);
        // Start from the settings of the newest calibration of this experiment.
        if (mine[0] && !running) setSpec(editable(mine[0].spec));
      })
      .catch(() => {});
  };

  useEffect(loadSaved, [m.id, exp.name]);

  // While a calibration runs: its wave, and the current wave's runs.
  useEffect(() => {
    if (!running || !["running"].includes(running.state)) return;
    const t = setInterval(async () => {
      try {
        const v = await invoke<View>("calibration_get", { id: running.id });
        setRunning(v);
        if (v.study != null) {
          const s = await invoke<{ done: number; total: number }>("study_status", { id: v.study });
          setProgress({ done: s.done, total: s.total });
        } else setProgress(null);
        if (v.state !== "running") {
          addActivity(`Calibration of ${exp.name} ${v.state}`);
          if (v.state === "failed") setError(v.error ?? "The calibration failed.");
          loadSaved();
        }
      } catch (e) { setError(errorText(e)); }
    }, 1000);
    return () => clearInterval(t);
  }, [running?.id, running?.state]);
  return { loadSaved };
}
