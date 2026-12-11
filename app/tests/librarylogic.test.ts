// The Models Library's tree and search.
import { test } from "node:test";
import assert from "node:assert/strict";
import { LOGOS_ROOT, NETLOGO_ROOT, bothSources, libraryRows, searchLibrary, sourcePath } from "../src/library/librarylogic";

const m = (path: string, summary = "") => ({ name: path.split("/").pop()!.replace(/\.nlogox$/, ""), path, summary, picture: true });
const LIB = [
  m("Sample Models/Art/Fireworks.nlogox", "Rockets shoot upwards and explode."),
  m("Sample Models/Biology/Evolution/Bug Hunt Camouflage.nlogox", "Camouflage and natural selection."),
  m("Sample Models/Biology/Wolf Sheep Predation.nlogox", "The stability of predator-prey ecosystems."),
  m("Code Examples/Ask Example.nlogox", "Sheep ask patches."),
];

test("the tree shows each folder, and the models of the open ones", () => {
  const closed = libraryRows(LIB, new Set());
  assert.deepEqual(closed.map((r) => r.name), ["Sample Models", "Code Examples"]);
  const open = libraryRows(LIB, new Set(["Sample Models", "Sample Models/Biology"]));
  assert.deepEqual(open.map((r) => `${r.depth}:${r.name}`), [
    "0:Sample Models", "1:Art", "1:Biology", "2:Evolution", "2:Wolf Sheep Predation", "0:Code Examples",
  ]);
  assert.deepEqual(open.filter((r) => r.kind === "folder" && r.open).map((r) => r.path), ["Sample Models", "Sample Models/Biology"]);
});

test("search finds names first, then descriptions, with every word", () => {
  const rows = searchLibrary(LIB, "sheep");
  assert.deepEqual(rows.map((r) => r.name), ["Wolf Sheep Predation", "Ask Example"]);
  assert.equal(rows[0].kind === "model" && rows[0].detail, "Sample Models › Biology");
  assert.deepEqual(searchLibrary(LIB, "natural camouflage").map((r) => r.name), ["Bug Hunt Camouflage"]);
  assert.deepEqual(searchLibrary(LIB, "  "), []);
});

// A library model under Program Files can't be saved (a Run there would do
// nothing): Logos offers a copy, and a walkthrough keeps the copy open.
import { CopyRegistry, copyPath, readOnlyMessage } from "../src/library/librarylogic";

test("a read-only model's message says why and what the copy does", () => {
  const t = readOnlyMessage("Wolf Sheep Predation.nlogox", "run this experiment");
  assert.match(t, /^Wolf Sheep Predation\.nlogox is in a folder Logos can't write to/);
  assert.match(t, /To run this experiment, Logos saves the model first/);
  assert.match(t, /The copy opens in its place/);
});

test("the copy is offered in the Documents folder under the model's name", () => {
  const lib = "C:\\Program Files\\NetLogo 7.0.4\\models\\Sample Models\\Biology\\Wolf Sheep Predation.nlogox";
  assert.equal(copyPath(lib, "C:\\Users\\me\\Documents"), "C:\\Users\\me\\Documents\\Wolf Sheep Predation.nlogox");
  assert.equal(copyPath(lib, "C:\\Users\\me\\Documents\\"), "C:\\Users\\me\\Documents\\Wolf Sheep Predation.nlogox");
  assert.equal(copyPath("/opt/netlogo/models/A.nlogox", "/home/me/Documents"), "/home/me/Documents/A.nlogox");
  assert.equal(copyPath(lib, null), lib);
});

test("a walkthrough keeps a copy of its library model open", () => {
  const lib = "C:/Program Files/NetLogo 7.0.4/models/Sample Models/Biology/Wolf Sheep Predation.nlogox";
  const c = new CopyRegistry();
  const copy = "C:\\Users\\me\\Documents\\Wolf Sheep Predation.nlogox";
  assert.equal(c.sameOrCopyOf(copy, lib), false);
  c.record(copy, lib.replace(/\//g, "\\"));
  assert.ok(c.sameOrCopyOf(copy, lib));
  assert.ok(c.sameOrCopyOf(lib, lib));
  // A copy of the copy still counts; another model doesn't.
  c.record("D:/work/wsp2.nlogox", copy);
  assert.ok(c.sameOrCopyOf("d:\\work\\WSP2.nlogox", lib));
  assert.equal(c.sameOrCopyOf("C:/Users/me/other.nlogox", lib), false);
  assert.equal(c.sameOrCopyOf(undefined, lib), false);
});

test("both sources: Logos's models first, each source a top folder, search says which", () => {
  const logos = [
    { name: "Irrigation Game", path: "Showcase/Irrigation Game", file: "irrigation-game/irrigation-game.nlogox", summary: "Five players share a canal.", picture: true },
    { name: "Dust Bowl", path: "Showcase/Dust Bowl", file: "dustbowl/dust.nlogox", summary: "Wheat, wind and sheep pasture.", picture: true },
    { name: "Irrigation Game", path: "Social-ecological systems/Irrigation Game", file: "irrigation-game/irrigation-game.nlogox", summary: "Five players share a canal.", picture: true },
  ];
  const all = bothSources(logos, LIB);
  assert.deepEqual(libraryRows(all, new Set()).map((r) => r.name), [LOGOS_ROOT, NETLOGO_ROOT]);
  const open = libraryRows(all, new Set([LOGOS_ROOT, `${LOGOS_ROOT}/Showcase`]));
  assert.deepEqual(open.map((r) => `${r.depth}:${r.name}`), [
    "0:Logos models", "1:Showcase", "2:Irrigation Game", "2:Dust Bowl", "1:Social-ecological systems", "0:NetLogo Models Library",
  ]);
  assert.equal(all[0].source, "logos");
  assert.equal(all.at(-1)!.source, "netlogo");
  // NetLogo's path in its own library, for opening it.
  assert.equal(sourcePath(all.at(-1)!.path), "Code Examples/Ask Example.nlogox");
  // A Logos model in two categories is found once; the detail names the source.
  const rows = searchLibrary(all, "irrigation");
  assert.deepEqual(rows.map((r) => r.kind === "model" && r.detail), ["Logos models › Showcase"]);
  const sheep = searchLibrary(all, "sheep");
  assert.deepEqual(sheep.map((r) => `${r.name} (${r.kind === "model" && r.detail})`), [
    "Wolf Sheep Predation (NetLogo Models Library › Sample Models › Biology)",
    "Dust Bowl (Logos models › Showcase)",
    "Ask Example (NetLogo Models Library › Code Examples)",
  ]);
  // The index comes grouped by category, as library.rs makes it.
  // Without NetLogo, only Logos's models.
  assert.deepEqual(libraryRows(bothSources(logos, null), new Set()).map((r) => r.name), [LOGOS_ROOT]);
});

import { isWriteDenied, openRefusedMessage, unsavedOpenMessage } from "../src/library/librarylogic";

test("a refused write is told from other errors", () => {
  assert.equal(isWriteDenied(String.raw`cannot write C:\Program Files\NetLogo 7.0.4\models\behavior.toml: Access is denied. (os error 5)`), true);
  assert.equal(isWriteDenied("Permission denied (os error 13)"), true);
  assert.equal(isWriteDenied("Read-only file system (os error 30)"), true);
  assert.equal(isWriteDenied("Can't save: The filename, directory name, or volume label syntax is incorrect. (os error 123)"), false);
  assert.equal(isWriteDenied("line 3: unexpected token"), false);
});

test("the unsaved-changes question and the refused-open toast name the models", () => {
  assert.match(unsavedOpenMessage("village", "Dust Bowl"), /^village has changes that are not saved\./);
  assert.match(unsavedOpenMessage("village", "Dust Bowl"), /before Dust Bowl opens/);
  assert.equal(openRefusedMessage("Dust Bowl", "you chose to keep village open."), "Didn't open Dust Bowl: you chose to keep village open.");
});

test("a refused write reads as one plain sentence, and other errors lose the operating system's code", async () => {
  const { writeErrorWords, withoutOsCode } = await import("../src/library/librarylogic");
  assert.equal(writeErrorWords("C:\Program Files\NetLogo\m.nlogox: Access is denied. (os error 5)"), "Logos could not write to this model's folder.");
  assert.equal(withoutOsCode("the disk is full (os error 112)"), "the disk is full");
  assert.equal(writeErrorWords("the disk is full (os error 112)"), "the disk is full");
});

test("a refused write adds the Save As line; other errors add nothing", async () => {
  const { saveCopyHint } = await import("../src/library/librarylogic");
  const hint = "Use Save As to make a copy you can edit.";
  assert.equal(saveCopyHint("m.nlogox: Access is denied. (os error 5)", hint), hint);
  assert.equal(saveCopyHint("the disk is full (os error 112)", hint), "");
});
