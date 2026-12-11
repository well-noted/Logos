// The optional MapLibre package: what Settings
// says about it. Pure text and version logic, so it runs under node's test runner.
import { $t } from "../i18n";

/** What the host reports (`maplibre_pkg::Status`, crates/logos-app/src/maplibre_pkg.rs). */
export interface MapPackage {
  installed: string | null;
  files: number;
  bytes: number;
  pinnedVersion: string;
  url: string;
  size: number;
  license: string;
  sha256: string;
  sourcePage: string;
  dir: string | null;
}

/** A size for people: "5.1 MB". */
export function formatBytes(n: number): string {
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KB`;
  return `${n} bytes`;
}

/** What will be downloaded, before the user presses the button. */
export function offerText(p: MapPackage): string {
  return $t("maplibrelogic.maplibre_gl_js_version_license_size", { version: p.pinnedVersion, license: p.license, size: formatBytes(p.size), host: hostOf(p.url) });
}

export function hostOf(url: string): string {
  try { return new URL(url).host; } catch { return url; }
}

/** The line that says whether the package is installed. */
export function installedText(p: MapPackage): string {
  return p.installed
    ? $t("maplibrelogic.installed_maplibre_version_files_size", { version: p.installed, files: p.files, size: formatBytes(p.bytes) })
    : $t("maplibrelogic.not_installed_the_3d_view_s_own");
}

/** Compares dotted version numbers; negative when `a` is older. Non-numeric parts count as 0. */
export function compareVersions(a: string, b: string): number {
  const pa = a.split(".").map((x) => parseInt(x, 10) || 0), pb = b.split(".").map((x) => parseInt(x, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d) return d;
  }
  return 0;
}

/** What "Check for updates" says, given the newest release found. */
export function updateText(p: MapPackage, latest: string): string {
  if (compareVersions(latest, p.pinnedVersion) > 0) {
    return $t("maplibrelogic.maplibre_latest_is_out", { latest, pinned: p.pinnedVersion });
  }
  if (p.installed && compareVersions(p.installed, p.pinnedVersion) < 0) {
    return $t("maplibrelogic.maplibre_installed_is_installed_pinned_is", { installed: p.installed, pinned: p.pinnedVersion });
  }
  return $t("maplibrelogic.maplibre_pinned_is_the_newest_release", { pinned: p.pinnedVersion });
}

/** What installing the whole map downloads, for the New place page: MapLibre and every map background not installed yet. */
export function installMapOffer(lib: Pick<MapPackage, "installed" | "size"> | null, packs: { installed: boolean; size: number }[]): { bytes: number; label: string; note: string } {
  const bytes = (lib && !lib.installed ? lib.size : 0) + packs.filter((p) => !p.installed).reduce((n, p) => n + p.size, 0);
  const mb = Math.max(1, Math.round(bytes / (1024 * 1024)));
  return {
    bytes,
    label: $t("maplibrelogic.install_the_map_about_mb_mb", { mb }),
    note: $t("maplibrelogic.to_pick_on_a_map_install_the_map", { mb }),
  };
}
