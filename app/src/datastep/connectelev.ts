// After a place's elevation is downloaded, the model reads it: the host adds a patch variable
// `elevation`, `extensions [ gis ]`, a `load-elevation` procedure and its call in `setup` as one undoable edit
// (host command `model_connect_elevation`, crates/logos-app/src/elevmodel.rs). Both download paths (the data panel
// and the new-place page) call this when `real-places-done` brings an elevation result.
import { invoke } from "@tauri-apps/api/core";
import { addLog, showToast } from "../state";

/** Connects the elevation to the open model. Never throws: the files are already saved, and the model can be connected later. */
export async function connectElevation(id: number): Promise<{ changed: boolean; inSetup: boolean; note?: string | null } | null> {
  try {
    const r = await invoke<{ changed: boolean; inSetup: boolean; note?: string | null }>("model_connect_elevation", { id });
    // Something is left for the user (no safe place to call `load-elevation`, or a setup that clears patches later): say it where they look.
    if (r.note) { addLog("warning", r.note); showToast(r.note); }
    return r;
  } catch {
    return null;
  }
}

/** Makes the open model say what its folder holds: the Info text names the elevation and the rain, and the Interface gets a monitor and a plot of the rain. Never throws. */
export async function showPlaceData(id: number): Promise<boolean> {
  try {
    return await invoke<boolean>("model_show_place_data", { id });
  } catch {
    return false; // an older host has no such command: the model stays as it was
  }
}

/** Opening a model whose folder holds a downloaded elevation its code never reads (a stopped job, or a model from an older build): the host connects it. Quiet when there is nothing to do. */
export async function connectElevationIfPending(id: number): Promise<void> {
  try {
    const r = await invoke<{ changed: boolean; inSetup: boolean; note?: string | null } | null>("model_connect_elevation_pending", { id });
    if (r?.changed) addLog("info", "The downloaded elevation in this model's folder is now read by the model (patch variable elevation, load-elevation in setup).");
    if (r?.note) { addLog("warning", r.note); showToast(r.note); }
  } catch { /* an older host has no such command; the model opens as it was */ }
}
