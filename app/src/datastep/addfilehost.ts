// "Add my own file": the calls to the host, and nothing else. The Rust side is `data_check_file` and
// `data_add_file`; on a host without them these reject with "Command ... not found" and the dialog says so. Every call the dialog
// makes goes through `AddFileApi`, so a test or a harness can stand in for the host.

import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { widenWorldInfo } from "./logic";
import type { WorldInfoWide } from "./types";
import type { CheckTarget, FileCheck, NewLayer } from "./addfilelogic";

export interface AddFileApi {
  /** The operating system's file chooser. Null when the user cancels. */
  pick(o?: { prj?: boolean }): Promise<string | null>;
  /** `data_check_file`. Read-only; works before the model exists. `prj` names a .prj the user chose for an .asc with none beside it. */
  check(target: CheckTarget, path: string, o: { kind: string | null; units: string | null; prj?: string | null }): Promise<FileCheck>;
  /** `data_add_file`. Copies, resamples and records the file; returns the widened world. Rejects with the host's words, writing nothing. */
  add(id: number, path: string, layer: NewLayer, o?: { prj?: string | null }): Promise<WorldInfoWide | null>;
}

export const addFileApi: AddFileApi = {
  async pick(o) {
    const picked = o?.prj
      ? await openDialog({ multiple: false, directory: false, title: "Choose the .prj file that came with the grid", filters: [{ name: "Projection files", extensions: ["prj"] }] })
      : await openDialog({
          multiple: false, directory: false, title: "Add my own file",
          filters: [{ name: "Grids and year-value tables", extensions: ["asc", "tif", "tiff", "csv"] }],
        });
    return typeof picked === "string" ? picked : null;
  },
  async check(target, path, o) {
    // camelCase argument names: Tauri turns `patch_size_m`-style Rust names into these.
    return normalizeCheck(await invoke("data_check_file", { target, path, kind: o.kind, units: o.units, prj: o.prj ?? null }));
  },
  async add(id, path, layer, o) {
    return widenWorldInfo(await invoke("data_add_file", { id, path, layer, prj: o?.prj ?? null }));
  },
};

/** A host answer with the lists it may leave out filled in, so the dialog never meets `undefined.map`. */
export function normalizeCheck(raw: unknown): FileCheck {
  const r = (raw ?? {}) as Partial<FileCheck>;
  return {
    ...r,
    format: r.format ?? "asc", bytes: r.bytes ?? 0, sha256: r.sha256 ?? "",
    suggestedName: r.suggestedName ?? "", suggestedKind: r.suggestedKind ?? "relief",
    refusals: r.refusals ?? [], warnings: r.warnings ?? [], notes: r.notes ?? [],
  };
}
