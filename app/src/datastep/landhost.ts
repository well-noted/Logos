// The Landscape tab's calls to the real-places host. Kept apart from the New place page's own adapter on purpose, but the
// shapes are the same as those in newplace/host.ts, copied here:
//
//   real_places_plan   { id, want }            -> { presses:[{source,title,license,bytes|null,estimate}], totalBytes, unknownCount }
//   real_places_import { id, want, approved }  -> JobId (number)       approved: the sources the user pressed
//   real_places_cancel { job }                 -> ()
//   want = { elevation, landCover, waterways, rain: { source, from, to } | null }; source ids: glo30, chirps3, chirps2
// Events: "real-places-progress" { job, item, done, total, unit?, state?, reason?, http?, waitS?, tryN? } and
//         "real-places-done" { job, ok, cancelled, failed:[source], worldInfo? }.
// What the build can do: the feature `real-places-fetch` (and the command `real_places_import`) for any Get, `real-places-rain` for rain.
// One interface (`LandHost`) so the app harness can swap in a fake with progress and cancel (dev/app-harness/fake-landhost.ts).

import { connectElevation, showPlaceData } from "./connectelev";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { featureOn } from "../features";
import { hostLacks } from "../ipc";
import { widenWorldInfo } from "./logic";
import type { PressItem } from "./logic";
import { approvedFromPlan, broughtElevation, wantFor, type DoneEvent, type FetchPlanDto, type LandCaps, type ProgressEvent } from "./landlogic";
import type { WorldInfoWide } from "./types";

export interface LandGetCallbacks {
  onProgress: (e: ProgressEvent) => void;
  onResult: (e: DoneEvent & { info: WorldInfoWide | null }) => void;
}

export interface LandGetJob {
  job: number;
  /** Asks the host to stop; the done event says how it ended. */
  cancel: () => Promise<void>;
}

export interface LandHost {
  /** What this build can get, from its features. */
  capabilities(id: number): Promise<LandCaps>;
  /** Plans the pressed items and starts the Get for them; approving exactly what was pressed. Rejects with the host's words. */
  get(id: number, items: PressItem[], cb: LandGetCallbacks): Promise<LandGetJob>;
}

/** The real host. */
export const tauriLandHost: LandHost = {
  async capabilities() {
    return { get: featureOn("real-places-fetch") && !hostLacks("real_places_import"), rain: featureOn("real-places-rain") };
  },

  async get(id, items, cb) {
    const want = wantFor(items);
    const plan = await invoke<FetchPlanDto>("real_places_plan", { id, want });
    const approved = approvedFromPlan(items, plan);
    if (!approved.length) throw "The data host has nothing for what you pressed.";
    const offs: UnlistenFn[] = [];
    let job: number | null = null;
    const early: ProgressEvent[] = [];
    let earlyDone: DoneEvent | null = null;
    // Listen before starting, so the first events are not lost; events carry their job id and are matched once it is known.
    const finish = (d: DoneEvent) => {
      offs.forEach((u) => u());
      let info: WorldInfoWide | null = null;
      try { info = widenWorldInfo(d.worldInfo); } catch { info = null; }
      // The model reads the elevation before the page hears the job is over, so the Add panels see `elevation`.
      void (broughtElevation(d) ? connectElevation(id) : Promise.resolve(null)).then(() => (d.ok ? showPlaceData(id) : null)).then(() => cb.onResult({ ...d, info }));
    };
    offs.push(await listen<ProgressEvent>("real-places-progress", (e) => { if (job === null) early.push(e.payload); else if (e.payload.job === job) cb.onProgress(e.payload); }));
    offs.push(await listen<DoneEvent>("real-places-done", (e) => { if (job === null) earlyDone = e.payload; else if (e.payload.job === job) finish(e.payload); }));
    try {
      job = await invoke<number>("real_places_import", { id, want, approved });
    } catch (e) {
      offs.forEach((u) => u());
      throw e;
    }
    const mine = job;
    for (const p of early) if (p.job === mine) cb.onProgress(p);
    const held = earlyDone as DoneEvent | null;
    if (held && held.job === mine) finish(held);
    return { job: mine, cancel: async () => { await invoke("real_places_cancel", { job: mine }).catch(() => {}); } };
  },
};

let current: LandHost = tauriLandHost;
/** The host the Landscape tab uses. The harness swaps in a fake; nothing else calls this. */
export const setLandHost = (h: LandHost) => { current = h; };
export const landHost = (): LandHost => current;
