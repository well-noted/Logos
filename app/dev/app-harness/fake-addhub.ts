// The "Add to this model" hub on the fake host. Imported once by main.tsx after fake-tauri.ts, it wraps the fake
// invoke, so fake-tauri.ts needs no edit. `&hub=none|part|full|noplace` opens the hub when the model has opened:
//   none     a place (Salt River, no data), nothing else added
//   part     the place with 3 layers (one a stand-in), a behavior module for sheep
//   full     everything, with continuous time in the code
//   noplace  no place at all
// `&integ=1` registers stand-ins for the parts outside this harness (Module Library, data panel, add a place), to
// show the hub with them.

import { effect } from "@preact/signals";
import { model } from "../../src/state";
import { openAddHub } from "../../src/addhub/open";
import { registerAddPlaceOpener, registerDataStepOpener, registerLibraryOpener } from "../../src/addhub/registry";

const q = new URLSearchParams(location.search);
const scenario = q.get("hub");
type Args = Record<string, any>;

if (scenario) {
  const t = (window as any).__TAURI_INTERNALS__;
  const orig: (cmd: string, args?: Args) => Promise<any> = t.invoke;
  const place = scenario !== "noplace";
  const layers = scenario === "none" || !place ? [] : [
    { name: "elevation", kind: "relief", basis: "real", confidence: 0.9, description: null },
    { name: "rainfall", kind: "rain", basis: "reconstructed", confidence: 0.5, description: null },
    { name: "vegetation", kind: "vegetation", basis: "stand-in", confidence: 0.3, description: null },
  ];
  t.invoke = async (cmd: string, args: Args = {}) => {
    switch (cmd) {
      case "landscape_world_info": return place ? { name: "Salt River", eraLabel: layers.length ? "AD 1100" : null, layers } : null;
      case "model_observe":
        if ((args.reporters as string[] | undefined)?.[0] === "gis:world-envelope") {
          return { ticks: 0, values: [{ text: "[0 40000 0 40000]", ok: true }, { text: "100", ok: true }, { text: "100", ok: true }] };
        }
        return orig(cmd, args);
      case "model_add_time": return { fileWritten: true, includeAdded: true };
      case "behavior_state": {
        const s = await orig(cmd, args);
        if (scenario === "part" || scenario === "full") {
          return { ...s, present: true, included: true, settings: { breeds: { sheep: { paradigm: "random-utility" } } } };
        }
        return s;
      }
      case "ecology_state": {
        const s = await orig(cmd, args);
        if (scenario === "full") return { ...s, present: true, included: true, settings: { processes: { wind: { kind: "wind-erosion" }, soil: { kind: "soil-quality" } } } };
        return s;
      }
      case "model_open": {
        const v = await orig(cmd, args);
        return scenario === "full" && v ? { ...v, code: `__includes [ "logos-time.nls" ]\n${v.code}` } : v;
      }
      default: return orig(cmd, args);
    }
  };

  if (q.has("integ")) {
    registerLibraryOpener((o) => console.debug("[fake] openLibrary", o));
    registerDataStepOpener(() => console.debug("[fake] data panel"));
    registerAddPlaceOpener(() => console.debug("[fake] add a place"));
  }

  let opened = false;
  effect(() => {
    if (model.value && !opened) { opened = true; setTimeout(() => openAddHub(), 400); }
  });
}
