// The Publish dialog's choices.
import { test } from "node:test";
import assert from "node:assert/strict";
import { firstChosen, missingText, zenodoPackage } from "../src/export/logic";

test("the newest results of each experiment are chosen at first", () => {
  const past = [
    { experiment: "commons", dir: "results/commons-3" },
    { experiment: "sweep", dir: "results/sweep-1" },
    { experiment: "commons", dir: "results/commons-2" },
  ];
  assert.deepEqual(firstChosen(past), ["results/commons-3", "results/sweep-1"]);
  assert.deepEqual(firstChosen([]), []);
});

test("what is missing is said in words", () => {
  assert.equal(missingText([]), "");
  assert.match(missingText(["license"]), /^Still to choose before publishing: the model's license\. /);
  assert.match(missingText(["license", "authors", "description"]), /the model's license, the authors and a description\./);
});

test("Zenodo gets the RO-Crate when there is one", () => {
  assert.equal(zenodoPackage([{ layout: "comses", dir: "a" }, { layout: "ro-crate", dir: "b" }]), "b");
  assert.equal(zenodoPackage([{ layout: "comses", dir: "a" }]), "a");
  assert.equal(zenodoPackage([]), null);
});
