import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { anchorsOf, parseTour } from "../src/walkthrough/tours";

// The "Make your own map legend" walkthrough ships beside the S'edav Va'aki model; it is not one of Logos's four built-in tours.
const FILE = "../examples/sedav-vaaki-world/make-your-own-map-legend.lgw";

function sources(dir: string): string {
  return readdirSync(dir, { withFileTypes: true })
    .map((e) => (e.isDirectory() ? sources(join(dir, e.name)) : /\.tsx?$/.test(e.name) ? readFileSync(join(dir, e.name), "utf8") : ""))
    .join("\n");
}

test("the map-legend walkthrough reads without a problem and has its steps", { skip: !existsSync(FILE) }, () => {
  const { tour, problems } = parseTour(readFileSync(FILE, "utf8"));
  assert.deepEqual(problems, []);
  assert.ok(tour);
  assert.equal(tour!.title, "Make your own map legend");
  assert.ok(tour!.steps.length >= 6);
  assert.ok(tour!.steps.some((s) => /Legend and labels/.test(JSON.stringify(s))));
});

test("the map-legend walkthrough points only at controls the app has", { skip: !existsSync(FILE) }, () => {
  const { tour } = parseTour(readFileSync(FILE, "utf8"));
  const code = sources("src");
  const anchors = anchorsOf(tour!);
  assert.ok(anchors.includes("landscape.legend") && anchors.includes("landscape.panel-colors") && anchors.includes("landscape.savebar"));
  for (const a of anchors) assert.ok(code.includes(`data-tour="${a}"`), `${a} is a data-tour anchor in the app`);
});

// The Dust Bowl walkthrough ships beside the Morton County model, and is not a built-in tour either.
const DUST = "../examples/dustbowl-real-place/dust-bowl-in-3d.lgw";

test("the Dust Bowl walkthrough reads without a problem and has its steps", { skip: !existsSync(DUST) }, () => {
  const { tour, problems } = parseTour(readFileSync(DUST, "utf8"));
  assert.deepEqual(problems, []);
  assert.ok(tour);
  assert.equal(tour!.title, "The Dust Bowl on a real county");
  assert.ok(tour!.steps.length >= 6);
});

test("the Dust Bowl walkthrough points only at controls the app has, and at widgets the model has", { skip: !existsSync(DUST) }, () => {
  const { tour } = parseTour(readFileSync(DUST, "utf8"));
  const code = sources("src");
  const model = readFileSync("../examples/dustbowl-real-place/Dust-Bowl-real-place-native.nlogox", "utf8");
  for (const a of anchorsOf(tour!)) {
    if (a.startsWith("widget:")) {
      // A widget by the name it shows: a button or a switch of the model.
      const name = a.slice("widget:".length);
      assert.ok(model.includes(`variable="${name}"`) || model.includes(`display="${name}"`) || model.includes(`>${name}</`) || name === "setup", `${a} is a widget of the model`);
    } else assert.ok(code.includes(`data-tour="${a}"`), `${a} is a data-tour anchor in the app`);
  }
});
