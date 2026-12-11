// The left side panel's width: its bounds, what is stored and the keys on its edge.
import { test } from "node:test";
import assert from "node:assert/strict";
import { SIDE_DEFAULT, SIDE_MAX, SIDE_MIN, clampSide, sideKey, storedSide } from "../src/shell/panelwidth";

test("the width stays between its bounds and leaves the window room", () => {
  assert.equal(clampSide(100), SIDE_MIN);
  assert.equal(clampSide(5000), SIDE_MAX);
  assert.equal(clampSide(300.4), 300);
  // A narrow window keeps 420 pixels for the rest, but the panel never goes under its minimum.
  assert.equal(clampSide(500, 800), 380);
  assert.equal(clampSide(500, 400), SIDE_MIN);
});

test("a stored width comes back, and nothing or nonsense is the default", () => {
  assert.equal(storedSide("320"), 320);
  assert.equal(storedSide("9999"), SIDE_MAX);
  assert.equal(storedSide(null), SIDE_DEFAULT);
  assert.equal(storedSide("wide"), SIDE_DEFAULT);
  assert.equal(storedSide("0"), SIDE_DEFAULT);
});

test("the arrow keys, Home and End move the edge; other keys don't", () => {
  assert.equal(sideKey("ArrowRight", 236), 256);
  assert.equal(sideKey("ArrowLeft", 236), 216);
  assert.equal(sideKey("ArrowLeft", SIDE_MIN), SIDE_MIN);
  assert.equal(sideKey("Home", 400), SIDE_MIN);
  assert.equal(sideKey("End", 236, 900), 480);
  assert.equal(sideKey("Enter", 236), null);
});
