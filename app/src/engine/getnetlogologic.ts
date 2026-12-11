// The words and choices of the "Get NetLogo 7.0.4" button (kept apart from the page so they can
// be tested). The host (`crates/logos-app/src/netlogo_get.rs`) owns the URL, size and SHA-256.

import { formatBytes } from "../map/maplibrelogic";

export interface NetLogoInstaller {
  fileName: string;
  size: number;
  kind: "windowsMsi" | "macDmg" | "linuxTgz";
  url: string;
  /** The private folder of the latest download, once there is one. */
  folder: string | null;
}

export interface NetLogoGetInfo {
  /** NetLogo 7.0.4 was not found by the engine's own lookup. */
  needed: boolean;
  version: string;
  installer: NetLogoInstaller | null;
  downloaded: string | null;
  downloading: boolean;
}

export type GetState = "idle" | "downloading" | "done" | "failed" | "cancelled";

/** The host's `netlogo-get-progress` event. */
export interface GetProgress {
  job: number;
  state: Exclude<GetState, "idle">;
  done: number;
  total: number;
  path?: string | null;
  error?: string | null;
}

/** What the page shows for the button: nothing, or the state it is in. */
export type GetView =
  | { show: false }
  | { show: true; state: GetState; progress: GetProgress | null; path: string | null; error: string | null };

/** Whether the button shows, and in which state. It shows only while NetLogo 7.0.4 is not found
 *  and there is an installer for this computer (or a download still going). */
export function getView(info: NetLogoGetInfo | null, progress: GetProgress | null): GetView {
  if (!info || !info.needed || !info.installer) return { show: false };
  if (progress) {
    return { show: true, state: progress.state, progress, path: progress.path ?? null, error: progress.error ?? null };
  }
  if (info.downloading) return { show: true, state: "downloading", progress: null, path: null, error: null };
  if (info.downloaded) return { show: true, state: "done", progress: null, path: info.downloaded, error: null };
  return { show: true, state: "idle", progress: null, path: null, error: null };
}

/** The share of the file received, 0 to 100, whole numbers. */
export function percent(p: GetProgress | null): number {
  if (!p || p.total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.floor((p.done / p.total) * 100)));
}

export function progressText(p: GetProgress | null, size: number): string {
  if (!p || p.done <= 0) return `Starting the download (${formatBytes(size)})…`;
  return `${formatBytes(p.done)} of ${formatBytes(p.total)} (${percent(p)}%)`;
}

export function buttonText(i: NetLogoInstaller, version: string): string {
  return `Get NetLogo ${version} (${formatBytes(i.size)})`;
}

/** What the second button does, by kind of installer. */
export function runText(kind: NetLogoInstaller["kind"], checking = false): string {
  if (checking) return "Checking the file…";
  return kind === "linuxTgz" ? "Open the folder" : "Run the installer";
}

/** Whether coming back to the window should restart the engine: only when the look-up has newly
 *  found NetLogo (it was missing, now it isn't). Otherwise the engine, and any model running on it,
 *  is left alone; the user's Check again button is the other way to restart it. */
export function shouldRestartEngine(before: NetLogoGetInfo | null, after: NetLogoGetInfo | null): boolean {
  return !!before && before.needed && !!after && !after.needed;
}

/** Whether an event belongs to the download the page is following: a late event of an older
 *  job (a lower number) is dropped. Job 0 is the page's own placeholder before the host answers. */
export function acceptEvent(current: GetProgress | null, event: GetProgress): boolean {
  return !current || current.job === 0 || event.job >= current.job;
}

/** The sentence after a successful download: what was checked, and what to do next. */
export function doneText(i: NetLogoInstaller, path: string | null): string {
  const where = path ?? i.folder ?? "a private folder in your temporary folder";
  if (i.kind === "linuxTgz") {
    return `Downloaded and checked: ${where}. NetLogo for Linux is a tar file: unpack it into your home folder (tar -xzf "${where}" -C ~), then press Check again.`;
  }
  return `Downloaded and checked: ${where}. Press the button to run the installer yourself, and when it finishes, restart Logos or press Check again.`;
}

/** The line for the page that says what NetLogo is, once, wherever the button shows. */
export const GET_NETLOGO_LICENSE_NOTE =
  "NetLogo is separate software with its own license (GPL); Logos doesn't include it. The button downloads NetLogo's own installer from downloads.netlogo.org, only when you press it.";

/** Why the pinned version, for the button's note. */
export const GET_NETLOGO_PINNED_NOTE =
  "It gets 7.0.4, not the newest NetLogo, because Logos's results match NetLogo 7.0.4's number for number.";
