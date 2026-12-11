// Classic and Modern, Modern's modes, and where floating tools are kept.
import { test } from "node:test";
import assert from "node:assert/strict";
import { clampPlace, MODES, modeOfDoc, modeView, readPlaces, styleOf } from "../src/interface/style";

test("the interface is Classic unless Modern was chosen", () => {
  assert.equal(styleOf(undefined), "classic");
  assert.equal(styleOf("classic"), "classic");
  assert.equal(styleOf("modern"), "modern");
  assert.equal(styleOf("something else"), "classic");
});

test("four modes, Alt+1 to Alt+4, each with its side bar and tab", () => {
  assert.deepEqual(MODES.map((m) => m.key), ["Alt+1", "Alt+2", "Alt+3", "Alt+4"]);
  assert.deepEqual(modeView("explore"), { side: null, tab: "interface", docKinds: [] });
  assert.equal(modeView("build").side, "model");
  assert.equal(modeView("build").tab, "code");
  assert.equal(modeView("experiment").side, "experiments");
  assert.equal(modeView("analyze").side, "results");
  assert.ok(modeView("analyze").docKinds.includes("notebook"));
});

test("the document in front lights its mode", () => {
  assert.equal(modeOfDoc("model", "interface"), "explore");
  assert.equal(modeOfDoc("model", "info"), "explore");
  assert.equal(modeOfDoc("model", "code"), "build");
  assert.equal(modeOfDoc("model", "flowchart"), "build");
  assert.equal(modeOfDoc("experiment", "interface"), "experiment");
  assert.equal(modeOfDoc("part", "interface"), "experiment");
  assert.equal(modeOfDoc("dashboard", "interface"), "analyze");
  assert.equal(modeOfDoc("notebook", "interface"), "analyze");
  assert.equal(modeOfDoc("nls", "interface"), "build");
  // A document of no mode keeps the one in front.
  assert.equal(modeOfDoc("project", "interface"), null);
  assert.equal(modeOfDoc(null, "interface"), null);
});

test("saved places are read safely and kept on screen", () => {
  assert.deepEqual(readPlaces({ modes: { x: 10, y: 4 }, bad: { x: "1", y: 2 }, worse: null }), { modes: { x: 10, y: 4 } });
  assert.deepEqual(readPlaces(undefined), {});
  // A place from a bigger screen comes back inside a smaller window.
  assert.deepEqual(clampPlace({ x: 1800, y: 1000 }, 300, 30, 1440, 900), { x: 1140, y: 870 });
  assert.deepEqual(clampPlace({ x: -20, y: -5 }, 300, 30, 1440, 900), { x: 0, y: 0 });
  assert.deepEqual(clampPlace({ x: 400.6, y: 3.2 }, 300, 30, 1440, 900), { x: 401, y: 3 });
});
