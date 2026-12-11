// The "Get NetLogo 7.0.4" button: shown wherever the app says NetLogo wasn't
// found. It downloads NetLogo's own installer after the click, shows progress, checks the file,
// and leaves running the installer to a second click. Then "Check again" repeats the engine's own
// lookup, and the button goes away once NetLogo 7.0.4 is found.

import { signal } from "@preact/signals";
import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText, on } from "../ipc";
import { engine } from "../state";
import {
  acceptEvent, buttonText, doneText, getView, shouldRestartEngine, GET_NETLOGO_LICENSE_NOTE, GET_NETLOGO_PINNED_NOTE, percent, progressText, runText,
  type GetProgress, type NetLogoGetInfo,
} from "./getnetlogologic";
import { ipc } from "../ipc";
import { $t } from "../i18n";

const info = signal<NetLogoGetInfo | null>(null);
const progress = signal<GetProgress | null>(null);
const message = signal<string | null>(null);
/** The downloaded file is being checked again before the installer runs. */
const checking = signal(false);

/** Looks again for NetLogo (the engine's own lookup) and what the button should say. */
export async function refreshGetNetLogo(): Promise<void> {
  try {
    info.value = await invoke<NetLogoGetInfo>("netlogo_get_info");
  } catch {
    // An older host without the command: no button.
    info.value = null;
  }
}

let listening = false;
export function listenToGetNetLogo() {
  if (listening) return;
  listening = true;
  // One handler for the whole page, however many buttons are mounted: a lookup when the window
  // comes back while NetLogo is missing and an installer was downloaded or run.
  window.addEventListener("focus", () => {
    if (info.value?.needed && (info.value.downloaded || progress.value?.state === "done")) void lookAfterFocus();
  });
  void on("netlogo-get-progress", (p) => {
    if (!acceptEvent(progress.value, p)) return;
    progress.value = p;
    // The host's own record (file kept, slot free) is the truth once a download has ended.
    if (p.state !== "downloading") void refreshGetNetLogo();
  });
}

/** Restarts the engine, which looks for NetLogo again, then refreshes the button. */
export async function checkNetLogoAgain(): Promise<void> {
  message.value = null;
  try {
    engine.value = await ipc.engineRestart();
  } catch (e) {
    message.value = `Couldn't look again: ${errorText(e)}`;
  }
  progress.value = null;
  await refreshGetNetLogo();
  if (info.value && info.value.needed) message.value = "NetLogo 7.0.4 still wasn't found. Finish the installer, then press Check again.";
}

async function start() {
  message.value = null;
  progress.value = { job: 0, state: "downloading", done: 0, total: info.value?.installer?.size ?? 0 };
  try {
    await invoke<number>("netlogo_get_start");
  } catch (e) {
    progress.value = null;
    message.value = errorText(e);
    // "Already downloading", say: the host's record decides what the page shows.
    await refreshGetNetLogo();
  }
}

async function runInstaller() {
  message.value = null;
  checking.value = true;
  try {
    await invoke<void>("netlogo_get_run_installer");
  } catch (e) {
    message.value = errorText(e);
    // The file was gone or changed: the page must not keep saying it is ready.
    progress.value = null;
    await refreshGetNetLogo();
  } finally {
    checking.value = false;
  }
}

/** The window came back to the front: look again, without touching the engine unless NetLogo was
 *  newly found. */
export async function lookAfterFocus(): Promise<void> {
  const before = info.value;
  await refreshGetNetLogo();
  if (shouldRestartEngine(before, info.value)) await checkNetLogoAgain();
}

/** The button and what follows it. Renders nothing when NetLogo 7.0.4 is found, or when it has no
 *  installer for this computer (the page's link to NetLogo's download page stays). */
export function GetNetLogo({ note = true }: { note?: boolean }) {
  useEffect(() => {
    listenToGetNetLogo();
    void refreshGetNetLogo();
  }, []);
  const view = getView(info.value, progress.value);
  const i = info.value?.installer;
  if (!view.show || !i) return null;
  const version = info.value!.version;
  return (
    <div class="get-netlogo">
      {view.state === "idle" && (
        <div class="actions">
          <button class="btn primary" onClick={() => void start()}>{buttonText(i, version)}</button>
        </div>
      )}
      {view.state === "downloading" && (
        <div>
          <progress max={100} value={percent(view.progress)} aria-label={`Downloading NetLogo ${version}`} style="width: 100%" />
          <div class="muted small" role="status">{progressText(view.progress, i.size)}</div>
          <div class="actions" style="margin-top: 6px">
            <button class="btn small" onClick={() => void invoke("netlogo_get_cancel")}>{$t("getnetlogo.cancel")}</button>
          </div>
        </div>
      )}
      {view.state === "done" && (
        <div>
          <p class="ok" role="status">{doneText(i, view.path)}</p>
          <div class="actions">
            <button class="btn primary" disabled={checking.value} onClick={() => void runInstaller()}>{runText(i.kind, checking.value)}</button>
            <button class="btn" onClick={() => void checkNetLogoAgain()}>{$t("getnetlogo.check_again")}</button>
          </div>
        </div>
      )}
      {view.state === "cancelled" && (
        <div>
          <p class="muted" role="status">{$t("getnetlogo.the_download_was_cancelled_nothing_was")}</p>
          <div class="actions"><button class="btn" onClick={() => void start()}>{buttonText(i, version)}</button></div>
        </div>
      )}
      {view.state === "failed" && (
        <div>
          <p class="err" role="alert">{view.error ?? "The download failed."}</p>
          <div class="actions"><button class="btn" onClick={() => void start()}>{$t("getnetlogo.try_again")}</button></div>
        </div>
      )}
      {message.value && <p class="muted" role="status">{message.value}</p>}
      {note && (
        <p class="muted small">{GET_NETLOGO_LICENSE_NOTE} {GET_NETLOGO_PINNED_NOTE}</p>
      )}
    </div>
  );
}
