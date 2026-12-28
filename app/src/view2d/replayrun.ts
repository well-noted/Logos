// Replaying a run (Run menu): the run since the last setup, or one whose journal a recording of the view left beside its file
// (`<recording>.run.json`). The host makes it again in the open model's view with the same buttons, commands and clicks, and says at the
// end whether it was exactly the same run (crates/logos-app/src/session/mouse.rs). With the setting on, the clicks show as pulses.

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { signal } from "@preact/signals";
import { errorText, ipc, on } from "../ipc";
import { addLog, model, showToast } from "../state";

/** Whether a replay is under way in the open model. */
export const replayingRun = signal(false);

let listening = false;
function listen() {
  if (listening) return;
  listening = true;
  void on("model-replay", (e) => {
    if (e.model !== model.value?.id) return;
    replayingRun.value = e.running;
    if (!e.running && e.said) {
      addLog(e.exact ? "info" : "warning", e.said);
      showToast(e.said);
    }
  });
}

// A replay can also be started by another client of the host (the local API), so its end is always reported.
listen();

/** Replays the run so far, or (`fromFile`) one a recording left; asks for its file first. */
export async function replayRun(fromFile: boolean) {
  const m = model.value;
  if (!m) return;
  listen();
  let path: string | null = null;
  if (fromFile) {
    const chosen = await openDialog({ title: "Replay a recorded run", multiple: false, filters: [{ name: "Recorded run", extensions: ["json"] }] });
    if (typeof chosen !== "string") return;
    path = chosen;
  }
  try {
    await ipc.replay(m.id, path);
  } catch (e) {
    showToast(`Can't replay: ${errorText(e)}`);
  }
}
