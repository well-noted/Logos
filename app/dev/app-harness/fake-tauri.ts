// A stand-in for the Tauri host, so the whole Logos window (`<App />`) can be looked at in a
// browser. It answers the commands the app makes on start and when a model opens with plausible
// data (a Wolf Sheep Predation-like model), keeps settings in memory, and answers everything
// else with null (logging each unknown name once). It runs no model, so nothing moves.
// `?style=classic|modern&theme=light|dark` set the interface style and the theme.

import { WALKTHROUGH_VERSION } from "../../src/firstrun/setup";
import { ecologyHandlers } from "./fake-ecology";
import { behaviorHandlers } from "./fake-behavior";
import { datastepHandlers } from "./fake-datastep";
import { boxMeters, estimateGrid, sizeClassOf } from "../../src/newplace/placelogic";

type Args = Record<string, any>;
const q = new URLSearchParams(location.search);

export const MODEL_PATH = "C:/NetLogo 7.0.4/models/Sample Models/Biology/Wolf Sheep Predation.nlogox";

const CODE = `globals [ max-sheep ]
breed [ sheep a-sheep ]
breed [ wolves wolf ]
turtles-own [ energy ]
patches-own [ countdown ]

to setup
  clear-all
  ask patches [ set pcolor green ]
  create-sheep initial-number-sheep [ set shape "sheep" set color white setxy random-xcor random-ycor set energy random (2 * sheep-gain-from-food) ]
  create-wolves initial-number-wolves [ set shape "wolf" set color black setxy random-xcor random-ycor set energy random (2 * wolf-gain-from-food) ]
  reset-ticks
end

to go
  if not any? turtles [ stop ]
  ask sheep [ move set energy energy - 1 eat-grass death reproduce-sheep ]
  ask wolves [ move set energy energy - 1 catch-sheep death reproduce-wolves ]
  tick
end

to move
  rt random 50 lt random 50 fd 1
end

to eat-grass
  if pcolor = green [ set pcolor brown set energy energy + sheep-gain-from-food ]
end

to catch-sheep
  let prey one-of sheep-here
  if prey != nobody [ ask prey [ die ] set energy energy + wolf-gain-from-food ]
end

to reproduce-sheep
  if random-float 100 < sheep-reproduce [ set energy energy / 2 hatch 1 [ rt random-float 360 fd 1 ] ]
end

to reproduce-wolves
  if random-float 100 < wolf-reproduce [ set energy energy / 2 hatch 1 [ rt random-float 360 fd 1 ] ]
end

to death
  if energy < 0 [ die ]
end
`;

const INFO = `## WHAT IS IT?

This model explores the stability of predator-prey ecosystems. A system is stable if it tends to restore itself when disturbed.

## HOW IT WORKS

Wolves and sheep wander randomly. Wolves eat sheep, sheep eat grass, and each loses energy as it moves.

## THINGS TO TRY

Change **initial-number-sheep** and watch the populations.
`;

const slider = (index: number, y: number, variable: string, min: string, max: string, value: number, units?: string) => ({
  index, element: "slider", x: 10, y, width: 170, height: 48, oldSize: false, problems: [],
  data: { kind: "slider", variable, min, max, step: "1", value, units: units ?? null, vertical: false },
});
const button = (index: number, x: number, source: string, forever: boolean, actionKey: string) => ({
  index, element: "button", x, y: 10, width: 80, height: 40, oldSize: false, display: source, problems: [],
  data: { kind: "button", source, forever, agentKind: "Observer", actionKey, disableUntilTicks: false },
});
const widgets = [
  button(0, 10, "setup", false, "S"),
  button(1, 100, "go", true, "G"),
  slider(2, 60, "initial-number-sheep", "0", "250", 100),
  slider(3, 115, "sheep-gain-from-food", "0", "50", 4),
  slider(4, 170, "sheep-reproduce", "1", "20", 4, "%"),
  { index: 5, element: "switch", x: 10, y: 225, width: 170, height: 40, oldSize: false, problems: [],
    data: { kind: "switch", variable: "model-version", on: true } },
  { index: 6, element: "monitor", x: 10, y: 270, width: 80, height: 45, oldSize: false, display: "sheep", problems: [],
    data: { kind: "monitor", source: "count sheep", precision: 3, fontSize: 11, units: null } },
  { index: 7, element: "monitor", x: 100, y: 270, width: 80, height: 45, oldSize: false, display: "wolves", problems: [],
    data: { kind: "monitor", source: "count wolves", precision: 3, fontSize: 11, units: null } },
  { index: 8, element: "view", x: 190, y: 10, width: 400, height: 400, oldSize: false, problems: [],
    data: { kind: "view", minPxcor: -25, maxPxcor: 25, minPycor: -25, maxPycor: 25, patchSize: 8, wrapX: true, wrapY: true,
      fontSize: 10, updateMode: 1, showTickCounter: true, tickCounterLabel: "ticks", frameRate: 30 } },
  { index: 9, element: "plot", x: 10, y: 325, width: 170, height: 150, oldSize: false, display: "populations", problems: [],
    data: { kind: "plot", xAxis: "time", yAxis: "pop", xMin: 0, xMax: 100, yMin: 0, yMax: 100, autoPlotX: true, autoPlotY: true,
      legend: true, setup: "", update: "",
      pens: [{ display: "sheep", interval: 1, mode: 0, color: -13345367, legend: true, setup: "", update: "plot count sheep" },
             { display: "wolves", interval: 1, mode: 0, color: -2674135, legend: true, setup: "", update: "plot count wolves" }] } },
];

// `?readonly`: the model opens read-only (NetLogo's Models Library under Program Files), and a write to it fails with
// "Access is denied"; Save As makes a writable copy. `?dirty`: it opens with unsaved changes. `?savefail`: Save fails.
export const state = { readOnly: q.has("readonly"), dirty: q.has("dirty"), nextId: 1 };
export const modelView = (path: string) => ({
  id: state.nextId, readOnly: state.readOnly, path, name: (path.split(/[\\/]/).pop() ?? path).replace(/\.[^.]+$/, ""), version: "NetLogo 7.0.4", widgets,
  code: CODE, info: INFO, compiled: true, errors: [], dirty: state.dirty, engine: "netlogo",
});

const settings: Record<string, any> = {
  recent: [], theme: q.get("theme") === "dark" ? "dark" : "light", fontSize: 0, codeFontSize: 0,
  interfaceStyle: q.get("style") === "modern" ? "modern" : "classic",
  ...(q.has("native") ? { engine: "native" } : {}),
  ...(q.get("roles") ? { roles: q.get("roles")!.split(",") } : {}), walkthrough: WALKTHROUGH_VERSION,
};

// `?native`: the native engine is the chosen one and the status is stale, as after the setup wizard (the bridge jar
// wasn't found); Restart answers ready on the native engine. `?nativefail`: the native engine itself doesn't start.
// `?notfound`: NetLogo isn't found (the start screen shows its steps above the columns).
let engine: any = q.has("notfound") ? { state: "notFound", installs: [], home: null }
  : q.has("native") ? { state: "failed", installs: [], error: "The bridge jar wasn't found. Build it with `cd bridge; .\gradlew.bat jar`, or set LOGOS_BRIDGE_JAR.", home: null }
  : {
  state: "ready", installs: [], home: "C:/NetLogo 7.0.4", version: "7.0.4",
  hello: { netlogoVersion: "7.0.4", javaVersion: "17", javaVendor: "Fake", bridgeVersion: "0", extensionsDirs: [], modelsDir: "C:/NetLogo 7.0.4/models" },
};

const outline = [
  { name: "setup", kind: "procedure", start: 0, end: 10, line: 7 }, { name: "go", kind: "procedure", start: 0, end: 10, line: 14 },
  { name: "move", kind: "procedure", start: 0, end: 10, line: 21 },
];

const handlers: Record<string, (a: Args) => unknown> = {
  app_info: () => ({ version: "0.0.0-harness", dataDir: "C:/harness-data", platform: "windows", netlogoVersion: "7.0.4" }),
  // `?features=model-new-from-place`: the build features the host reports.
  build_features: () => (q.get("features") ?? "").split(",").filter(Boolean),
  // The Agent behavior document: no library in the model yet, and an empty catalog.
  ...behaviorHandlers,
  // The Environmental modules document: the ecology library catalog and a small in-memory state.
  ...ecologyHandlers,
  ...datastepHandlers,
  ecology_apply: (a) => {
    if (state.readOnly) throw "cannot write C:/Program Files/NetLogo 7.0.4/models/Sample Models/Biology/ecology.toml: Access is denied. (os error 5)";
    return ecologyHandlers.ecology_apply(a);
  },
  startup_model: () => null,
  engine_status: () => engine,
  engine_restart: () => {
    if (q.has("nativefail")) engine = { state: "failed", installs: [], error: "The native engine didn't start: out of memory." };
    else if (q.has("native")) engine = { state: "ready", installs: [], hello: { javaVersion: "", javaVendor: "", bridgeVersion: "native", extensionsDirs: [] } };
    return engine;
  },
  settings_get: () => structuredClone(settings),
  settings_set: (a) => { Object.assign(settings, a.settings); return null; },
  themes_list: () => [],
  model_open: (a) => { const v = modelView(a.path); state.dirty = false; return v; },
  "plugin:dialog|open": () => "C:/harness/Dust Bowl.nlogox",
  model_close: () => null,
  flow_charts: () => [],
  model_save: () => {
    if (q.has("savefail")) throw "cannot write C:/NetLogo 7.0.4/models/Sample Models/Biology/Wolf Sheep Predation.nlogox: Access is denied. (os error 5)";
    state.dirty = false; return null;
  },
  model_save_as: (a) => { state.readOnly = false; state.dirty = false; state.nextId += 1; return modelView(a.path); },
  // The place picker: the host's numbers from the same estimate the dialog falls back on. `?maplibre` serves the
  // real MapLibre files from <build folder>/maplibre/ (copied there by hand; they are not part of the repository).
  maplibre_status: () => ({ installed: q.has("maplibre") ? "6.17.0" : null, files: 4, bytes: 0, pinnedVersion: "6.17.0", url: "", size: 0 }),
  maplibre_file: async (a) => new Uint8Array(await (await fetch(`maplibre/${a.path}`)).arrayBuffer()),
  basemap_status: () => [],
  place_summary: (a) => {
    const g = estimateGrid(a.area, a.patchSizeM);
    const { west, south, east, north } = a.area;
    return {
      areaKm2: (boxMeters(a.area).width * boxMeters(a.area).height) / 1e6, utmZone: Math.floor((west + east) / 2 / 6) + 31, south: north < 0, patchSizeM: a.patchSizeM, ...g,
      sizeClass: sizeClassOf(g.patches), envelope: [0, g.columns * a.patchSizeM, 0, g.rows * a.patchSizeM],
      gridLonLat: [[west, south], [east, south], [east, north], [west, north]],
    };
  },
  // A new model is another id, as on the host.
  model_new_from_place: (a) => { state.nextId += 1; return { ...modelView(a.path), name: "place", code: "", widgets: [], dirty: false }; },
  "plugin:dialog|save": (a) => a.options?.defaultPath ?? "C:/harness/place.nlogox",
  model_new: () => { state.nextId += 1; return { ...modelView(""), name: "Untitled", code: "", widgets: [], dirty: true }; },
  model_apply_check: () => ({ applied: false, worldCleared: false, losses: [] }),
  model_apply: () => ({ ...modelView(MODEL_PATH), dirty: true }),
  model_widgets: () => widgets,
  model_outline: () => outline,
  model_infer_unbound: () => ({ parameters: [], commands: [], reporters: [] }),
  model_set_code: () => ({ dirty: true, notApplied: true, canUndo: true, canRedo: false }),
  model_set_info: () => ({ dirty: true, canUndo: true, canRedo: false }),
  model_observe: () => ({ ticks: 0, values: [] }),
  model_recovery: () => null,
  assignment_view: () => null,
  assignment_locks: () => ({ locked: [], unlocked: [] }),
  assignment_walkthroughs: () => [],
  approvals_pending: () => [],
  experiments_list: () => [],
  presets_list: () => [],
  results_past: () => [],
  assignment_recent: () => [],
  local_agents: () => [],
  logos_extensions: () => [],
  provider_keys: () => [],
  project_status: () => ({ dir: "C:/harness/project", isProject: false, model: MODEL_PATH, files: [], required: [], optional: [] }),
  library_index: () => ({ entries: [] }),
  logos_library_index: () => null,
  system_fonts: () => [],
};

// `?nohost=model_new,ecology_catalog`: a host without those commands, as when the front end is newer than the Rust
// side; they reject as Tauri rejects a command it doesn't know. `?missing` is the commands the real host lacks.
export const NOT_IN_HOST_YET = [
  "model_new", "model_new_from_place", "place_summary", "ecology_catalog", "ecology_state", "ecology_starter", "ecology_preview", "ecology_apply",
];
const absent = new Set([...(q.has("missing") ? NOT_IN_HOST_YET : []), ...(q.get("nohost") ?? "").split(",").filter(Boolean)]);

const seen = new Set<string>();
let nextId = 1;

async function invoke(cmd: string, args: Args = {}) {
  if (cmd === "plugin:event|listen") return nextId++;
  if (cmd.startsWith("plugin:event|")) return null;
  if (absent.has(cmd)) throw `Command ${cmd} not found`;
  const h = handlers[cmd];
  if (h) return h(args);
  if (!seen.has(cmd)) { seen.add(cmd); console.debug("[fake] cmd", cmd, args); }
  return null;
}

(window as any).__TAURI_INTERNALS__ = {
  invoke,
  transformCallback: () => nextId++,
  unregisterCallback: () => {},
  convertFileSrc: (p: string) => p,
  metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" }, windows: [{ label: "main" }], webviews: [{ label: "main", windowLabel: "main" }] },
};
(window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
