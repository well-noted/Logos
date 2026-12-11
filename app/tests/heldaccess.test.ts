// The prompt for data access logos.toml asks for outside the app.
import { test } from "node:test";
import assert from "node:assert/strict";
import { type Held, grantWaits, heldMeanwhile, heldQuestion } from "../src/assistant/heldaccess";

const arrived: Held = {
  grants: [{ path: "data", subfolders: true, why: "new" }, { path: "C:/Users", subfolders: true, why: "new" }],
  interpreter: "C:/tools/python.exe", localOnlyOff: false, hardLinksOn: false, exclusionsRemoved: [], first: true,
};

test("a project that arrives with grants and an interpreter asks about both", () => {
  assert.equal(heldQuestion(arrived),
    "This project's logos.toml grants data, C:/Users and names the Python interpreter C:/tools/python.exe (not confirmed on this computer) — allow?");
  assert.match(heldMeanwhile(arrived), /can read none of it, and Logos won't start that interpreter/);
});

test("a change made outside the app says so, and names each wider setting", () => {
  const changed: Held = {
    grants: [{ path: ".", subfolders: true, why: "subfolders" }], interpreter: null,
    localOnlyOff: true, hardLinksOn: false, exclusionsRemoved: ["*.bak"], first: false,
  };
  assert.equal(heldQuestion(changed),
    "This project's logos.toml grants this model's folder with its subfolders, lets data go to cloud providers and no longer excludes *.bak (changed outside Logos) — allow?");
  assert.equal(heldMeanwhile(changed), "Until you allow it, only what you set in Logos applies.");
  assert.equal(grantWaits(changed, "."), "its subfolders wait for you");
  assert.equal(grantWaits(changed, "data"), null);
});

test("allowing hard links is asked about (security review R-4)", () => {
  const links: Held = { ...arrived, grants: [], interpreter: null, hardLinksOn: true, first: false };
  assert.equal(heldQuestion(links),
    "This project's logos.toml allows files with other names on disk (hard links) (changed outside Logos) — allow?");
});

test("many grants are counted, and a moved one is explained", () => {
  const many: Held = {
    grants: ["a", "b", "c", "d"].map((path) => ({ path, subfolders: false, why: "new" as const })),
    interpreter: null, localOnlyOff: false, hardLinksOn: false, exclusionsRemoved: [], first: false,
  };
  assert.match(heldQuestion(many), /grants 4 locations \(changed outside Logos\)/);
  const moved: Held = { ...many, grants: [{ path: "data", subfolders: false, why: "moved" }] };
  assert.match(grantWaits(moved, "data") ?? "", /leads somewhere else now/);
  assert.equal(grantWaits(null, "data"), null);
});
