import { test } from "node:test";
import assert from "node:assert/strict";
import {
  alreadyApplied, appliedWords, argumentRequired, buildParams, callInSetupDisabledReason, defaultArguments, defaultForm, fileText, footerText,
  isNetLogoName, listOrder, problems, sameNumbersText, suggestInputs, unavailableText,
  canApply, groupBySubject, kindOf, pageOnlyText, statusChip, statusText,
} from "../src/equation/logic";
import type { EquationDesc, EqStateEntry } from "../src/equation/types";

const arg = (name: string, def: string | null = null) => ({ name, unit: "", description: "", default: def });

const meta: Omit<EquationDesc, "id" | "label"> = {
  kind: "patch-layer", subject: "Earth science", subjects: ["Earth science"], topic: "Terrain", status: "from-showcase",
  description: "", reference: "", available: true, unavailableReason: null, files: [] as string[], procedure: "", result: null, inputs: [], arguments: [] as EquationDesc["arguments"], sameNumbers: null,
  evidence: "", source: null, libraryFile: null as string | null, requiresFiles: [] as string[], reporter: null, returns: null, callTemplate: null, code: null, usesRandom: false,
};

const hillshade: EquationDesc = {
  ...meta, id: "hillshade", label: "Hillshade", description: "", reference: "", available: true, unavailableReason: null, files: ["terrain.nls"],
  procedure: "update-hillshade", result: { name: "relief", description: "", unit: "" },
  inputs: [{ name: "elevation", description: "", unit: "m" }],
  arguments: [arg("cell-size"), arg("azimuth", "315"), arg("altitude", "45")], sameNumbers: true,
};

const viewshed: EquationDesc = {
  ...meta, id: "viewshed", label: "Viewshed", description: "", reference: "", available: false, unavailableReason: "No plain NetLogo version exists yet.",
  files: [], procedure: "", result: null, inputs: [], arguments: [], sameNumbers: false,
};

const entry = (over: Partial<EqStateEntry> = {}): EqStateEntry => ({
  id: "hillshade", available: true, applied: false, procedure: "", inputs: [{ name: "elevation", found: "elevation" }],
  result: "", resultDeclared: false, called: false, files: [], ...over,
});

test("the list puts the equations that can be put in code first and keeps the host's order", () => {
  const slope = { ...hillshade, id: "slope" };
  assert.deepEqual(listOrder([viewshed, hillshade, slope]).map((e) => e.id), ["hillshade", "slope", "viewshed"]);
});

test("an unavailable equation says why, in the host's words", () => {
  assert.equal(unavailableText(viewshed), "Viewshed cannot be put in code yet. No plain NetLogo version exists yet.");
  assert.equal(unavailableText({ ...viewshed, unavailableReason: null }), "Viewshed cannot be put in code yet.");
});

test("arguments start on their defaults: hillshade 315 and 45, the others empty", () => {
  assert.deepEqual(defaultArguments(hillshade), { "cell-size": "", azimuth: "315", altitude: "45" });
});

test("an argument is required only without a default: for the call in setup, and always for a reporter", () => {
  assert.equal(argumentRequired(null, true), true);
  assert.equal(argumentRequired(null, false), false);
  assert.equal(argumentRequired("315", true), false);
  assert.equal(argumentRequired(null, false, "reporter"), true);
  assert.equal(argumentRequired("1", false, "reporter"), false);
});

test("an input starts on the variable the host found, else one named like it, else none", () => {
  const vars = ["elevation", "altitude-m", "countdown"];
  assert.deepEqual(suggestInputs(hillshade, entry({ inputs: [{ name: "elevation", found: "altitude-m" }] }), vars), { elevation: "altitude-m" });
  assert.deepEqual(suggestInputs(hillshade, entry({ inputs: [{ name: "elevation", found: true }] }), vars), { elevation: "elevation" });
  assert.deepEqual(suggestInputs(hillshade, entry({ inputs: [{ name: "elevation", found: null }] }), vars), { elevation: "elevation" });
  assert.deepEqual(suggestInputs(hillshade, undefined, ["countdown"]), { elevation: "" });
  // a found name the model no longer has is not used
  assert.deepEqual(suggestInputs(hillshade, entry({ inputs: [{ name: "elevation", found: "gone" }] }), ["countdown"]), { elevation: "" });
});

test("the starting form uses the catalog's names, or the model's when the equation is already in it", () => {
  const fresh = defaultForm(hillshade, entry(), ["elevation"]);
  assert.equal(fresh.procedure, "update-hillshade");
  assert.equal(fresh.result, "relief");
  assert.equal(fresh.callInSetup, false);
  const used = defaultForm(hillshade, entry({ applied: true, procedure: "shade-it", result: "light" }), ["elevation"]);
  assert.equal(used.procedure, "shade-it");
  assert.equal(used.result, "light");
});

test("call in setup is disabled, with the reason, when the model has no setup procedure", () => {
  assert.equal(callInSetupDisabledReason(true), null);
  assert.match(callInSetupDisabledReason(false) ?? "", /no setup procedure/);
});

test("NetLogo names: no spaces, brackets or quotes, and not a number", () => {
  assert.equal(isNetLogoName("update-slope"), true);
  assert.equal(isNetLogoName("relief?"), true);
  for (const bad of ["", "two words", "a[b]", "a(b)", "a\"b", "12", "a;b"]) assert.equal(isNetLogoName(bad), false, bad);
});

test("nothing blocks a complete form with the call left out", () => {
  const form = defaultForm(hillshade, entry(), ["elevation"]);
  assert.deepEqual(problems(hillshade, form, { hasSetup: true }), []);
});

test("an unmapped input blocks, naming it", () => {
  const form = defaultForm(hillshade, entry(), []);
  assert.deepEqual(problems(hillshade, form, { hasSetup: true }), ["Choose the patch variable that holds elevation."]);
});

test("the result cannot also be an input, and names must be valid", () => {
  const form = { ...defaultForm(hillshade, entry(), ["elevation"]), result: "elevation", procedure: "my proc" };
  const found = problems(hillshade, form, { hasSetup: true });
  assert.equal(found.length, 2);
  assert.match(found[0], /also an input/);
  assert.match(found[1], /procedure a name/);
});

test("the call in setup needs a setup procedure and a value for each argument with no default", () => {
  const form = { ...defaultForm(hillshade, entry(), ["elevation"]), callInSetup: true };
  assert.deepEqual(problems(hillshade, form, { hasSetup: true }), ["Give cell-size a value: the call in setup needs it."]);
  const filled = { ...form, args: { ...form.args, "cell-size": "30" } };
  assert.deepEqual(problems(hillshade, filled, { hasSetup: true }), []);
  assert.match(problems(hillshade, filled, { hasSetup: false })[0], /no setup procedure/);
});

test("an unavailable equation blocks with its sentence", () => {
  const form = defaultForm(viewshed, undefined, []);
  assert.deepEqual(problems(viewshed, form, { hasSetup: true }), [unavailableText(viewshed)]);
});

test("the host gets the mapping, the filled arguments, and names only when they are not the catalog's", () => {
  const form = { ...defaultForm(hillshade, entry(), ["elevation"]), callInSetup: true };
  form.args["cell-size"] = " 30 ";
  assert.deepEqual(buildParams(hillshade, form), {
    equation: "hillshade", inputs: { elevation: "elevation" }, arguments: { "cell-size": "30", azimuth: "315", altitude: "45" }, callInSetup: true,
  });
  const renamed = { ...form, result: "light", procedure: "shade-it", args: { ...form.args, azimuth: "" } };
  const p = buildParams(hillshade, renamed);
  assert.equal(p.result, "light");
  assert.equal(p.procedure, "shade-it");
  assert.deepEqual(p.arguments, { "cell-size": "30", altitude: "45" });
});

test("an equation is already in the model when its procedure is there under this name, with the call if one is asked for", () => {
  const form = defaultForm(hillshade, entry(), ["elevation"]);
  assert.equal(alreadyApplied(undefined, form), false);
  assert.equal(alreadyApplied(entry({ applied: false }), form), false);
  const here = entry({ applied: true, procedure: "update-hillshade", called: false });
  assert.equal(alreadyApplied(here, form), true);
  assert.equal(alreadyApplied(here, { ...form, callInSetup: true }), false);
  assert.equal(alreadyApplied(here, { ...form, procedure: "another" }), false);
});

test("the same-numbers badge", () => {
  assert.deepEqual(sameNumbersText(true), { same: true, text: "Same numbers in NetLogo and Logos" });
  assert.equal(sameNumbersText(false).same, false);
  assert.equal(sameNumbersText(null).same, false);
  assert.deepEqual(sameNumbersText("Bit for bit"), { same: true, text: "Bit for bit" });
});

test("files are described by what applying does to them", () => {
  assert.match(fileText({ name: "terrain.nls", status: "absent", action: "copy" }), /Copied beside the model/);
  assert.match(fileText({ name: "terrain.nls", status: "same", action: "keep" }), /Already beside the model/);
  assert.match(fileText({ name: "terrain.nls", status: "different", action: "none" }), /different file/);
  assert.match(fileText({ name: "terrain.nls", status: "included-elsewhere", action: "none" }), /another file/);
});

test("the footer says what applying does, or that it was applied", () => {
  assert.match(footerText(false, true), /Not applied yet.*call in setup.*one undo step/);
  assert.doesNotMatch(footerText(false, false), /call in setup/);
  assert.equal(footerText(true, false), "Applied.");
});

const logistic: EquationDesc = {
  ...meta, id: "logistic-growth", label: "Logistic growth", kind: "reporter", subject: "Ecology", subjects: ["Ecology", "Demography"], topic: "Population growth",
  status: "checked", files: ["eq-ecology.nls"], libraryFile: "eq-ecology.nls", reporter: "logistic-growth-step", callTemplate: "logistic-growth-step n r k dt",
  arguments: [arg("n"), arg("r"), arg("k"), arg("dt", "1")], returns: { name: "next-n", description: "", unit: "individuals" },
  sameNumbers: "Plain NetLogo only.",
};

const fick: EquationDesc = { ...meta, id: "fick", label: "Fick", kind: "page-only", subject: "Physics", subjects: ["Physics"], topic: "Diffusion", status: "draft", code: "diffuse x 0.5", available: true };

test("the list groups under subject headings, then topics, listing an equation under every subject it names", () => {
  const g = groupBySubject([viewshed, hillshade, logistic, fick]);
  assert.deepEqual(g.map((x) => x.subject), ["Earth science", "Ecology", "Demography", "Physics"]);
  assert.deepEqual(g[0].topics[0].equations.map((e) => e.id), ["hillshade", "viewshed"]);
  assert.deepEqual(g[2].topics[0].equations.map((e) => e.id), ["logistic-growth"]);
});

test("status chips use plain words", () => {
  assert.equal(statusChip("checked"), "Checked");
  assert.equal(statusChip("draft"), "Draft");
  assert.equal(statusChip("from-showcase"), "From a showcase");
  assert.match(statusText("draft"), /not been checked/);
});

test("kinds: a missing kind is patch-layer; page-only never applies", () => {
  assert.equal(kindOf({ kind: undefined as never }), "patch-layer");
  assert.equal(canApply(logistic), true);
  assert.equal(canApply(fick), false);
  assert.equal(canApply(viewshed), false);
  assert.deepEqual(problems(fick, defaultForm(fick, undefined, []), { hasSetup: true }), [pageOnlyText(fick)]);
});

test("a reporter needs each argument without a default, as the host does, and sends only arguments", () => {
  const form = defaultForm(logistic, undefined, []);
  assert.deepEqual(problems(logistic, form, { hasSetup: false }), [
    "Give n a value: it has no starting value.",
    "Give r a value: it has no starting value.",
    "Give k a value: it has no starting value.",
  ]);
  const filled = { ...form, args: { ...form.args, n: "count turtles", r: "0.1", k: " 50 " }, callInSetup: true };
  assert.deepEqual(problems(logistic, filled, { hasSetup: false }), []);
  assert.deepEqual(buildParams(logistic, filled), {
    equation: "logistic-growth", inputs: {}, arguments: { n: "count turtles", r: "0.1", k: "50", dt: "1" }, callInSetup: false,
  });
});

test("a reporter in the model counts as applied whatever its names", () => {
  assert.equal(alreadyApplied({ ...entry({ id: "logistic-growth", applied: true, procedure: "logistic-growth-step" }), kind: "reporter" }, defaultForm(logistic, undefined, [])), true);
  assert.match(footerText(false, false, "reporter"), /adds the include/);
  assert.match(footerText(false, false, "page-only"), /copy it into your model/);
});

test("a blank starting value is no starting value, and Apply is told in words", () => {
  assert.equal(argumentRequired("  ", true), true);
  const r = {
    files: [{ name: "eq-terrain.nls", wrote: true }], procedure: "update-slope", addedVariables: ["slope"], setupCall: "update-slope 2000", notes: [], summary: "", state: { equations: [], patchVariables: [], hasSetup: true },
  };
  assert.equal(appliedWords(r, true), "Applied: copied eq-terrain.nls beside the model; added the patch variable slope; added the procedure update-slope; added the call update-slope 2000 to setup.");
  assert.match(appliedWords({ ...r, setupCall: null }, true), /added no call to setup/);
  assert.doesNotMatch(appliedWords({ ...r, setupCall: null }, false), /no call/);
});
