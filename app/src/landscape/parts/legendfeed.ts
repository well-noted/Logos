import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../ipc";
import { dirty, saveModel, saveModelAs } from "../../state";
import { colorOf } from "../logic";
import { GROUND_LOW, WATER_COLOR } from "../publicview";
import { $t } from "../../i18n";
import { type S9 } from "./context";

/** What the Legend and labels panel asks of the tab: saving, the colors it shows, the recording, and the settings' values. */
export function useLegendPanelFeed(c: Pick<S9,
  "m" | "colorVar" | "meta" | "natural" | "panelOpen" | "colorScale" | "setRefStatus" | "loadReference">) {
  const { m, colorVar, meta, natural, panelOpen, colorScale, setRefStatus, loadReference } = c;
  /** The panel's Save: the app's own Save (Save As for a model never saved); true when it is saved. */
  async function saveFromPanel(): Promise<boolean> {
    if (!m) return false;
    if (!m.path) await saveModelAs(); else await saveModel();
    return !dirty.value;
  }

  /** How a kind of patch is drawn now: the model's own color for it, or the data look's color for its value. */
  const swatchFor = (variable: string, value: number): [number, number, number] | null => {
    const d = meta.classes.get(variable.toLowerCase())?.find((x) => x.value === value);
    if (d) return d.kind === "ground" ? GROUND_LOW : d.kind === "water" ? WATER_COLOR : d.color;
    if (!natural && colorScale.current && variable.toLowerCase() === (colorVar ?? "").toLowerCase()) return colorOf(colorScale.current, value);
    return null;
  };

  async function loadRefStatus() {
    if (!m || !meta.reference) { setRefStatus(null); return; }
    try { setRefStatus(await invoke<{ found: boolean; stale: boolean; unsaved: boolean }>("landscape_reference_status", { id: m.id, folder: meta.reference.folder })); } catch { setRefStatus(null); }
  }

  useEffect(() => { if (panelOpen) void loadRefStatus(); }, [panelOpen, meta.reference?.folder, m?.id, m?.dirty]);

  async function makeRecording(value: number | null): Promise<string> {
    if (!m) throw new Error($t("landscape3d.no_model_is_open"));
    try {
      const said = await invoke<string>("landscape_make_reference", { id: m.id, value });
      await loadRefStatus();
      void loadReference();
      return said;
    } catch (e) { await loadRefStatus(); throw new Error(errorText(e)); }
  }

  /** What a setting is in the saved model (a slider's value), for the recording's box. */
  const settingDefault = (name: string): number | null => {
    for (const wd of m?.widgets ?? []) if (wd.data.kind === "slider" && wd.data.variable.toLowerCase() === name.toLowerCase()) return wd.data.value;
    return null;
  };
  return { saveFromPanel, swatchFor, makeRecording, settingDefault };
}
