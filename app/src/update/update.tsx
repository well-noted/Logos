// A newer Logos: the notice that says one is out, the install once the user agrees, and the
// Updates section of Settings. The host does the checking and the installing
// (crates/logos-app/src/update.rs); nothing is downloaded until the user presses Install and
// restart, and only the open model's own Save question stands between that and the restart.

import { signal } from "@preact/signals";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "preact/hooks";
import { $t } from "../i18n";
import { errorText } from "../ipc";
import { open as openUrl } from "../links";
import { closeModel, flushSaves, model, saveSettings, settings, showToast } from "../state";
import { nameId, Row, Section, Toggle } from "../settings/settingrow";
import { howKey, mainAction, noticeShown, percent, type Offer, type UpdateStatus } from "./updatelogic";

/** The newest version the host found, if newer than this one. */
export const offer = signal<Offer | null>(null);
/** The version whose notice the user put off with Not now, for this session. */
const dismissed = signal<string | null>(null);
/** The install under way: its percent (null before the size is known), or null when none is. */
const installing = signal<{ version: string; percent: number | null } | null>(null);

/** Listens for the host's background check. Called once at start. */
export function watchUpdates() {
  void listen<Offer>("update-available", (e) => { offer.value = e.payload; }).catch(() => {});
  void listen<{ received: number; total: number | null }>("update-progress", (e) => {
    const i = installing.value;
    if (i) installing.value = { ...i, percent: percent(e.payload.received, e.payload.total) };
  }).catch(() => {});
}

function skip(version: string) {
  void saveSettings({ updateSkip: version });
}

/** Install and restart: the open model's work is saved or the user keeps it open (its own Save
 * question, and any run still going, decide), then the host downloads, checks and installs. */
export async function installUpdate(o: Offer) {
  try { await flushSaves(); } catch { /* the Save question below still asks */ }
  const name = model.value?.name;
  if (!(await closeModel())) {
    showToast($t("update.kept_open", { version: o.version, name: name ?? "" }));
    return;
  }
  installing.value = { version: o.version, percent: null };
  try {
    // On Windows the host closes Logos to run the installer, which starts it again.
    await invoke("update_install", { version: o.version });
  } catch (e) {
    installing.value = null;
    showToast($t("update.failed", { error: errorText(e) }));
  }
}

/** The notice at the bottom of the window. */
export function UpdateNotice() {
  const o = offer.value;
  const i = installing.value;
  if (i) {
    return (
      <div class="toast" role="status" aria-live="polite" data-update-notice>
        <span>{i.percent === null ? $t("update.installing", { version: i.version })
          : i.percent >= 100 ? $t("update.restarting", { version: i.version })
          : $t("update.downloading", { version: i.version, percent: i.percent })}</span>
      </div>
    );
  }
  if (!o || !noticeShown(o, settings.value.updateSkip as string | undefined, dismissed.value)) return null;
  const action = mainAction(o);
  return (
    <div class="toast" role="status" aria-live="polite" data-update-notice>
      <span><strong>{$t("update.title", { version: o.version })}</strong>{" "}
        {action === "install" ? $t("update.body_install") : $t("update.body_page")}</span>
      {action === "install"
        ? <button class="btn small primary" onClick={() => void installUpdate(o)}>{$t("update.install")}</button>
        : <button class="btn small primary" onClick={() => openUrl(o.page)}>{$t("update.open_page")}</button>}
      {action === "install" && <button class="btn small" onClick={() => openUrl(o.page)}>{$t("update.whats_new")}</button>}
      <button class="btn small" onClick={() => { dismissed.value = o.version; }}>{$t("update.later")}</button>
      <button class="btn small" onClick={() => { dismissed.value = o.version; skip(o.version); }}>{$t("update.skip")}</button>
    </div>
  );
}

/** Settings > Updates. */
export function UpdatesPage() {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [checking, setChecking] = useState(false);
  useEffect(() => { void invoke<UpdateStatus>("update_status").then(setStatus).catch(() => {}); }, []);
  const on = settings.value.updateCheck !== false;
  const skipped = settings.value.updateSkip as string | undefined;
  const checkNow = async () => {
    setChecking(true);
    try {
      const s = await invoke<UpdateStatus>("update_check_now");
      setStatus(s);
      offer.value = s.offer;
      // Asking again shows the notice again, even for a version put off with Not now.
      dismissed.value = null;
    } catch (e) {
      setStatus((s) => s && { ...s, error: errorText(e) });
    } finally { setChecking(false); }
  };
  const o = status?.offer ?? null;
  return (
    <Section title={$t("settingsection.Updates")}>
      <Row id="update-check" note={status && $t(howKey(status.packaging))}>
        <Toggle id="update-check" on={on} onChange={(v) => void saveSettings({ updateCheck: v })} />
      </Row>
      <Row id="update-now" note={
        checking ? $t("update.checking")
          : !status || status.checkedAt === null ? $t("update.status_never")
          : status.error ? $t("update.status_failed", { error: status.error })
          : o ? $t("update.status_offer", { version: o.version, current: status.current })
          : $t("update.status_current", { current: status.current })}>
        <button class="btn" aria-labelledby={nameId("update-now")} disabled={checking} onClick={() => void checkNow()}>{$t("update.check_now")}</button>
      </Row>
      {o && !checking && !status?.error && (
        <div class="set-sub actions">
          {mainAction(o) === "install"
            ? <button class="btn primary" onClick={() => void installUpdate(o)}>{$t("update.install")}</button>
            : <button class="btn primary" onClick={() => openUrl(o.page)}>{$t("update.open_page")}</button>}
          {o.notes && <p class="set-note" style="white-space: pre-wrap">{o.notes}</p>}
        </div>
      )}
      {skipped && (
        <div class="set-sub">
          <span class="set-note">{$t("update.skipped", { version: skipped })}</span>{" "}
          <button class="btn small" onClick={() => void saveSettings({ updateSkip: undefined })}>{$t("update.unskip")}</button>
        </div>
      )}
    </Section>
  );
}
