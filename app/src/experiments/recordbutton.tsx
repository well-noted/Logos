// The Record button on the run strip and in Run > Record the run (F7): records the open model's
// view to a GIF or MP4, on either engine (docs/record-run.md). The recorder only reads the
// world, so a run is the same with and without it. The files and limits are the recorder's.

import { signal } from "@preact/signals";
import { useEffect, useRef } from "preact/hooks";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { Icon } from "../icons";
import { errorText, ipc } from "../ipc";
import { addActivity, model, settings, showToast } from "../state";
import { recordClicks } from "../view2d/viewmouse";
import {
  type FrameSource, type RecordFormat, FORMAT_NAMES, SOURCE_NAMES, defaultFileName, everyTicksFor, recordAvailability,
  recordNote, recordPath, summaryText,
} from "./recordlogic";
import { $t } from "../i18n";

/** The model id being recorded, or null. */
export const recording = signal<number | null>(null);
const optionsOpen = signal(false);
const format = signal<RecordFormat>("gif");
const source = signal<FrameSource>("display");
const busy = signal(false);

/** Whether the open model can record, and the tooltip that says why not. */
export function recordState(): { enabled: boolean; tip: string } {
  const m = model.value;
  const mine = m !== null && recording.value === m.id;
  const a = recordAvailability(m !== null, m?.engine, mine);
  return { enabled: a.enabled && !busy.value, tip: a.tip };
}

function inModelFolder(modelPath: string, name: string): string {
  const cut = Math.max(modelPath.lastIndexOf("/"), modelPath.lastIndexOf("\\"));
  return cut < 0 ? name : `${modelPath.slice(0, cut + 1)}${name}`;
}

/** Asks where to save, then starts recording. */
async function start(): Promise<void> {
  const m = model.value;
  if (!m || !recordState().enabled) return;
  optionsOpen.value = false;
  busy.value = true;
  try {
    const f = format.value;
    const out = await saveDialog({
      title: $t("recordbutton.save_the_recording_as"),
      defaultPath: inModelFolder(m.path, defaultFileName(m.name, f)),
      filters: [{ name: f === "gif" ? "GIF" : "MP4", extensions: [f] }],
    });
    if (typeof out !== "string") return;
    const path = recordPath(out, f);
    const ended = await ipc.recordStart(m.id, path, everyTicksFor(source.value), recordClicks(settings.value.recordClicks));
    recording.value = m.id;
    if (ended) showToast($t("recordbutton.the_recording_that_was_under_way"));
    showToast($t("recordbutton.recording_the_view_press_stop_recording"));
    addActivity(`Started recording to ${path}`);
  } catch (e) {
    showToast($t("recordbutton.can_t_record_error", { error: errorText(e) }));
  } finally {
    busy.value = false;
  }
}

async function stop(): Promise<void> {
  const id = recording.value;
  if (id === null) return;
  busy.value = true;
  try {
    const s = summaryText(await ipc.recordStop(id));
    showToast(s.text);
    addActivity(s.text);
  } catch (e) {
    showToast($t("recordbutton.can_t_save_the_recording_error", { error: errorText(e) }));
  } finally {
    recording.value = null;
    busy.value = false;
  }
}

/** F7 and the button: stop when recording, otherwise choose the options and a file. */
export function toggleRecording(): void {
  if (recording.value !== null) void stop();
  else if (recordState().enabled) optionsOpen.value = !optionsOpen.value;
}

/** Why Record is off, in a line under the run strip. The stylesheet shows it on phone layouts only
 * (narrow or touch); on desktop the button's tooltip says it. */
export function RecordNote() {
  const m = model.value;
  const text = recordNote(m !== null, m?.engine, m !== null && recording.value === m.id);
  return text ? <p class="record-note muted small" role="note">{text}</p> : null;
}

export function RecordButton() {
  const box = useRef<HTMLSpanElement>(null);
  const m = model.value;
  // A recording ends with its model: forget it when another model (or none) is open.
  useEffect(() => {
    if (recording.value !== null && recording.value !== (m?.id ?? null)) recording.value = null;
  }, [m?.id, recording.value]);
  useEffect(() => {
    if (!optionsOpen.value) return;
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") optionsOpen.value = false; };
    const onDown = (e: MouseEvent) => { if (box.current && !box.current.contains(e.target as Node)) optionsOpen.value = false; };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onDown);
    return () => { window.removeEventListener("keydown", onKey); window.removeEventListener("mousedown", onDown); };
  }, [optionsOpen.value]);
  const on = m !== null && recording.value === m.id;
  const st = recordState();
  return (
    <span class="record-ctl" ref={box}>
      <button class={`icon-btn record-btn${on ? " on" : ""}`} aria-label={on ? $t("recordbutton.stop_recording") : $t("recordbutton.record_the_run")}
        aria-pressed={on} aria-haspopup={on ? undefined : "dialog"} aria-expanded={on ? undefined : optionsOpen.value}
        title={st.tip} disabled={!st.enabled} onClick={toggleRecording}>
        <Icon name="record" />
      </button>
      {on && <span role="status" class="record-live">{$t("recordbutton.recording")}</span>}
      {optionsOpen.value && !on && (
        <div class="record-pop" role="dialog" aria-label={$t("recordbutton.record_the_run")}>
          <label>{$t("recordbutton.save_as")}
            <select value={format.value} onChange={(e) => { format.value = (e.target as HTMLSelectElement).value as RecordFormat; }}>
              {(Object.keys(FORMAT_NAMES) as RecordFormat[]).map((f) => <option value={f}>{f === "mp4" ? $t("recordbutton.mp4_25_frames_a_second") : FORMAT_NAMES[f]}</option>)}
            </select>
          </label>
          <label>{$t("recordbutton.take_a_frame")}
            <select value={source.value} onChange={(e) => { source.value = (e.target as HTMLSelectElement).value as FrameSource; }}>
              {(Object.keys(SOURCE_NAMES) as FrameSource[]).map((s) => <option value={s}>{s === "display" ? $t("recordbutton.every_display") : $t("recordbutton.every_tick")}</option>)}
            </select>
          </label>
          <button class="btn small primary" onClick={() => void start()}>{$t("recordbutton.choose_file_and_start")}</button>
        </div>
      )}
    </span>
  );
}
