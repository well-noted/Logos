// "Add my own file" on the fake host: the two commands (`data_check_file`, `data_add_file`) and the file chooser,
// so every refusal can be shown without the Rust side. Import it after fake-tauri.ts: it wraps that file's invoke.
//
//   ?addfile=ok          a GeoTIFF that passes every check          nocrs      an .asc with no .prj
//          nooverlap     a file nowhere near the world         nad83      a GeoTIFF in NAD83 UTM
//          nosource      passes; the form is shown with Add tried, so the missing source line is visible
//          partial       covers 62% (a warning)    units   heights that can't be meters    csv   a year-value table
//          header        a table with the wrong columns    type   a shapefile    large   a 120 MB file
//          noprj         like nocrs, but a .prj chosen afterwards works     nohost   a host with neither command 
//   &addfileopen        opens the dialog on load      &pick     it also chooses the file      &fill   it also fills the form
//   &attempt            presses Add (shows what is missing)   &world=picker   as on the new-place page (no model; pending at Build)
//   Console: `__addfile.open("land" | "picker")`, `__addfile.calls` (what the host was asked, as JSON).
import { FETCHED_WORLD } from "./datastep-fixtures";
import { openAddFile } from "../../src/datastep";
import type { FileCheck, NewLayer } from "../../src/datastep/addfilelogic";
import type { LayerInfoWide, WorldInfoWide } from "../../src/datastep/types";

const q = new URLSearchParams(location.search);
const flag = q.get("addfile");
const MB = 1024 * 1024;
const ok = (over: Partial<FileCheck> = {}): FileCheck => ({
  format: "geotiff", bytes: 6.8 * MB, sha256: "3f9a01c2e7b4" + "0".repeat(52), crs: "WGS 84 / UTM zone 12N", epsg: 32612, cells: [412, 380], cellM: 30,
  coverage: 1, distanceKm: 0, direction: "", min: 312, max: 447, wholeNumbers: false, suggestedName: "terraces-1912", suggestedKind: "relief",
  refusals: [], warnings: [],
  notes: [{ id: "N-1", text: "Logos uses the file's first band." }, { id: "N-2", text: "Resampled onto the world's 480 × 360 patches of 75 m by average. The original is kept as it is." }],
  ...over,
});

interface Scenario { path: string; check: (a: { units: string | null; prj: string | null }) => FileCheck }
const SCENARIOS: Record<string, Scenario> = {
  ok: { path: "C:/harness/maps/terraces-1912.tif", check: () => ok() },
  nosource: { path: "C:/harness/maps/terraces-1912.tif", check: () => ok() },
  partial: { path: "C:/harness/maps/terraces-north.asc", check: () => ok({
    format: "asc", bytes: 2.1 * MB, crs: "NAD83 / UTM zone 12N (from terraces-north.prj)", cells: [300, 180], coverage: 0.62, min: 330, max: 402,
    warnings: [{ id: "R-9", text: "It covers 62% of the world. The other patches get no value and show as gaps on the map." }], notes: [] }) },
  nocrs: { path: "C:/harness/maps/terraces-1912.asc", check: () => ok({
    format: "asc", bytes: 3.9 * MB, crs: null, epsg: null, cellM: null, coverage: null, min: null, max: null, notes: [],
    refusals: [{ id: "R-4", text: "This grid has no coordinate system: there's no terraces-1912.prj beside it. Put the .prj that came with it in the same folder, then choose the grid again." }] }) },
  // The same file, but a .prj chosen afterwards makes it pass (what the host will do when it takes `prj`).
  noprj: { path: "C:/harness/maps/terraces-1912.asc", check: (a) => a.prj ? ok({ format: "asc", bytes: 3.9 * MB, crs: "NAD83 / UTM zone 12N (from terraces-1912.prj)" }) : SCENARIOS.nocrs.check(a) },
  nad83: { path: "C:/harness/maps/usgs-dem-1m.tif", check: () => ok({
    bytes: 88 * MB, crs: null, epsg: 26912, cells: [3100, 2900], cellM: 1, coverage: null, min: null, max: null, notes: [],
    refusals: [{ id: "R-6", text: "Logos can't place this GeoTIFF's coordinate system yet (EPSG:26912). A GeoTIFF must be in WGS 84 (latitude and longitude) or a WGS 84 UTM zone. An .asc grid with its .prj can be in other systems." }] }) },
  nooverlap: { path: "C:/harness/maps/terraces-1912.tif", check: () => ok({
    coverage: 0, distanceKm: 143, direction: "north-east", notes: [],
    refusals: [{ id: "R-8", text: "This file doesn't cover the world. Its middle is about 140 km north-east of the world's middle (34.42° N, 110.95° W; world: 33.45° N, 112.07° W). Check that you chose the right file, or the right place for the model." }] }) },
  units: { path: "C:/harness/maps/terraces-feet.tif", check: (a) => a.units === "ft"
    ? ok({ min: 1024, max: 9410, warnings: [], notes: [{ id: "N-3", text: "Heights are converted from feet to meters." }] })
    : ok({ min: 1024, max: 9410, notes: [], refusals: [{ id: "R-10", text: "These heights run from 1,024 to 9,410. That can't be meters on Earth. If they're feet, choose \"feet\" under Units and Logos converts them." }] }) },
  csv: { path: "C:/harness/maps/terrace-rain-1981-2025.csv", check: () => ok({
    format: "csv", bytes: 1.2 * 1024, crs: null, epsg: null, cells: null, cellM: null, coverage: null, rows: 45, from: 1981, to: 2025, dateForm: "year",
    min: 101, max: 388, suggestedName: "terrace-rain-1981-2025", suggestedKind: "series", notes: [] }) },
  header: { path: "C:/harness/maps/station-temps.csv", check: () => ok({
    format: "csv", bytes: 14 * 1024, crs: null, cells: null, cellM: null, coverage: null, min: null, max: null, notes: [], suggestedName: "station-temps", suggestedKind: "series",
    refusals: [{ id: "R-13", text: "A year-value table needs two columns named date and value (or year and value) in its first row. This one starts with: station, tmax, tmin." }] }) },
  type: { path: "C:/harness/maps/canals.shp", check: () => ok({
    bytes: 420 * 1024, crs: null, cells: null, cellM: null, coverage: null, min: null, max: null, notes: [],
    refusals: [{ id: "R-2", text: "Logos can't add a .shp file." }] }) },
  large: { path: "C:/harness/maps/state-dem.tif", check: () => ok({ bytes: 120 * MB, cells: [9000, 8000] }) },
};
const scenario = flag ? SCENARIOS[flag] : null;

const calls: string[] = [];
let world: WorldInfoWide = structuredClone(FETCHED_WORLD);

function addLayer(layer: NewLayer, sha: string): WorldInfoWide {
  const row = {
    name: layer.name, kind: layer.kind, group: layer.group, era: layer.era, file: `data/${layer.name}/${layer.name}.asc`, basis: layer.basis, confidence: null,
    description: null, usedByModel: false, variants: [], source: layer.source, license: layer.license, span: null,
    // Fields of the widened layer record:
    addedBy: "user", attested: layer.attested, sha256: sha,
  } as LayerInfoWide;
  world = { ...world, layers: [...world.layers, row], groups: { ...world.groups, [layer.group]: [...(world.groups[layer.group] ?? []), layer.name] } };
  return structuredClone(world);
}

if (flag) {
  const t = (window as any).__TAURI_INTERNALS__;
  const real = t.invoke as (cmd: string, args?: any) => Promise<unknown>;
  t.invoke = async (cmd: string, args: any = {}) => {
    if (cmd === "plugin:dialog|open") {
      const title = args?.options?.title ?? "";
      if (title === "Add my own file" && scenario) return scenario.path;
      if (title.startsWith("Choose the .prj")) return scenario ? scenario.path.replace(/\.[^.]+$/, ".prj") : null;
    }
    if (cmd === "data_check_file" || cmd === "data_add_file") {
      if (flag === "nohost") throw `Command ${cmd} not found`;
      calls.push(`${cmd} ${JSON.stringify({ ...args, layer: undefined, ...(args.layer ? { layer: args.layer } : {}) })}`);
    }
    if (cmd === "data_check_file") return structuredClone(scenario ? scenario.check({ units: args.units ?? null, prj: args.prj ?? null }) : ok());
    if (cmd === "data_add_file") {
      const l = args.layer as NewLayer;
      if (!l.attested) throw "The file wasn't added: the box \"I have the right to use this file\" isn't ticked.";
      if (!l.source?.trim()) throw "Say where this file came from: a citation, a web address, or \"My own field work\". It travels with the file as its credit.";
      return addLayer(l, scenario?.check({ units: null, prj: null }).sha256 ?? "");
    }
    return real(cmd, args);
  };
}

const api = {
  calls,
  open: (host: "land" | "picker" = (q.get("world") as "picker") === "picker" ? "picker" : "land") => openAddFile(host === "picker"
    ? { host, worldInfo: null, area: { west: -0.56, south: 38.5, east: -0.14, north: 38.74 }, patchSizeM: 75, log: (l) => console.info("[log]", l), onPending: (e) => console.info("[pending]", JSON.stringify(e)) }
    : { host, worldInfo: structuredClone(world), modelId: 1, modelName: "Penàguila valley", log: (l) => console.info("[log]", l), onAdded: (w, l) => console.info("[added]", l.name, w?.layers.length) }),
};
(window as any).__addfile = api;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
function setValue(el: HTMLInputElement | HTMLSelectElement, v: string) {
  const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(el, v);
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}
const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel);

// For still frames: open, choose, fill, try.
if (flag && q.has("addfileopen")) {
  void (async () => {
    await sleep(1200);
    void api.open();
    await sleep(300);
    if (q.has("pick")) {
      $<HTMLButtonElement>(".af-dialog [data-first]")?.click();
      await sleep(400);
    }
    if (q.has("fill")) {
      const yr = $<HTMLInputElement>('.af-dialog input[aria-label="Year"]');
      if (yr) setValue(yr, "1912");
      await sleep(60);
      $<HTMLElement>('.af-dialog [data-basis="observed"]')?.click();
      await sleep(60);
      if (flag !== "nosource") { const s = $<HTMLInputElement>("#af-src"); if (s) setValue(s, "Smith, J. (2019). Field survey of the Salt River terraces."); }
      await sleep(60);
      const lic = [...document.querySelectorAll<HTMLElement>(".af-dialog .ds-chip")].find((b) => b.textContent === "CC BY 4.0");
      lic?.click();
      await sleep(60);
      if (!q.has("noattest")) $<HTMLElement>("#af-attest")?.click();
    }
    if (q.has("attempt")) { await sleep(100); $<HTMLButtonElement>('.af-dialog button[type="submit"]')?.click(); }
  })();
}
