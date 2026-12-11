// The New place page on the fake host. Imported once by main.tsx after fake-tauri.ts; it wraps the fake invoke and
// the event plumbing, so fake-tauri.ts needs no edit. Add `&features=model-new-from-place,real-places-fetch,real-places-rain`
// for live Gets (leave out real-places-fetch for the flat world; real-places-rain to see rain unavailable), then:
//   &newplace=where|detail|data|build   opens the page at that step, with the Penàguila valley box typed in
//   &newplace=building                  presses Build: the model is made and the Gets run (fake progress events)
//   &npview=eras|sources|chooser        the data panel's view (chooser: no choice stored, the one-time chooser shows)
//   &npstall                            progress stops part way (elevation 62%, rain waiting on the busy server), for stills
//   &npfail=glo30,chirps3               those sources fail; &npoffline: offline
//   &npaddfile                          registers a stand-in "Add my own file" dialog and carries one checked file
// With `&welcome` the page opens on the start screen (no model open) instead of as a tab.
// Host calls faked: real_places_plan, real_places_import (+ "real-places-progress" / "real-places-done" events),
// real_places_cancel, data_add_file. place_summary and model_new_from_place are fake-tauri.ts's.

import { effect } from "@preact/signals";
import { model } from "../../src/state";
import { addPendingFile, online, openNewPlace, registerAddFileOpener } from "../../src/newplace/hooks";
import { edges, step } from "../../src/newplace/store";
import type { PendingAddFile, StepId } from "../../src/newplace/logic";

const q = new URLSearchParams(location.search);
const scenario = q.get("newplace");
type Args = Record<string, any>;

const t = (window as any).__TAURI_INTERNALS__;
const callbacks = new Map<number, (e: unknown) => void>();
const listeners: { event: string; handler: number }[] = [];
const origTransform = t.transformCallback;
t.transformCallback = (cb: (e: unknown) => void, once?: boolean) => { const id = origTransform(cb, once); callbacks.set(id, cb); return id; };
let eventId = 1;
function emit(event: string, payload: unknown): void {
  for (const l of listeners) if (l.event === event) callbacks.get(l.handler)?.({ event, id: eventId++, payload });
}

const stall = q.has("npstall");
const failing = new Set((q.get("npfail") ?? "").split(",").filter(Boolean));
const jobs = new Map<number, { cancelled: boolean }>();
let nextJob = 41;
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

const TITLES: Record<string, { title: string; license: string; bytes: number | null; unit: "bytes" | "years" }> = {
  glo30: { title: "Copernicus DEM GLO-30", license: "Free with credit", bytes: 34_288_000, unit: "bytes" },
  chirps3: { title: "CHIRPS v3", license: "CC BY 4.0", bytes: null, unit: "years" },
  chirps2: { title: "CHIRPS v2.0", license: "Public domain", bytes: null, unit: "years" },
};

async function runJob(job: number, approved: string[], want: Args): Promise<void> {
  const failed: string[] = [];
  for (const source of approved) {
    const s = TITLES[source] ?? { title: source, license: "", bytes: 1_000_000, unit: "bytes" as const };
    const years = want.rain && source === want.rain.source ? want.rain.to - want.rain.from + 1 : 1;
    const total = s.unit === "bytes" ? s.bytes ?? 1_000_000 : years;
    for (let k = 1; k <= 10; k++) {
      await wait(250);
      if (jobs.get(job)?.cancelled) { emit("real-places-progress", { job, item: source, done: Math.round((total * (k - 1)) / 10), total, unit: s.unit, state: "cancelled" }); emit("real-places-done", { job, ok: false, cancelled: true, failed }); return; }
      if (failing.has(source) && k === 4) {
        failed.push(source);
        emit("real-places-progress", { job, item: source, done: Math.round(total * 0.3), total, unit: s.unit, state: "failed", reason: s.unit === "bytes" ? "the connection was lost after 9.8 MB" : "the server sent an error (code 503)", http: s.unit === "bytes" ? undefined : 503 });
        break;
      }
      if (stall && source === "glo30" && k === 6) { emit("real-places-progress", { job, item: source, done: Math.round(total * 0.62), total, unit: s.unit, state: "running" }); break; }
      if (stall && source !== "glo30" && k === 3) { emit("real-places-progress", { job, item: source, done: 12, total, unit: s.unit, state: "waiting", waitS: 15, tryN: 2 }); return; }
      emit("real-places-progress", { job, item: source, done: Math.round((total * k) / 10), total, unit: s.unit, state: k === 10 ? "done" : "running" });
    }
    if (stall && source === "glo30") continue;
  }
  if (stall) return; // Left running for the still.
  emit("real-places-done", { job, ok: failed.length === 0, cancelled: false, failed });
}

const orig: (cmd: string, args?: Args) => Promise<any> = t.invoke;
t.invoke = async (cmd: string, args: Args = {}) => {
  switch (cmd) {
    case "plugin:event|listen": {
      const id = await orig(cmd, args);
      listeners.push({ event: args.event, handler: args.handler });
      return id;
    }
    case "settings_get": {
      const s = await orig(cmd, args);
      const v = q.get("npview");
      if (!v) return s;
      const out = { ...s };
      if (v === "chooser") delete out.placeDataView; else out.placeDataView = v;
      return out;
    }
    case "real_places_plan": {
      const want = args.want ?? {};
      const presses = [
        ...(want.elevation ? ["glo30"] : []),
        ...(want.rain ? [want.rain.source as string] : []),
      ].map((source) => ({ source, title: TITLES[source]?.title ?? source, license: TITLES[source]?.license ?? "", bytes: TITLES[source]?.bytes ?? null, estimate: !TITLES[source]?.bytes }));
      return { presses, totalBytes: presses.reduce((n, p) => n + (p.bytes ?? 0), 0), unknownCount: presses.filter((p) => p.bytes === null).length };
    }
    case "real_places_import": {
      const job = nextJob++;
      jobs.set(job, { cancelled: false });
      void runJob(job, args.approved ?? [], args.want ?? {});
      return job;
    }
    case "real_places_cancel": { const j = jobs.get(args.job); if (j) j.cancelled = true; return null; }
    case "data_add_file": { await wait(200); return { name: "place", eraLabel: null, layers: [] }; }
    case "model_set_place": { await wait(200); return { envelope: [0, 3000, 0, 3000], patchSizeM: args.patchSizeM, width: 100, height: 100, utmZone: 30, south: false, crs: "WGS 84 / UTM zone 30N", prj: "data/place.prj" }; }
    default: return orig(cmd, args);
  }
};

if (q.has("npoffline")) online.value = false;

const PEN = { west: "-0.52", south: "38.60", east: "-0.20", north: "38.85" };
const fakeEntry = (name: string): PendingAddFile => ({
  path: `C:/Users/me/Documents/${name}.asc`, fileName: `${name}.asc`,
  layer: { name, kind: "relief", group: "land", era: 1912, eraTo: null, basis: "observed", variable: "terraces", units: "m", source: "My own field work", license: "CC BY 4.0", attested: true, siteAnswer: null },
  summary: { name, kind: "Height of the land", variable: "terraces", era: 1912, short: "terraces 1912", source: "My own field work", license: "CC BY 4.0", attested: true },
});
if (q.has("npaddfile")) {
  registerAddFileOpener(async () => fakeEntry(`my-file-${Math.floor(Math.random() * 100)}`));
  addPendingFile(fakeEntry("terraces-1912"));
}

if (scenario) {
  const target: StepId = scenario === "building" ? "build" : (scenario as StepId);
  let done = false;
  const go = async () => {
    if (done) return;
    done = true;
    await wait(300);
    edges.value = PEN;
    openNewPlace();
    for (const s of ["where", "detail", "data", "build"] as StepId[]) {
      step.value = s;
      await wait(120);
      if (s === target) break;
    }
    if (scenario === "building") {
      await wait(300);
      document.querySelector<HTMLElement>('[data-tour="newplace.build"]')?.click();
    }
  };
  if (q.has("welcome")) void go();
  else effect(() => { if (model.value) void go(); });
}
