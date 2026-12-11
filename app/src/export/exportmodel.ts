// Export to NetLogo... and Model > Add continuous time.

import { invoke } from "@tauri-apps/api/core";
import { ask, message, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { addActivity, model, showToast } from "../state";
import { conflictText, exportedText, reportText, restoredText, restoreText, timeAddedText, type ExportPreview, type ExportTarget, type ImportPreview, type TimeAdded } from "./exportlogic";

/** The report first; then where to save; then the files, asking before any is replaced. */
export async function exportToNetLogo() {
  const m = model.value;
  if (!m) return;
  try {
    const preview = await invoke<ExportPreview>("export_preview", { id: m.id });
    const go = await ask(reportText(preview), { title: "Export to NetLogo", okLabel: "Choose a file…", cancelLabel: "Cancel" });
    if (!go) return;
    let out = await saveDialog({ defaultPath: preview.suggested, filters: [{ name: "NetLogo models", extensions: ["nlogox"] }] });
    if (!out) return;
    if (!/\.[^\\/.]+$/.test(out)) out += ".nlogox";
    const targets = await invoke<ExportTarget[]>("export_targets", { id: m.id, out });
    // The save dialog asked about the model's own file; the files beside it are asked here.
    const clash = conflictText(targets.slice(1));
    const overwrite = !!clash;
    if (clash && !(await ask(clash, { title: "Export to NetLogo", kind: "warning", okLabel: "Replace" }))) return;
    const written = await invoke<string[]>("export_write", { id: m.id, out, overwrite: overwrite || targets[0]?.conflict === true });
    addActivity(exportedText(written));
    showToast(exportedText(written));
  } catch (e) {
    await message(errorText(e), { title: "Can't export", kind: "error" });
  }
}

/** After a model opens: when an export to NetLogo left Logos data in it, offer to restore it. */
export async function offerRestore(id: number) {
  try {
    const preview = await invoke<ImportPreview | null>("import_preview", { id });
    const question = restoreText(preview);
    if (!question) return;
    if (!(await ask(question, { title: "Exported from Logos", okLabel: "Restore", cancelLabel: "Not now" }))) return;
    const written = await invoke<string[]>("import_restore", { id });
    addActivity(restoredText(written));
    showToast(restoredText(written));
  } catch (e) {
    await message(errorText(e), { title: "Can't restore the Logos features", kind: "error" });
  }
}

/** Adds logos-time.nls to the model's folder and to its includes; Undo takes the include out. */
export async function addContinuousTime(): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  try {
    const r = await invoke<TimeAdded>("model_add_time", { id: m.id });
    const text = timeAddedText(r);
    if (r.includeAdded || r.fileWritten) addActivity(text);
    showToast(text);
    return true;
  } catch (e) {
    await message(errorText(e), { title: "Can't add continuous time", kind: "error" });
    return false;
  }
}
