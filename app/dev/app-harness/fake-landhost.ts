// The Landscape tab's data panel on the fake host. Imported once by main.tsx after fake-tauri.ts. Nothing here runs in the
// app. Add `&landpanel=1` to open the Data panel when the model has opened, and one of:
//   `&datastep=empty`     a new place with a place and no data (the world a Build left, or a model after "Add a place")
//   `&datastep=dustbowl`  the Dust Bowl folder, two era sets (fake-datastep.ts)   `&datastep=fetched` a place with elevation and rain
//   `&datastep=noplace`   a model with no place          (no datastep flag: the same, null answer)
// `&view=eras|sources|chooser` stores the By era / By source choice (chooser: none stored, so the one-time chooser shows).
// and `&landhost=` for what a Get does:
//   ok      progress for each source, then the folder has the new layers      hold   stays at 60 percent (for a still frame)
//   fail    elevation loses the connection after 12 MB                  busy   rain waits twice, then gives up
//   cut2    rain is grayed (the host cannot get it)                           cut3   every Get is grayed (no real-places commands)
//   offline the browser says it is offline
// `&handoff=build|world|flat|failed` simulates the New place page's hand-off after Build (Build card, World card, flat world, failed Get).

import { effect } from "@preact/signals";
import { model } from "../../src/state";
import { setLandHost, type LandHost } from "../../src/datastep/landhost";
import { handOffBuild, showLandPanel } from "../../src/datastep/landstate";
import { buildPlanFor, defaultSelection, offersFor, type WorldInfoWide } from "../../src/datastep";
import type { GetRun } from "../../src/datastep/landlogic";
import { newRun } from "../../src/datastep/landlogic";
import { PENAGUILA } from "./datastep-fixtures";

const q = new URLSearchParams(location.search);
const scenario = q.get("landhost");
const ds = q.get("datastep");
const handoff = q.get("handoff");
type Args = Record<string, any>;

const PLACE: WorldInfoWide["place"] = { envelope: [713000, 749000, 4262000, 4289000], patchSizeM: 75, width: 480, height: 360, utmZone: 30, south: false, prj: "C:/harness/place.prj" };
const EMPTY: WorldInfoWide = { name: "Penàguila valley", era: 2026, eraLabel: "today", eraSet: null, eraSets: {}, groups: {}, uses: [], erasMixed: false, place: PLACE, layers: [] };
const layer = (name: string, kind: string, group: string, file: string, source: string, license: string, span?: [number, number]) => ({
  name, kind, group, era: null, file, basis: "observed", confidence: null, description: null, usedByModel: true, variants: [], source, license, span: span ?? null,
});
const GOT: WorldInfoWide["layers"] = [
  layer("elevation", "relief", "land", "data/elevation/elevation.tif", "Copernicus DEM GLO-30, ESA, Copernicus programme", "Free, with credit"),
  layer("rain", "series", "weather", "data/series/rain-monthly.csv", "CHIRPS v3, Climate Hazards Center, UC Santa Barbara", "Public domain and CC BY 4.0", [1981, 2025]),
];

let world: WorldInfoWide | null = ds === "empty" || (handoff && ds !== "noplace") ? structuredClone(EMPTY) : null;

if (scenario === "offline") Object.defineProperty(navigator, "onLine", { get: () => false, configurable: true });

const viewParam = q.get("view");
if (ds === "empty" || handoff || viewParam) {
  const t = (window as any).__TAURI_INTERNALS__;
  const orig: (cmd: string, args?: Args) => Promise<any> = t.invoke;
  t.invoke = async (cmd: string, args: Args = {}) => {
    if (cmd === "landscape_world_info" && world) return structuredClone(world);
    if (cmd === "settings_get" && viewParam) {
      const s = { ...(await orig(cmd, args)) };
      if (viewParam === "chooser") delete s.placeDataView; else s.placeDataView = viewParam;
      return s;
    }
    return orig(cmd, args);
  };
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

const fake: LandHost = {
  async capabilities() {
    if (scenario === "cut3") return { get: false, rain: false };
    return { get: true, rain: scenario !== "cut2" };
  },
  async get(_id, items, cb) {
    const job = Date.now() % 100000;
    let stop = false;
    const step = scenario === "hold" ? 60 : 8;
    void (async () => {
      let failed = false;
      for (const it of items) {
        const host = it.id;
        const total = it.id === "glo30" ? 32.7e6 : (it.years ? it.years.to - it.years.from + 1 : 45);
        const unit: "bytes" | "years" = it.id === "glo30" ? "bytes" : "years";
        for (let at = 0; at <= 100 && !stop; at += step) {
          if (scenario === "fail" && it.id === "glo30" && at >= 32) {
            cb.onProgress({ job, item: host, done: total * 0.37, total, unit, state: "failed", reason: "the connection was lost after 12 MB" });
            failed = true; break;
          }
          if (scenario === "busy" && it.id.startsWith("chirps") && at === 0) {
            for (let k = 1; k <= 2; k++) { cb.onProgress({ job, item: host, done: 0, total, unit, state: "waiting", waitS: 20 * k, tryN: k }); await wait(900); }
            cb.onProgress({ job, item: host, done: 0, total, unit, state: "failed", reason: "the server is busy", http: 429 });
            failed = true; break;
          }
          cb.onProgress({ job, item: host, done: (total * Math.min(at, 100)) / 100, total, unit, state: "running" });
          if (scenario === "hold" && at >= 60) { await new Promise(() => {}); }
          await wait(140);
        }
        if (stop || failed) break;
        cb.onProgress({ job, item: host, done: total, total, unit, state: "done" });
      }
      if (failed) { cb.onResult({ job, ok: false, cancelled: false, failed: items.filter((i) => i.id === "glo30").map((i) => i.id), info: null }); return; }
      if (stop) { cb.onResult({ job, ok: false, cancelled: true, failed: [], info: null }); return; }
      world = { ...(world ?? EMPTY), layers: [...(world?.layers ?? []).filter((l) => !items.some((i) => (i.id === "glo30" ? l.name === "elevation" : l.name === "rain"))), ...GOT.filter((l) => items.some((i) => (i.id === "glo30") === (l.name === "elevation")))], uses: ["elevation", "rain"] };
      cb.onResult({ job, ok: true, cancelled: false, failed: [], info: structuredClone(world) });
    })();
    return { job, cancel: async () => { stop = true; } };
  },
};

if (scenario || ds === "empty" || handoff || q.has("landpanel")) {
  setLandHost(fake);
  // "Add mine…" opens the real dialog through src/wiring.ts; `&addfile=` (fake-addfile.ts) fakes the host commands it calls.
}

if (q.has("landpanel") || handoff) {
  let done = false;
  effect(() => {
    if (!model.value || done) return;
    done = true;
    setTimeout(() => {
      const m = model.value!;
      if (q.has("landpanel")) showLandPanel();
      if (handoff) {
        const mode = scenario === "cut3" ? "cut3" : "live";
        const offers = offersFor(PENAGUILA, mode);
        const sel = defaultSelection("eras", { state: null, offers, today: 2026 });
        const plan = buildPlanFor({ view: "eras", selection: sel, offers, mode, area: PENAGUILA });
        let run: GetRun | undefined;
        if (handoff === "world") {
          const r = newRun(plan.items.filter((i) => i.kind === "get"));
          run = { ...r, finished: true, rows: r.rows.map((x) => ({ ...x, phase: "done" as const })) };
          world = { ...EMPTY, layers: GOT, uses: ["elevation", "rain"] };
        }
        handOffBuild({ modelId: m.id, name: "Penàguila valley", request: plan.request, plan, run });
      }
    }, 3500);
  });
}
