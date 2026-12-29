// What the updater shows, kept apart from the components so the tests can run it. The host
// (crates/logos-app/src/update.rs) checks the release file and says how this copy was installed;
// this decides which words and buttons go with that.

/** How this copy of Logos was installed (`update::Packaging`). */
export type Packaging = "windowsInstaller" | "linuxTarball" | "macApp" | "other";

/** A newer version (`update::Offer`). */
export interface Offer {
  version: string;
  /** Plain text: shown as text, never as HTML. */
  notes: string;
  date: string | null;
  /** The release page, made by the host from the version. */
  page: string;
  /** Whether this copy installs it itself. */
  installable: boolean;
}

/** What the host knows (`update::Status`). */
export interface UpdateStatus {
  packaging: Packaging | null;
  current: string;
  offer: Offer | null;
  /** Seconds since 1970. */
  checkedAt: number | null;
  error: string | null;
}

/** Whether the notice for `offer` is shown: not for a version the user skipped, nor after Not now
 * for that version in this session. */
export function noticeShown(offer: Offer | null, skipped: string | undefined, dismissed: string | null): boolean {
  return !!offer && offer.version !== skipped && offer.version !== dismissed;
}

/** The main button: install where this copy can, else the release page. */
export function mainAction(offer: Offer): "install" | "page" {
  return offer.installable ? "install" : "page";
}

/** The download's progress as a whole percent, or null when the size isn't known. */
export function percent(received: number, total: number | null): number | null {
  if (!total || total <= 0) return null;
  return Math.max(0, Math.min(100, Math.floor((received / total) * 100)));
}

/** The key of the sentence that says how this copy gets updates. */
export function howKey(p: Packaging | null): "update.how_windows" | "update.how_linux" | "update.how_mac" | "update.how_other" {
  switch (p) {
    case "windowsInstaller": return "update.how_windows";
    case "linuxTarball": return "update.how_linux";
    case "macApp": return "update.how_mac";
    default: return "update.how_other";
  }
}
