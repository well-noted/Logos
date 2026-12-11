import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../ipc";
import { addActivity, ensureWritable, model, openDoc, showToast } from "../../state";
import { type Spec } from "../logic";
import { type View } from "./support";
import { type S3 } from "./context";

/** Starting, stopping and continuing a calibration, and sending it to a notebook. */
export function useCalibrationRun(c: Pick<S3,
  "exp" | "m" | "spec" | "running" | "setRunning" | "setRunningSpec" | "setShown" | "setError">) {
  const { exp, m, spec, running, setRunning, setRunningSpec, setShown, setError } = c;
  const start = async (resume?: string, with_?: Spec) => {
    setError(null);
    const s = with_ ?? spec;
    // Its results go beside the model: a library model gets the offer of a copy first.
    if (!(await ensureWritable("calibrate this experiment"))) return;
    try {
      const id = await invoke<number>("calibration_start", { id: model.value!.id, name: exp.name, spec: s, resume: resume ?? null });
      setRunning(await invoke<View>("calibration_get", { id }));
      setRunningSpec(s);
      setShown(null);
      addActivity(s.method.kind === "profile" ? `Started checking the estimates of ${exp.name}` : `Started calibrating ${exp.name}`);
    } catch (e) { setError(errorText(e)); }
  };

  const stop = async () => {
    if (!running) return;
    try { await invoke("calibration_stop", { id: running.id }); } catch (e) { showToast(errorText(e)); }
  };

  const toNotebook = async (folder: string) => {
    try {
      const path = await invoke<string>("notebook_from_calibration", { id: m.id, experiment: exp.name, folder });
      openDoc({ id: `nb-${path}`, kind: "notebook", path });
    } catch (e) { showToast(errorText(e)); }
  };
  return { start, stop, toNotebook };
}
