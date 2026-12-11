// The data panel's calls to the host. Only these two exist; the rest of
// the module is pure. A host may answer with a thinner shape than the one described here; `widenWorldInfo` fills it out.

import { invoke } from "@tauri-apps/api/core";
import { widenWorldInfo } from "./logic";
import type { WorldInfoWide } from "./types";

/** What the open model's folder holds: layers, variants, eras, era sets. Null for a model with no [landscape] table or no host answer. */
export async function loadWorldInfo(id: number): Promise<WorldInfoWide | null> {
  try { return widenWorldInfo(await invoke("landscape_world_info", { id })); } catch { return null; }
}

/** Makes the named era set the model's current one. One undoable model edit on the host. Rejects with the host's words. */
export async function setEraSet(id: number, name: string): Promise<WorldInfoWide | null> {
  return widenWorldInfo(await invoke("landscape_set_era_set", { id, name }));
}
