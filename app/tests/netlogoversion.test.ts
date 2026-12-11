// The start screen's message for a NetLogo other than 7.0.4.
import { test } from "node:test";
import assert from "node:assert/strict";
import { NETLOGO_VERSION, installAdviceText, installNote, notFoundText } from "../src/engine/netlogoversion";

test("Logos needs NetLogo 7.0.4, and only that version", () => {
  assert.equal(NETLOGO_VERSION, "7.0.4");
});

test("an install of another version is marked, the right one is not", () => {
  assert.equal(installNote("7.0.4"), "");
  assert.equal(installNote("7.0.3"), "(Logos needs 7.0.4)");
  assert.equal(installNote("6.4.0"), "(Logos needs 7.0.4)");
  assert.equal(installNote("7.0.40"), "(Logos needs 7.0.4)");
});

test("with only other versions installed, the message says so and names 7.0.4", () => {
  const text = notFoundText(2);
  assert.match(text, /needs NetLogo 7\.0\.4 installed/);
  assert.match(text, /The installs found are other versions\./);
  assert.doesNotMatch(text, /None was found/);
  assert.match(installAdviceText(), /Install NetLogo 7\.0\.4 from NetLogo's download page/);
});

test("with no NetLogo at all, the message says none was found", () => {
  const text = notFoundText(0);
  assert.match(text, /None was found in the usual places\./);
  assert.doesNotMatch(text, /other versions/);
});
