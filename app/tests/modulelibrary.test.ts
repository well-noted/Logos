import { test } from "node:test";
import assert from "node:assert/strict";
import { buildLibrary, firstSentence, shortLabel, snapshotLibrary, type BehaviorCatalog, type EcologyCatalog } from "../src/library/data";
import {
  categoryFor, citeChips, count, equationInCode, NO_PLAIN_VERSION, facetValues, facetsFor, filterCategory, groupByCategory, janssenSeries, modulesInModel, passes, searchModules,
  texFor, toblerSeconds, toblerSpeed,
} from "../src/library/logic";
import { splitMath } from "../src/library/math";

const lib = snapshotLibrary();
const none: ReadonlySet<string> = new Set();

test("the snapshot holds the five categories and every module sits in a known group", () => {
  assert.deepEqual(lib.categories.map((c) => c.id), ["decisions", "environment", "equations", "data", "time"]);
  for (const m of lib.modules) {
    const c = lib.categories.find((x) => x.id === m.cat);
    assert.ok(c, `${m.id}: category`);
    assert.ok(c.groups.some((g) => g.id === m.group), `${m.id}: group ${m.group}`);
  }
  assert.equal(new Set(lib.modules.map((m) => m.id)).size, lib.modules.length, "ids are unique");
  assert.equal(lib.sources.decisions, "snapshot");
  assert.equal(lib.sources.equations, "snapshot");
});

test("a use-this-when line shows only where the reviewed file has an entry", () => {
  const logit = lib.byId["random-utility"];
  assert.ok(logit.useWhen.length > 0);
  assert.ok(logit.checkedAgainst.length > 0, "a checked line says what it was checked against");
  const time = lib.byId["continuous-time"];
  assert.equal(time.useWhen, "");
  assert.equal(time.notFit, "");
  assert.deepEqual(time.checkedAgainst, []);
  // "not a good fit when" exists only where the entry has one.
  const withNot = lib.modules.filter((m) => m.notFit);
  const withUse = lib.modules.filter((m) => m.useWhen);
  assert.ok(withNot.length > 0 && withNot.length < withUse.length);
  for (const m of withNot) assert.ok(m.useWhen, `${m.id}: a not-fit line comes with a use line`);
});

test("a missing or partial citation says so, never a made-up one", () => {
  const walking = lib.byId["walking-time"];
  assert.equal(citeChips(walking).warn, "Author and year only");
  const catchment = lib.byId["catchment"];
  assert.equal(catchment.refStatus, "none");
  assert.deepEqual(citeChips(catchment), { warn: "No citation recorded", title: catchment.refNote });
  const white = lib.byId["white-1979"];
  assert.equal(citeChips(white).warn, undefined);
  assert.equal(citeChips(white).cite, "White (1979)");
  assert.equal(citeChips(lib.byId["glo30"]).warn, "No citation recorded");
});

test("a category's modules come grouped in the category's own order", () => {
  const groups = filterCategory(lib, "environment", {}, none);
  assert.deepEqual(groups.map((g) => g.group), ["wind", "soil"]);
  assert.equal(groups[0].modules.length, 6);
  assert.equal(groups[1].modules.length, 3);
  assert.ok(groups[0].note);
});

test("a facet filter keeps only matching modules, and Any keeps all", () => {
  const f = facetsFor("environment").find((x) => x.key === "output")!;
  const values = facetValues(lib, "environment", f);
  assert.deepEqual(values.sort(), ["Change in the soil level", "Soil lost over the step"]);
  const soil = filterCategory(lib, "environment", { output: "Change in the soil level" }, none).flatMap((g) => g.modules);
  assert.deepEqual(soil.map((m) => m.id).sort(), ["janssen-2010-hysteresis", "janssen-2010-irreversible", "janssen-2010-reversible"]);
  const any = filterCategory(lib, "environment", { output: "" }, none).flatMap((g) => g.modules);
  assert.equal(any.length, 9);
});

test("only full citations, only modules the open model uses, and both together", () => {
  const full = filterCategory(lib, "decisions", { full: true }, none).flatMap((g) => g.modules);
  assert.ok(full.length > 0 && full.every((m) => m.refStatus === "full"));
  assert.ok(full.length < lib.modules.filter((m) => m.cat === "decisions").length);
  const mine = new Set(["random-utility", "moore-radius"]);
  const inMine = filterCategory(lib, "decisions", { mine: true }, mine).flatMap((g) => g.modules);
  assert.deepEqual(inMine.map((m) => m.id).sort(), ["moore-radius", "random-utility"]);
  assert.equal(passes(lib.byId["satisficing"], lib, { mine: true }, mine), false);
  const both = filterCategory(lib, "decisions", { mine: true, full: true }, mine).flatMap((g) => g.modules);
  assert.ok(both.every((m) => mine.has(m.id) && m.refStatus === "full"));
});

test("filters that match nothing give no groups (the page then offers to clear them)", () => {
  assert.deepEqual(filterCategory(lib, "time", { full: true }, none), []);
  assert.deepEqual(filterCategory(lib, "decisions", { what: "No such thing" }, none), []);
});

test("search needs every word, ignores case, and looks through name, purpose, reference and tags", () => {
  assert.ok(searchModules(lib, "erosion").length >= 5);
  const both = searchModules(lib, "Wind  EROSION").map((m) => m.id);
  assert.ok(both.includes("rweq-1998"));
  const one = searchModules(lib, "Tobler").map((m) => m.id);
  assert.ok(one.includes("walking-time"));
  assert.ok(searchModules(lib, "Simon").some((m) => m.id === "satisficing"), "an author in the reference");
  assert.ok(searchModules(lib, "erosion tobler").length === 0, "all words must match");
});

test("search with no results, and with no words, is empty", () => {
  assert.deepEqual(searchModules(lib, "predator prey"), []);
  assert.deepEqual(searchModules(lib, ""), []);
  assert.deepEqual(searchModules(lib, "   "), []);
});

test("search results group by category in the categories' order", () => {
  const groups = groupByCategory(lib, searchModules(lib, "erosion"));
  const order = lib.categories.map((c) => c.id);
  assert.deepEqual(groups.map((g) => g.cat.id), order.filter((id) => groups.some((g) => g.cat.id === id)));
  assert.equal(groups.reduce((n, g) => n + g.modules.length, 0), searchModules(lib, "erosion").length);
});

test("the hub's and the palette's words name the same categories", () => {
  assert.equal(categoryFor("behavior"), "decisions");
  assert.equal(categoryFor("Environment"), "environment");
  assert.equal(categoryFor("equations"), "equations");
  assert.equal(categoryFor("data"), "data");
  assert.equal(categoryFor("time"), "time");
  assert.equal(categoryFor("places"), undefined);
  assert.equal(categoryFor(undefined), undefined);
});

test("the modules an open model uses come from its behavior and environment settings", () => {
  const behavior = { present: true, settings: { breeds: { homesteads: { paradigm: "random-utility", topology: "moore-radius" }, farmers: { paradigm: "random-utility", topology: "mean-field" } } } };
  const ecology = { present: true, settings: { processes: { "wind-erosion": { model: "rweq-1998", models: ["white-1979"] } } } };
  const m = modulesInModel(behavior, ecology);
  assert.equal(m.get("random-utility"), "homesteads, farmers");
  assert.equal(m.get("moore-radius"), "homesteads");
  assert.equal(m.get("rweq-1998"), "wind-erosion");
  assert.equal(m.get("white-1979"), "wind-erosion");
  assert.equal(modulesInModel(null, null).size, 0);
  assert.equal(modulesInModel({ present: false, settings: { breeds: { x: { paradigm: "q-learning" } } } }, null).size, 0);
});

const liveBehavior: BehaviorCatalog = {
  paradigms: [
    { id: "random-utility", label: "Random utility (McFadden 1974)", reference: "McFadden, D. (1974). Conditional logit analysis of qualitative choice behavior.", description: "Choose among options with probability rising with their utility.", breedOwnVars: ["action"], sliders: [{ name: "temperature", min: 0.1, max: 5, default: 1, step: 0.1 }] },
    { id: "brand-new", label: "Brand new rule (Someone 2030)", reference: "", description: "A rule the snapshot does not know. It has two sentences.", sliders: [] },
  ],
  topologies: [{ id: "moore-radius", label: "Neighbors within a radius", description: "Peers are the agents within a radius.", sliders: [{ name: "peer-radius", min: 1, max: 10, default: 2, step: 1 }] }],
};
const liveEcology: EcologyCatalog = {
  kinds: [{ kind: "soil-quality", label: "Soil quality", models: [{
    id: "janssen-2010-hysteresis", kind: "soil-quality", label: "Soil quality, hysteresis (Janssen 2010)", reference: "Janssen (2010) in full.", description: "Hysteresis, in the host's words.",
    assumptions: ["First assumption.", "Second assumption."], inputs: ["resource", "capacity"], parameters: [{ name: "janssen-eta", min: 0, max: 2, default: 0.5, step: 0.05, source: "Table 2" }],
  }] }],
};

test("the host's catalogs are laid over the snapshot and marked live", () => {
  const l = buildLibrary({ behavior: liveBehavior, ecology: liveEcology });
  assert.equal(l.sources.decisions, "live");
  assert.equal(l.sources.environment, "live");
  assert.equal(l.sources.equations, "snapshot");
  const ru = l.byId["random-utility"];
  assert.equal(ru.where, "live");
  assert.equal(ru.desc, "Choose among options with probability rising with their utility.");
  assert.equal(ru.params?.[0][0], "temperature");
  // The saved snapshot's other fields (math, example, showcase use) stay.
  assert.equal(ru.example, "logit");
  assert.ok(ru.usedBy.length > 0);
  assert.equal(lib.byId["random-utility"].where, "snapshot", "the snapshot itself is not changed");
  const e = l.byId["janssen-2010-hysteresis"];
  assert.deepEqual(e.assumptions, ["First assumption.", "Second assumption."]);
  assert.equal(e.paramsAll, true);
  assert.deepEqual(e.params, [["janssen-eta", 0, 2, 0.5, 0.05, "Table 2"]]);
  // A module the host serves and the snapshot lacks is still listed, with what the host says.
  const nb = l.byId["brand-new"];
  assert.equal(nb.name, "Brand new rule");
  assert.equal(nb.purpose, "A rule the snapshot does not know.");
  assert.equal(nb.refStatus, "none");
  assert.equal(nb.cat, "decisions");
});

test("a reference that changed is no longer marked as reviewed, one that did not keeps its review", () => {
  const same = buildLibrary({ behavior: liveBehavior });
  assert.equal(same.byId["random-utility"].refStatus, lib.byId["random-utility"].refStatus, "same text: same status");
  const changed = buildLibrary({ behavior: { ...liveBehavior, paradigms: [{ ...liveBehavior.paradigms[0], reference: "A different reference." }] } });
  assert.equal(changed.byId["random-utility"].refStatus, "partial");
  assert.match(changed.byId["random-utility"].refNote, /not been reviewed/);
  const gone = buildLibrary({ behavior: { ...liveBehavior, paradigms: [{ ...liveBehavior.paradigms[0], reference: "" }] } });
  assert.equal(gone.byId["random-utility"].refStatus, "none");
});

test("math is shown only for the catalog text it was written for", () => {
  assert.equal(texFor("same", "same", "$x$"), "$x$");
  assert.equal(texFor("changed", "same", "$x$"), undefined);
  assert.equal(texFor(undefined, "same", "$x$"), undefined);
  assert.equal(texFor("same", "same", undefined), undefined);
  assert.deepEqual(splitMath("a $x^2$ b $y$"), [{ math: false, text: "a " }, { math: true, text: "x^2" }, { math: false, text: " b " }, { math: true, text: "y" }]);
  assert.deepEqual(splitMath("no math here"), [{ math: false, text: "no math here" }]);
});

test("the small examples compute from the catalog's own formulas", () => {
  // Tobler: 6 km/h on a descent of -0.05, and the same ground the other way is slower.
  assert.equal(toblerSpeed(-0.05), 6);
  assert.ok(toblerSpeed(0.1) < toblerSpeed(-0.1) + 1);
  assert.equal(Math.round(toblerSeconds(-0.05)), 60);
  // Janssen: no use and a full capacity stays full; heavy use runs the soil down in every case.
  for (const gamma of [0, 1, 2]) assert.ok(Math.abs(janssenSeries(100, 0, gamma, 0.1)[150] - 100) < 1e-9);
  for (const [g, gr] of [[0, 0.05], [1, 0.0844], [2, 0.1188]]) assert.equal(janssenSeries(50, 3, g, gr)[150], 0);
  const s = janssenSeries(20, 0, 0, 0.05);
  assert.ok(s.every((v) => v >= 0 && v <= 100) && s[150] > s[0]);
});

test("small text helpers", () => {
  assert.equal(shortLabel("Satisficing (Simon 1955)"), "Satisficing");
  assert.equal(shortLabel("Cost distance"), "Cost distance");
  assert.equal(firstSentence("Hello there. More."), "Hello there.");
  assert.equal(firstSentence("No full stop"), "No full stop");
  assert.equal(count(1, "module"), "1 module");
  assert.equal(count(3, "module"), "3 modules");
});

test("each equation says whether its plain NetLogo exists, and only the ones that do can be added later", () => {
  const waves = Object.entries(lib.eqcode).map(([id, q]) => [id, q.wave] as const);
  assert.ok(waves.some(([, w]) => w === "1"));
  assert.ok(waves.some(([, w]) => w === "later"));
  for (const [id] of waves) assert.equal(lib.byId[id].cat, "equations", id);
  for (const w of new Set(waves.map(([, x]) => x))) assert.ok(lib.waveText[w], `wave ${w} has its words`);
});

test("Use in my code is offered for exactly the equations that have a plain NetLogo version", () => {
  for (const [id, q] of Object.entries(lib.eqcode)) {
    const a = equationInCode(id, lib.eqcode);
    if (q.wave === "later") assert.equal(a.reason, NO_PLAIN_VERSION, id);
    else assert.ok(a.tabId, id);
  }
  assert.equal(equationInCode("slope", lib.eqcode).tabId, "slope");
  assert.equal(equationInCode("walking-time", lib.eqcode).tabId, "walking-time");
  assert.equal(equationInCode("wind-step", lib.eqcode).tabId, "wind-erosion", "the tab calls it wind-erosion");
  assert.equal(equationInCode("viewshed", lib.eqcode).reason, NO_PLAIN_VERSION);
  assert.equal(equationInCode("aspect", lib.eqcode).reason, NO_PLAIN_VERSION, "no entry at all means no plain version");
  assert.doesNotMatch(NO_PLAIN_VERSION, /release|later|build|yet|soon/i);
});

test("nothing in the library data says a thing is for a release, a build or a step", () => {
  const texts = [...Object.values(lib.waveText), ...lib.modules.map((m) => m.status ?? "")];
  for (const t of texts) assert.doesNotMatch(t, /release|later build|data panel|equations build|mockup/i, t);
});
