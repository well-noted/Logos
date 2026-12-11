// The equation host commands for the harness (equation_catalog, equation_state, equation_preview,
// equation_apply), with the shapes the host returns: the 12 equations of the Module
// Library (8 that can be put in code, 4 that cannot yet) and a small in-memory model state, so Apply
// shows its result. Installed by importing this file from main.tsx; it wraps the fake host's invoke.
//
// `?equation=ok` (the default), `?equation=refuse` (Apply is refused because a different
// terrain.nls sits beside the model), `?equation=noSetup` (the model has no setup procedure).

import type { Change, DiffLine, ElementChange } from "../../src/assistant/approvals";
import type {
  EqArgument, EqInput, EqResult, EqStateEntry, EquationApplied, EquationCatalog, EquationDesc, EquationParams, EquationPreview, EquationState,
} from "../../src/equation/types";
import { wrapHost } from "../host";

const mode = new URLSearchParams(location.search).get("equation") ?? "ok";

const inp = (name: string, unit: string, description: string): EqInput => ({ name, unit, description });
const arg = (name: string, unit: string, description: string, def: string | null = null): EqArgument => ({ name, unit, description, default: def });

const CELL = arg("cell-size", "m", "Width of one patch on the ground");

const eq = (id: string, label: string, description: string, reference: string, files: string[], procedure: string,
  result: EqResult | null, inputs: EqInput[], args: EqArgument[], sameNumbers = true): EquationDesc =>
  ({ ...CATALOG_FIELDS, id, label, description, reference, available: true, unavailableReason: null, files, libraryFile: files.at(-1) ?? null, procedure, result,
    inputs, arguments: args, sameNumbers });

const later = (id: string, label: string, description: string, reason: string): EquationDesc =>
  ({ ...CATALOG_FIELDS, id, label, description, reference: "", available: false, unavailableReason: reason, files: [], procedure: "", result: null, inputs: [], arguments: [], sameNumbers: false });

/** What the host's catalog says of every equation besides its words, files and arguments. */
const CATALOG_FIELDS = {
  kind: "patch-layer", subject: "terrain", subjects: [] as string[], topic: "", status: "checked", evidence: "", source: null, libraryFile: null,
  requiresFiles: [] as string[], reporter: null, returns: null, callTemplate: null, code: null, usesRandom: false,
} as const;

const catalog: EquationCatalog = {
  equations: [
    eq("slope", "Slope", "How steeply the ground tilts at each patch, from the elevations of the patch and its eight neighbors.",
      "Horn, B. K. P. (1981). Hill shading and the reflectance map. Proceedings of the IEEE 69(1), 14-47.", ["terrain.nls"], "update-slope",
      { name: "slope", description: "Slope of the ground at each patch.", unit: "degrees" },
      [inp("elevation", "m", "Height of the ground above sea level")], [CELL]),
    eq("hillshade", "Hillshade", "How bright each patch looks with the sun at one place in the sky: a relief picture of the land.",
      "Horn, B. K. P. (1981). Hill shading and the reflectance map. Proceedings of the IEEE 69(1), 14-47.", ["terrain.nls"], "update-hillshade",
      { name: "relief", description: "Brightness of each patch, 0 (dark) to 255 (lit).", unit: "0 to 255" },
      [inp("elevation", "m", "Height of the ground above sea level")],
      [CELL, arg("azimuth", "degrees", "Direction the sun shines from, clockwise from north", "315"), arg("altitude", "degrees", "Height of the sun above the horizon", "45")]),
    eq("flow-accumulation", "Flow accumulation", "How many patches drain through each patch when water runs to the lowest neighbor (D8).",
      "O'Callaghan, J. F. and Mark, D. M. (1984). The extraction of drainage networks from digital elevation data. Computer Vision, Graphics, and Image Processing 28, 323-344.",
      ["terrain.nls"], "update-flow-accumulation",
      { name: "accumulation", description: "Number of patches upstream, counting the patch itself.", unit: "patches" },
      [inp("elevation", "m", "Height of the ground above sea level")], []),
    eq("cost-distance", "Cost distance", "The cheapest total cost of reaching each patch from the start patches, where each patch has a cost to cross.",
      "", ["terrain.nls"], "update-cost-distance",
      { name: "travel-cost", description: "Total cost from the nearest start patch.", unit: "cost units" },
      [inp("cost", "cost units per patch", "Cost of crossing the patch")],
      [arg("start-patches", "", "The patches the travel starts from, as a NetLogo agentset such as patches with [ site? ]")]),
    eq("wetness-index", "Topographic wetness index", "Where water tends to collect: high on flat land with a large drainage area, low on steep ridges.",
      "Beven, K. J. and Kirkby, M. J. (1979). A physically based, variable contributing area model of basin hydrology. Hydrological Sciences Bulletin 24(1), 43-69.",
      ["terrain.nls", "equations.nls"], "update-wetness-index",
      { name: "wetness", description: "ln(a / tan b) at each patch.", unit: "index" },
      [inp("accumulation", "patches", "Patches draining through the patch"), inp("slope", "degrees", "Slope of the ground")], []),
    eq("hillslope-diffusion", "Hillslope diffusion", "How much soil creeps downhill in one time step, from the elevations of the four neighbors.",
      "Culling, W. E. H. (1960). Analytical theory of erosion. Journal of Geology 68(3), 336-344.", ["terrain.nls", "equations.nls"], "update-hillslope-diffusion",
      { name: "elevation-change", description: "Change in height over the step.", unit: "m" },
      [inp("elevation", "m", "Height of the ground above sea level")],
      [arg("kappa", "m^2 per year", "Diffusivity of the soil"), arg("dt", "years", "Length of the time step"), CELL]),
    eq("walking-time", "Walking time", "How long it takes to walk to each patch from the start patches, slower uphill and downhill (Tobler's rule).",
      "Tobler, W. (1993). Three presentations on geographical analysis and modeling. NCGIA Technical Report 93-1.", ["terrain.nls", "equations.nls"], "update-walk-seconds",
      { name: "walk-seconds", description: "Walking time from the nearest start patch.", unit: "seconds" },
      [inp("elevation", "m", "Height of the ground above sea level")],
      [arg("start-patches", "", "The patches the walk starts from, as a NetLogo agentset"), CELL]),
    eq("wind-erosion", "Wind erosion step", "Soil a patch loses to the wind in one step, from wind speed, soil and plant cover.",
      "Chepil, W. S., Siddoway, F. H. and Armbrust, D. V. (1962). Climatic factor for estimating wind erodibility of farm fields. Journal of Soil and Water Conservation 17, 162-165.",
      ["wind-erosion.nls"], "update-wind-erosion",
      { name: "wind-loss", description: "Soil lost to the wind over the step.", unit: "kg/m^2" },
      [inp("wind-speed", "m/s", "Mean wind speed over the step"), inp("vegetation-cover", "0 to 1", "Share of the ground covered by plants")],
      [arg("wind-from", "degrees", "Direction the wind blows from"), arg("share", "0 to 1", "Share of the loss that leaves the patch")]),
    later("stream-power", "Stream power", "Erosion by running water, from the area draining through a patch and the slope.",
      "Only inside a whole erosion year today; one step on its own. Coming soon."),
    later("usped", "USPED", "Erosion and deposition from the change in sediment flow across the land.",
      "No plain NetLogo version exists yet. Coming soon."),
    later("viewshed", "Viewshed", "Which patches can be seen from a viewpoint.",
      "No plain NetLogo version exists yet, and a line of sight to every patch is slow in NetLogo. Coming soon."),
    later("flow-accumulation-other", "Flow accumulation (other methods)", "Flow accumulation that splits water among several neighbors, or follows the cheapest path.",
      "Only the single-direction method (D8) can be put in code; the others are coming soon."),
  ],
};

const PATCH_VARIABLES = ["elevation", "accumulation", "slope", "cost", "wind-speed", "vegetation-cover", "countdown"];

/** What the open model has applied: equation id -> its names, kept until the page reloads. */
const applied = new Map<string, { procedure: string; result: string; called: boolean }>();

const entryOf = (e: EquationDesc): EqStateEntry => {
  const a = applied.get(e.id);
  return {
    id: e.id, available: e.available, applied: !!a, procedure: a?.procedure ?? "", result: a?.result ?? "", resultDeclared: !!a, called: a?.called ?? false,
    inputs: e.inputs.map((i) => ({ name: i.name, found: PATCH_VARIABLES.includes(i.name) ? i.name : null })),
    files: e.files.map((f) => ({
      name: f, status: a ? "same" : mode === "refuse" && f === "terrain.nls" ? "different" : "absent",
      action: e.available ? (a ? "keep" : "copy") : "none",
    })),
  };
};

const state = (): EquationState => ({ equations: catalog.equations.map(entryOf), patchVariables: [...PATCH_VARIABLES], hasSetup: mode !== "noSetup" });

const find = (id: string) => {
  const e = catalog.equations.find((x) => x.id === id);
  if (!e) throw `There is no equation called ${id}.`;
  if (!e.available) throw `${e.label} cannot be put in code yet. ${e.unavailableReason}`;
  return e;
};

const check = (params: EquationParams) => {
  const e = find(params.equation);
  for (const i of e.inputs) {
    if (!PATCH_VARIABLES.includes(params.inputs?.[i.name])) throw `${params.inputs?.[i.name] ?? "(nothing)"} is not a patch variable of this model.`;
  }
  const result = params.result ?? e.result?.name;
  if (e.inputs.some((i) => params.inputs[i.name] === result)) throw `${result} is also an input; the result needs a variable of its own.`;
  if (params.callInSetup && mode === "noSetup") throw "This model has no setup procedure to put the call in.";
  for (const a of e.arguments) {
    if (params.callInSetup && a.default == null && !params.arguments?.[a.name]) throw `Give ${a.name} a value: the call in setup needs it.`;
  }
  return { e, result: result as string, procedure: (params.procedure ?? e.procedure) as string };
};

const argText = (e: EquationDesc, params: EquationParams) => e.arguments.map((a) => params.arguments?.[a.name] ?? a.default).filter((x) => x != null && x !== "");

const callText = (e: EquationDesc, params: EquationParams, procedure: string) => [procedure, ...argText(e, params)].join(" ");

const procedureText = (e: EquationDesc, params: EquationParams, procedure: string, result: string) => {
  const reads = e.inputs.map((i) => `(ls-get [ p -> [ ${params.inputs[i.name]} ] of p ])`).join(" ");
  const fn = `ls-${e.id}`;
  const takes = e.arguments.map((a) => a.name);
  return [
    `to ${procedure}${takes.length ? ` [ ${takes.join(" ")} ]` : ""}`,
    `  ;; ${e.label}: reads ${e.inputs.map((i) => params.inputs[i.name]).join(", ")}, writes ${result}`,
    `  let values ${fn} ${reads}${takes.length ? ` ${takes.join(" ")}` : ""}`,
    `  ls-put [ [ p v ] -> ask p [ set ${result} v ] ] values`,
    "end",
  ].join("\n");
};

const preview = (params: EquationParams): EquationPreview => {
  const { e, result, procedure } = check(params);
  const hasResult = !!e.result;
  const added = hasResult && !PATCH_VARIABLES.includes(result) ? [result] : [];
  return {
    summary: `Add ${procedure}, which reads ${e.inputs.map((i) => params.inputs[i.name]).join(" and ")} and writes ${result}.`,
    procedureText: procedureText(e, params, procedure, result),
    procedure,
    setupCall: params.callInSetup ? callText(e, params, procedure) : null,
    addedVariables: added,
    files: e.files.map((f) => ({ name: f, action: mode === "refuse" && f === "terrain.nls" ? "keep" : "copy", status: mode === "refuse" && f === "terrain.nls" ? "different" : "absent" })),
    notes: [`${e.label} runs the same plain NetLogo in NetLogo 7.0.4 and in Logos.`],
    sameNumbers: e.sameNumbers,
    change: {
      model: "Wolf Sheep Predation", summary: `Add ${e.label} to the code`, unchanged: false, offset: 0, line: 1, removed: "", inserted: "",
      elements: [
        { part: "code", name: "__includes", action: "changed", details: e.files.map((f) => `Adds "${f}"`), lines: [
          { kind: "same", text: "globals [ max-sheep ]", old: 1, new: 1 }, { kind: "added", text: `__includes [ ${e.files.map((f) => `"${f}"`).join(" ")} ]`, old: null, new: 2 }] },
        ...(added.length ? [{ part: "code", name: "patches-own", action: "changed", details: [`Adds ${added.join(" ")}`], lines: [
          { kind: "removed", text: "patches-own [ countdown ]", old: 5, new: null }, { kind: "added", text: `patches-own [ countdown ${added.join(" ")} ]`, old: null, new: 6 }] } satisfies ElementChange] : []),
        { part: "code", name: procedure, action: "added", details: ["New procedure"], lines: procedureText(e, params, procedure, result).split("\n").map((t, i): DiffLine => ({ kind: "added", text: t, old: null, new: 40 + i })) },
        ...(params.callInSetup ? [{ part: "code", name: "setup", action: "changed", details: [`Calls ${procedure}`], lines: [
          { kind: "same", text: "  ask patches [ set pcolor green ]", old: 8, new: 8 }, { kind: "added", text: `  ${callText(e, params, procedure)}`, old: null, new: 9 }] } satisfies ElementChange] : []),
      ],
    },
  };
};

const apply = (params: EquationParams): EquationApplied => {
  const { e, result, procedure } = check(params);
  if (mode === "refuse" && e.files.includes("terrain.nls")) {
    throw "A different terrain.nls is already beside the model, so nothing was changed. Move or rename that file, then apply again.";
  }
  const p = preview(params);
  applied.set(e.id, { procedure, result, called: !!params.callInSetup });
  return {
    files: e.files.map((f) => ({ name: f, wrote: true })),
    procedure, addedVariables: p.addedVariables, setupCall: p.setupCall, notes: p.notes,
    summary: `Added ${e.label} to the model as ${procedure}`, state: state(),
  };
};

const handlers = {
  equation_catalog: () => structuredClone(catalog),
  equation_state: () => state(),
  equation_preview: (a: { params?: unknown }) => preview(a.params as EquationParams),
  equation_apply: (a: { params?: unknown }) => apply(a.params as EquationParams),
};


// Wrap the fake host's invoke, so fake-tauri.ts is left alone. A command named in `?nohost=` is the
// fake host's to refuse, as for the other fakes.
wrapHost(handlers);
