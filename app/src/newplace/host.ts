// The New place page's calls to the host, all in one place so the Rust commands can be matched to them and the app
// harness can fake them (dev/app-harness/fake-newplace.ts). Build runs them in this order:
//
//   1. model_new_from_place { path, area: {west, south, east, north}, patchSizeM } -> ModelView
//      Through state.ts newModelFromPlace: closes the open model first, opens the new one, modelTab = "landscape".
//   2. data_add_file { id, path, layer: NewLayer } -> WorldInfo                       (once per pending file of yours)
//   3. real_places_plan { id, want: Want } -> FetchPlanDto
//        Want = { elevation: bool, landCover: bool, waterways: bool, rain: { source: "chirps3" | "chirps2", from, to } | null }
//        FetchPlanDto = { presses: [{ source, title, license, bytes: u64 | null, estimate: bool }], totalBytes, unknownCount }
//        `source` is the catalog's offer id (app/src/datastep/catalog.json): "glo30", "chirps3", "chirps2".
//      real_places_import { id, want: Want, approved: [source] } -> JobId (u64)          (the press is the authorization)
//        events "real-places-progress" { job, item: source, done, total, unit?: "bytes" | "years" | "months",
//                                        state?: "running" | "waiting" | "done" | "failed" | "cancelled",
//                                        reason?: String, http?: u16, waitS?: u32, tryN?: u32 }
//        event  "real-places-done"     { job, ok: bool, cancelled: bool, failed: [source], worldInfo?: WorldInfo }
//      real_places_cancel { job } -> ()
//
// Build makes the model first (call 1), so the data calls target the open model by id: no region spec for a model that
// does not exist yet is needed.

import { connectElevation, showPlaceData } from "../datastep/connectelev";
import { broughtElevation } from "../datastep/landlogic";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { errorText, missingCommand, noteMissing } from "../ipc";
import { model, newModelFromPlace } from "../state";
import type { PlaceArea } from "./placelogic";
import type { ProgressEvent, Want } from "./logic";

export interface FetchPlanDto {
  presses: { source: string; title: string; license: string; bytes: number | null; estimate: boolean }[];
  /** The rain's presses, listed apart from `presses`. */
  rain?: { source: string }[];
  totalBytes: number;
  unknownCount: number;
}
export interface DoneEvent { job: number; ok: boolean; cancelled: boolean; failed: string[]; /** The sources the host wrote into the folder (absent from an older host). */ written?: string[]; worldInfo?: unknown; result?: unknown }

export interface GetsRun {
  job: number;
  /** Resolves when the host sends `real-places-done` for this job. */
  finished: Promise<DoneEvent>;
}

/** Makes the model and opens it (step 1 of Build). The id of the new model, or null when it was not made (a toast said why). */
export async function createModel(path: string, area: PlaceArea, patchSizeM: number): Promise<number | null> {
  const ok = await newModelFromPlace(path, area, patchSizeM);
  return ok ? model.value?.id ?? null : null;
}

/** Copies one pending file of yours into the new model's folder. Rejects with the host's words. */
export async function addFile(id: number, path: string, layer: Record<string, unknown>): Promise<unknown> {
  return invoke("data_add_file", { id, path, layer });
}

/**
 * Plans and starts the Gets. Progress for this job goes to `onProgress`; events that arrive before the job id is known
 * are held and replayed. Rejects when the plan or the import is refused (the host's words, or "not in this build").
 */
export async function startGets(id: number, want: Want, onProgress: (e: ProgressEvent) => void): Promise<GetsRun> {
  const plan = await invoke<FetchPlanDto>("real_places_plan", { id, want });
  // Rain is listed apart from the other presses; the host runs only what is approved, so it must be named too.
  const approved = [...plan.presses, ...(plan.rain ?? [])].map((p) => p.source);
  let job: number | null = null;
  const early: ProgressEvent[] = [];
  let finish!: (d: DoneEvent) => void;
  const finished = new Promise<DoneEvent>((r) => { finish = r; });
  let earlyDone: DoneEvent | null = null;
  const offs: UnlistenFn[] = [];
  // The model reads the downloaded elevation before the page hears the job is over.
  const doneThenConnect = async (d: DoneEvent) => { if (broughtElevation(d)) await connectElevation(id); if (d.ok) await showPlaceData(id); finish(d); };
  offs.push(await listen<ProgressEvent>("real-places-progress", (e) => {
    if (job === null) early.push(e.payload);
    else if (e.payload.job === job) onProgress(e.payload);
  }));
  offs.push(await listen<DoneEvent>("real-places-done", (e) => {
    if (job === null) earlyDone = e.payload;
    else if (e.payload.job === job) void doneThenConnect(e.payload);
  }));
  try {
    job = await invoke<number>("real_places_import", { id, want, approved });
  } catch (err) {
    for (const off of offs) off();
    throw err;
  }
  for (const e of early) if (e.job === job) onProgress(e);
  const held = earlyDone as DoneEvent | null;
  if (held && held.job === job) void doneThenConnect(held);
  void finished.then(() => { for (const off of offs) off(); });
  return { job, finished };
}

/** Stops a running job. The host keeps parts already downloaded and adds nothing half-finished. */
export async function cancelGets(job: number): Promise<void> {
  await invoke("real_places_cancel", { job }).catch(() => {});
}

/** Plain words for a refused host call; a missing command is noted so menus can say so. */
export function hostWords(e: unknown, what: string): string {
  if (noteMissing(e) || missingCommand(e)) return `This build of Logos can't ${what} yet.`;
  return errorText(e);
}
