// The ecology library's host commands for the harness: the catalog as docs/ecology-process-library.md
// describes it (wind erosion with the WEQ's Chepil factor, RWEQ and four saltation flux laws; soil
// quality after Janssen 2010), and a small in-memory model state so Apply shows its result.

type Args = Record<string, any>;

const inp = (name: string, unit: string, description: string, def: string) => ({ name, unit, description, default: def });
const par = (name: string, min: number, max: number, def: number, step: number, description: string, source: string) =>
  ({ name, min, max, default: def, step, description, source });

const windInputs = [
  inp("wind-speed", "m/s", "Mean wind speed over the step at 10 m, the standard anemometer height", "5"),
  inp("step-days", "days", "Length of the time step", "1"),
  inp("vegetation-cover", "0 to 1", "Share of the ground covered by plants or residue", "0"),
  inp("soil-moisture", "% by weight", "Water in the surface soil, grams per 100 g of dry soil", "0"),
  inp("clay", "%", "Clay content of the surface soil", "10"),
  inp("grain-diameter", "micrometres", "Diameter of the grains or aggregates the wind moves", "250"),
  inp("roughness-length", "m", "Aerodynamic roughness length of the surface", "0.001"),
  inp("field-length", "m", "Length of the field along the wind", "300"),
  inp("pe-index", "index", "Annual Thornthwaite precipitation-effectiveness index", "40"),
];
const soilInputs = [
  inp("resource", "the resource's units", "The soil resource now (R)", "50"),
  inp("capacity", "the resource's units", "The resource's capacity (C)", "100"),
  inp("use", "0 to 1", "Intensity of use this step", "0"),
  inp("step-days", "days", "Length of the time step", "365.25"),
];

const wind = [
  par("wind-bins", 1, 40, 20, 1, "Wind speeds averaged over within a step; 1 is steady wind at the step's mean", "Logos's numerical choice"),
  par("wind-weibull-k", 1, 4, 2, 0.1, "Shape k of the Weibull distribution of wind speeds within a step (lower is gustier)", "k = 2, the Rayleigh distribution"),
  par("air-density", 0.9, 1.3, 1.225, 0.005, "Density of air, kg/m^3", "International Standard Atmosphere (ICAO 1993)"),
  par("grain-density", 1000, 3000, 2650, 10, "Density of the soil grains, kg/m^3", "Quartz grains"),
];
const flux = ["wind-speed", "step-days", "vegetation-cover", "soil-moisture", "clay", "grain-diameter", "roughness-length", "field-length"];
const sq = ["resource", "capacity", "use", "step-days"];
const janssenAssume = ["The step is a year, scaled by its share for other steps", "Depletion is eta x use x C / 100 a year, with C in percent of capacity"];
const fluxAssume = ["Transport capacity: supply limits (crusts, clods, a thin loose layer) are not modeled", "Steady wind is averaged over a Weibull distribution of speeds"];
const eta = par("janssen-eta", 0, 5, 0.5, 0.05, "Depletion a year per unit of use, in percent of the capacity", "Janssen 2010");

const model = (id: string, kind: string, label: string, reference: string, description: string, assumptions: string[], inputs: string[], parameters: any[]) =>
  ({ id, kind, label, reference, description, assumptions, inputs, parameters });

const catalog = {
  kinds: [
    {
      kind: "wind-erosion", label: "Wind erosion",
      description: "Soil a patch loses to the wind over a time step, in kg/m^2. The host's output mapping takes it from a variable such as topsoil.",
      quantity: "loss", unit: "kg/m^2 over the step", inputs: windInputs,
      models: [
        model("chepil-1962", "wind-erosion", "Chepil's climatic factor in the WEQ (Chepil, Siddoway and Armbrust 1962)",
          "Chepil, Siddoway and Armbrust 1962; Woodruff and Armbrust 1968; Woodruff and Siddoway 1965",
          "The WEQ's first steps: a monthly climatic factor from mean wind and the P-E index, for a wide, unsheltered field.",
          ["Wind is the mean over the step", "A wide, unsheltered field", "Estimates what a field loses, not what the wind could carry"],
          ["wind-speed", "step-days", "pe-index", "vegetation-cover"], []),
        model("rweq-1998", "wind-erosion", "RWEQ (Fryrear and others 1998)",
          "Fryrear, Saleh, Bilbro and others 1998; Fryrear, Chen and Lester 2001",
          "The Revised Wind Erosion Equation: mean loss over a field of length L in periods of at most 15 days.",
          ["Winds above the threshold at 2 m only", "Wind barriers, hills and the decay of roughness are not modeled"],
          ["wind-speed", "step-days", "vegetation-cover", "soil-moisture", "clay", "field-length"],
          [par("rweq-threshold", 3, 8, 5, 0.1, "Threshold wind speed at 2 m, m/s", "Fryrear and others 1998")]),
        model("bagnold-1941", "wind-erosion", "Bagnold's saltation flux (Bagnold 1941)", "Bagnold 1941",
          "q = C (d/D)^1/2 (rho/g) u*^3 above the threshold friction velocity, C = 1.8.", fluxAssume, flux,
          [...wind, par("bagnold-c", 1.5, 2.8, 1.8, 0.1, "Bagnold's C: 1.5 for nearly uniform sand, 1.8 for naturally graded sand, 2.8 for poorly sorted sand", "Bagnold 1941")]),
        model("owen-1964", "wind-erosion", "Owen's saltation flux (Owen 1964)", "Owen 1964",
          "q = (0.25 + w/(3 u*)) (rho/g) u*^3 (1 - u*t^2/u*^2), with the settling velocity of Ferguson and Church (2004).", fluxAssume, flux, wind),
        model("kawamura-1951", "wind-erosion", "Kawamura's saltation flux (Kawamura 1951)", "Kawamura 1951",
          "q = C (rho/g) (u* - u*t)(u* + u*t)^2, C = 2.78.", fluxAssume, flux,
          [...wind, par("kawamura-c", 1, 4, 2.78, 0.01, "Kawamura's C", "Kawamura 1951")]),
        model("white-1979", "wind-erosion", "White's saltation flux (White 1979)", "White 1979",
          "Kawamura's form with C = 2.61, as global dust models use it.", fluxAssume, flux,
          [...wind, par("white-c", 1, 4, 2.61, 0.01, "White's C", "White 1979")]),
      ],
    },
    {
      kind: "soil-quality", label: "Soil quality: regeneration and depletion by use",
      description: "Change in a soil resource over a step: regrowth toward capacity less depletion by use, in the host's units.",
      quantity: "change", unit: "the resource's own units over the step", inputs: soilInputs,
      models: [
        model("janssen-2010-reversible", "soil-quality", "Janssen 2010, reversible (gamma = 0)", "Janssen 2010, equation 4",
          "R grows g_r R (R/C)^gamma (1 - R/C) a year less eta x use, with gamma = 0 and g_r = 0.05: the soil always recovers.", janssenAssume, sq, [eta]),
        model("janssen-2010-hysteresis", "soil-quality", "Janssen 2010, hysteresis (gamma = 1)", "Janssen 2010, equation 4",
          "The same with gamma = 1 and g_r = 0.0844, Janssen's default: depleted soil recovers slowly.", janssenAssume, sq, [eta]),
        model("janssen-2010-irreversible", "soil-quality", "Janssen 2010, irreversible (gamma = 2)", "Janssen 2010, equation 4",
          "The same with gamma = 2 and g_r = 0.1188: depleted soil hardly recovers.", janssenAssume, sq, [eta]),
      ],
    },
  ],
};

let settings: { processes: Record<string, any>; names: Record<string, string> } = { processes: {}, names: {} };
let included = false;

const kindOf = (id: string) => catalog.kinds.find((k) => k.models.some((m) => m.id === id));

const state = () => ({
  present: Object.keys(settings.processes).length > 0, included, settings,
  wiring: { calledIn: Object.fromEntries(Object.keys(settings.processes).map((p) => [p, []])) },
  requiredSliders: [], observerReporters: [],
  unmappedInputs: Object.fromEntries(Object.entries(settings.processes).map(([p, c]: [string, any]) => [p,
    (catalog.kinds.find((k) => k.kind === c.kind)?.inputs ?? []).map((i) => i.name).filter((n) => !(c.inputs ?? {})[n])])),
  renamed: false,
});

const nlsFor = (s: typeof settings) => Object.entries(s.processes).map(([p, c]: [string, any]) => [
  `;; ${p}: ${c.model}`,
  `patches-own [ ${p}-Q ]`,
  "",
  `to ${p}-step`,
  `  set ${p}-Q ${p}-rate`,
  ...(c.output ? [`  set ${c.output.variable} ${c.output.variable} ${c.kind === "wind-erosion" ? "-" : "+"} ${p}-Q * ${c.output.scale}`] : []),
  "end",
  "",
  `to-report ${p}-rate`,
  `  ;; ${c.model}`,
  "  report 0",
  "end",
].join("\n")).join("\n\n");

const preview = (s: typeof settings) => {
  const procs = Object.keys(s.processes);
  const sliders = Object.values(s.processes).flatMap((c: any) => kindOf(c.model)?.models.find((m) => m.id === c.model)?.parameters.map((x) => x.name) ?? []);
  const vars = procs.map((p) => `${p}-Q`).join(" ");
  return {
    nls: nlsFor(s), addedWidgets: sliders,
    change: {
      model: "Wolf Sheep Predation", summary: "Apply the environmental process settings", unchanged: false, offset: 0, line: 1, removed: "", inserted: "",
      elements: [
        { part: "code", name: "__includes", action: "changed", details: ["Adds \"ecology.nls\""], lines: [
          { kind: "same", text: "globals [ max-sheep ]", old: 1, new: 1 }, { kind: "added", text: "__includes [ \"ecology.nls\" ]", old: null, new: 2 }] },
        { part: "code", name: "patches-own", action: "changed", details: [`Adds ${vars}`], lines: [
          { kind: "removed", text: "patches-own [ countdown ]", old: 5, new: null },
          { kind: "added", text: `patches-own [ countdown ${vars} ]`, old: null, new: 6 }] },
        ...sliders.slice(0, 4).map((n) => ({ part: "widget", name: n, action: "added", details: ["Slider"], lines: [] })),
      ],
    },
  };
};

export const ecologyHandlers: Record<string, (a: Args) => unknown> = {
  ecology_catalog: () => structuredClone(catalog),
  ecology_state: () => structuredClone(state()),
  ecology_starter: (a) => ({ processes: { [String(a.process).trim()]: { kind: kindOf(a.model)?.kind ?? "wind-erosion", model: a.model } }, names: {} }),
  ecology_preview: (a) => preview(a.settings),
  ecology_apply: (a) => { settings = structuredClone(a.settings); included = true; return structuredClone(state()); },
};
