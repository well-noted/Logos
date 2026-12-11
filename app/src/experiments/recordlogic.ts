// The Record button's words and choices (docs/record-run.md): what each engine records, the file
// name offered, the frames taken, and what is said when a recording ends. No DOM, for app/tests.
import { $t } from "../i18n";

export type RecordFormat = "gif" | "mp4";
/** Where frames come from: at every `display` the code runs, or at the end of each tick. */
export type FrameSource = "display" | "ticks";

/** The recorder's own limits, as `logos record` has them. */
export const MAX_FRAMES = 600;
export const MAX_MIB = 64;

export const FORMAT_NAMES: Record<RecordFormat, string> = { gif: "GIF", mp4: "MP4 (25 frames a second)" };
export const SOURCE_NAMES: Record<FrameSource, string> = { display: "Every display", ticks: "Every tick" };

/** What the engine says about a finished recording (`workspace.recordStop`). */
export interface RecordSummary {
  path: string; frames: number; framesWritten?: number; width?: number; height?: number; bytes: number;
  truncated?: null | "frameCap" | "sizeLimit"; error?: string | null;
}

/** Whether recording can start, and when it can't, why (the button's tooltip). */
export function recordAvailability(
  hasModel: boolean, engine: "native" | "netlogo" | null | undefined, recording: boolean,
): { enabled: boolean; tip: string } {
  if (!hasModel) return { enabled: false, tip: $t("recordlogic.open_a_model_first") };
  if (recording) return { enabled: true, tip: $t("recordlogic.stop_recording_and_save_the_file_f7") };
  // On NetLogo the frames are NetLogo's own view (export-view's picture), encoded by the same
  // recorder; the model's view overlays are drawn into native recordings only.
  if (engine === "netlogo") {
    return { enabled: true, tip: $t("recordlogic.record_netlogos_view_to_a_gif_or_mp4", { frames: MAX_FRAMES, mib: MAX_MIB }) };
  }
  return { enabled: true, tip: $t("recordlogic.record_the_view_to_a_gif_or_mp4", { frames: MAX_FRAMES, mib: MAX_MIB }) };
}

/** The reason to print under the run strip when the Record button is off: its tooltip, or null when it is on.
 * Only the phone layout shows it (the stylesheet hides it elsewhere), since touch has no tooltip to hover. */
export function recordNote(hasModel: boolean, engine: "native" | "netlogo" | null | undefined, recording: boolean): string | null {
  const a = recordAvailability(hasModel, engine, recording);
  return a.enabled ? null : a.tip;
}

/** `everyTicks` for the bridge: none takes frames at each `display`. */
export function everyTicksFor(source: FrameSource): number | null {
  return source === "ticks" ? 1 : null;
}

/** The file name the save dialog starts with: the model's name and `-run`. */
export function defaultFileName(modelName: string, format: RecordFormat): string {
  const stem = modelName.replace(/\.(nlogox?|nlogo3d)$/i, "").replace(/[\\/:*?"<>|]+/g, "-").trim() || "model";
  return `${stem}-run.${format}`;
}

/** The path to record to: the chosen one when it ends in .gif or .mp4, else with the format added. */
export function recordPath(chosen: string, format: RecordFormat): string {
  return /\.(gif|mp4)$/i.test(chosen) ? chosen : `${chosen.replace(/\.+$/, "")}.${format}`;
}

function fileOf(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function size(bytes: number): string {
  return bytes >= 1048576 ? `${(bytes / 1048576).toFixed(1)} MiB` : `${Math.max(1, Math.round(bytes / 1024))} KiB`;
}

/** What to tell the person once a recording ended: plain words, and the reason for any early end. */
export function summaryText(s: RecordSummary): { text: string; ok: boolean } {
  if (s.error) return { text: $t("recordlogic.the_recording_could_not_be_saved_error", { error: s.error }), ok: false };
  if (s.frames === 0) return { text: $t("recordlogic.nothing_was_recorded_the_model_drew_no"), ok: false };
  const dims = s.width && s.height ? `, ${s.width}×${s.height}` : "";
  const why = s.truncated === "frameCap" ? ` ${$t("recordlogic.it_stopped_at_the_limit_of_n_frames", { n: MAX_FRAMES })}`
    : s.truncated === "sizeLimit" ? ` ${$t("recordlogic.it_stopped_at_the_limit_of_n_mib", { n: MAX_MIB })}` : "";
  return { text: $t("recordlogic.saved_file_frames_dims_size_why", { file: fileOf(s.path), frames: s.frames, dims, size: size(s.bytes), why }), ok: true };
}
