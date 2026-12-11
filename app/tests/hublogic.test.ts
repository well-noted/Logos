import assert from "node:assert/strict";
import { test } from "node:test";
import {
  ADD_PLACE_FIRST, DATA_COMING_TEXT, PLACE_COMING_TEXT, TIME_DONE_REASON, behaviorLine, continuousTimeAdded, dataLine, environmentLine, extentFromObserve, firstOpenRow, hasPlace, hubRows, placeLine,
  rowAfterKey, shortModuleName, type HubFacts,
} from "../src/addhub/hublogic";

const world = { name: "Salt River", eraLabel: "AD 1100", layers: [{ basis: "real" }, { basis: "stand-in" }, { basis: "reconstructed" }] };
const base: HubFacts = {
  world: null, extent: null, behavior: null, paradigmLabels: {}, environment: null, timeAdded: false,
  canAddPlace: false, dataStepAvailable: false, libraryAvailable: false,
};
const byId = (f: HubFacts) => Object.fromEntries(hubRows(f).map((r) => [r.id, r]));

test("a model with nothing added: Place off until R2, Data waits for a place, the rest open", () => {
  const r = byId(base);
  assert.deepEqual(Object.keys(r), ["place", "data", "behavior", "environment", "time"]);
  assert.equal(r.place.state, "No place yet");
  assert.equal(r.place.button, "Add a place…");
  assert.equal(r.place.disabled, true);
  assert.equal(r.place.reason, PLACE_COMING_TEXT);
  assert.equal(r.data.disabled, true);
  assert.equal(r.data.reason, ADD_PLACE_FIRST);
  assert.equal(r.data.state, "Not added yet");
  assert.equal(r.behavior.disabled, false);
  assert.equal(r.behavior.button, "Add a behavior module…");
  assert.equal(r.behavior.state, "Not added yet");
  assert.equal(r.environment.button, "Add an environmental module…");
  assert.equal(r.environment.hint, "Works on any patches. A real place gives it real land.");
  assert.equal(r.environment.disabled, false);
  assert.equal(r.time.state, "Ticks only");
  assert.equal(r.time.button, "Add continuous time");
  assert.equal(r.time.disabled, false);
  assert.ok(Object.values(r).every((x) => !x.done));
});

test("button titles are the commands' titles for Behavior, Environment and Time", () => {
  const r = byId(base);
  assert.equal(r.behavior.button, "Add a behavior module…");
  assert.equal(r.environment.button, "Add an environmental module…");
  assert.equal(r.time.button, "Add continuous time");
  assert.deepEqual(hubRows(base).map((x) => x.command), ["model.addPlace", "model.addData", "model.behavior", "model.ecology", "model.addTime"]);
});

test("first open row skips rows that are added or disabled", () => {
  assert.equal(firstOpenRow(hubRows(base)), "behavior");
  assert.equal(firstOpenRow(hubRows({ ...base, canAddPlace: true })), "place");
  const withPlace = { ...base, world: { ...world, layers: [] }, dataStepAvailable: true };
  assert.equal(firstOpenRow(hubRows(withPlace)), "data");
  const dataDone = { ...base, world, dataStepAvailable: true };
  assert.equal(firstOpenRow(hubRows(dataDone)), "behavior");
  // After a place is built (the World card): Place and Data done, so Behavior.
  assert.equal(firstOpenRow(hubRows({ ...dataDone, canAddPlace: true })), "behavior");
});

test("every row added or disabled puts focus on Place", () => {
  const all: HubFacts = {
    ...base, world, dataStepAvailable: true, timeAdded: true,
    behavior: { present: true, included: true, settings: { breeds: { sheep: { paradigm: "random-utility" } } } },
    environment: { present: true, included: true, settings: { processes: { wind: { kind: "wind-erosion" } } } },
  };
  assert.ok(hubRows(all).every((r) => r.done));
  assert.equal(firstOpenRow(hubRows(all)), "place");
});

test("a place with data: the Place row opens the map, the Data row says what the world has", () => {
  const f = { ...base, world, extent: "40 km by 40 km, 90 m patches", dataStepAvailable: true };
  const r = byId(f);
  assert.equal(r.place.state, "Place: 40 km by 40 km, 90 m patches (Salt River)");
  assert.equal(r.place.button, "Open the map");
  assert.equal(r.place.disabled, false);
  assert.equal(r.place.done, true);
  assert.equal(r.data.state, "3 layers · AD 1100 · 1 stand-in");
  assert.equal(r.data.button, "Change data…");
  assert.equal(r.data.disabled, false);
  assert.equal(r.environment.hint, null);
});

test("Data with a place but no data panel in this build says it is coming", () => {
  const r = byId({ ...base, world: { ...world, layers: [] } });
  assert.equal(r.data.disabled, true);
  assert.equal(r.data.reason, DATA_COMING_TEXT);
  assert.equal(r.data.state, "Not added yet");
  assert.equal(r.data.button, "Add data…");
});

test("a place can be added once the host can: the Place row is then open", () => {
  const r = byId({ ...base, canAddPlace: true });
  assert.equal(r.place.disabled, false);
  assert.equal(r.place.reason, null);
});

test("Time: added disables the button and says how to undo", () => {
  const r = byId({ ...base, timeAdded: true });
  assert.equal(r.time.state, "Added: continuous time");
  assert.equal(r.time.button, "Added");
  assert.equal(r.time.disabled, true);
  assert.equal(r.time.reason, TIME_DONE_REASON);
  assert.equal(r.time.done, true);
});

test("Module Library links show only when the library exists, and Place never has one", () => {
  assert.ok(hubRows(base).every((r) => r.libraryLink === null));
  const r = byId({ ...base, libraryAvailable: true });
  assert.equal(r.place.libraryLink, null);
  assert.equal(r.data.libraryLink, "Browse the Module Library: data");
  assert.equal(r.behavior.libraryLink, "Browse the Module Library: behavior modules");
  assert.equal(r.environment.libraryLink, "Browse the Module Library: environmental modules");
  assert.equal(r.time.libraryLink, "Learn about continuous time");
  assert.deepEqual(hubRows({ ...base, libraryAvailable: true }).map((x) => x.libraryKind), [null, "data", "behavior", "environment", "time"]);
});

test("place line: name only, name with size, and none", () => {
  assert.equal(placeLine(null, null), "No place yet");
  assert.equal(placeLine({ name: null, eraLabel: null, layers: [] }, "x"), "No place yet");
  assert.equal(placeLine(world, null), "Place: Salt River");
  assert.equal(placeLine(world, "6.6 km by 5.9 km, 10 m patches"), "Place: 6.6 km by 5.9 km, 10 m patches (Salt River)");
});

test("size from the host's answers: envelope and world size, or null when any is missing", () => {
  const ok = (text: string) => ({ text, ok: true });
  assert.equal(extentFromObserve([ok("[0 40000 0 40000]"), ok("100"), ok("100")]), "40 km by 40 km, 400 m patches");
  assert.equal(extentFromObserve([{ text: "x", ok: false }, ok("100"), ok("100")]), null);
  assert.equal(extentFromObserve([ok("[0 40000 0 40000]"), ok("100")]), null);
  assert.equal(extentFromObserve(undefined), null);
  assert.equal(extentFromObserve([ok("[5 1 0 1]"), ok("10"), ok("10")]), null);
});

test("data line leaves out what is not known", () => {
  assert.equal(dataLine(null), "Not added yet");
  assert.equal(dataLine({ name: "x", eraLabel: null, layers: [] }), "Not added yet");
  assert.equal(dataLine({ name: "x", eraLabel: null, layers: [{ basis: null }] }), "1 layer");
  assert.equal(dataLine({ name: "x", eraLabel: "AD 1100", layers: [{ basis: "stand-in" }, { basis: "stand-in" }] }), "2 layers · AD 1100 · 2 stand-ins");
});

test("module names drop the citation, or fall back to the id in words", () => {
  assert.equal(shortModuleName("random-utility", "Random utility (McFadden 1974)"), "Random utility");
  assert.equal(shortModuleName("q-learning", "Q-learning"), "Q-learning");
  assert.equal(shortModuleName("random-utility"), "Random utility");
});

test("behavior line: one breed, two breeds, three or more, not in the code, and none", () => {
  const labels = { "random-utility": "Random utility (McFadden 1974)", imitation: "Imitate the best (Nowak and May 1992)" };
  const st = (breeds: Record<string, { paradigm: string }>, included = true) => ({ present: true, included, settings: { breeds } });
  assert.equal(behaviorLine(null), "Not added yet");
  assert.equal(behaviorLine({ present: false, included: false, settings: {} }), "Not added yet");
  assert.equal(behaviorLine(st({ sheep: { paradigm: "random-utility" } }), labels), "Added: Random utility for sheep");
  assert.equal(behaviorLine(st({ sheep: { paradigm: "random-utility" }, farmers: { paradigm: "imitation" } }), labels), "Added: Random utility for sheep, Imitate the best for farmers");
  assert.equal(behaviorLine(st({ a: { paradigm: "x" }, b: { paradigm: "x" }, c: { paradigm: "x" } })), "Added for 3 breeds");
  assert.equal(behaviorLine(st({ sheep: { paradigm: "random-utility" } }, false), labels), "Saved but not in the model's code. Open to fix.");
  assert.equal(behaviorLine(st({})), "Added");
});

test("saved but not in the code is not counted as added", () => {
  const f: HubFacts = { ...base, behavior: { present: true, included: false, settings: { breeds: { sheep: { paradigm: "random-utility" } } } } };
  const r = byId(f);
  assert.equal(r.behavior.done, false);
  assert.equal(r.behavior.state, "Saved but not in the model's code. Open to fix.");
  assert.equal(r.behavior.button, "Change behavior…");
});

test("environment line: kinds in words, a count past three", () => {
  const e = (kinds: string[], included = true) => ({ present: true, included, settings: { processes: Object.fromEntries(kinds.map((k, i) => [`p${i}`, { kind: k }])) } });
  assert.equal(environmentLine(null), "Not added yet");
  assert.equal(environmentLine(e(["wind-erosion"])), "Added: wind erosion");
  assert.equal(environmentLine(e(["wind-erosion", "soil-quality", "wind-erosion"])), "Added: wind erosion, soil quality");
  assert.equal(environmentLine(e(["a", "b", "c", "d"])), "Added: 4 processes");
  assert.equal(environmentLine(e(["wind-erosion"], false)), "Saved but not in the model's code. Open to fix.");
  assert.equal(environmentLine(e([])), "Added");
});

test("continuous time is in the code's includes, not in a comment or another list", () => {
  assert.equal(continuousTimeAdded('__includes [ "logos-time.nls" ]\nglobals [ x ]'), true);
  assert.equal(continuousTimeAdded('__includes [ "behavior.nls" "logos-time.nls" ]'), true);
  assert.equal(continuousTimeAdded('__includes [ "behavior.nls" ]'), false);
  assert.equal(continuousTimeAdded('; __includes [ "logos-time.nls" ]\nto go end'), false);
  assert.equal(continuousTimeAdded('globals [ "logos-time.nls" ]'), false);
  assert.equal(continuousTimeAdded(""), false);
  assert.equal(continuousTimeAdded(undefined), false);
});

test("arrow keys move between the five buttons, Home and End jump, no wrap, other keys are left alone", () => {
  assert.equal(rowAfterKey("ArrowDown", "place"), "data");
  assert.equal(rowAfterKey("ArrowDown", "time"), "time");
  assert.equal(rowAfterKey("ArrowUp", "behavior"), "data");
  assert.equal(rowAfterKey("ArrowUp", "place"), "place");
  assert.equal(rowAfterKey("Home", "environment"), "place");
  assert.equal(rowAfterKey("End", "data"), "time");
  assert.equal(rowAfterKey("Enter", "data"), null);
  assert.equal(rowAfterKey("Tab", "data"), null);
});

test("a place added to a model has no name, and the hub still sees it (the Add a place page writes only the georeference)", () => {
  const w = { name: null, eraLabel: null, layers: [], place: { width: 287, height: 286 } };
  assert.equal(hasPlace(w), true);
  assert.equal(placeLine(w, null), "Place added");
  assert.equal(placeLine(w, "29 km × 29 km, 100 m patches"), "Place: 29 km × 29 km, 100 m patches");
  assert.equal(hasPlace({ name: null, eraLabel: null, layers: [] }), false);
});
