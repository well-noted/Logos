// Placing a widget ends with a click outside the interface, and says so.
import { test } from "node:test";
import assert from "node:assert/strict";
import { endsPlacing, isPlacingToast } from "../src/interface/placing";

test("a click inside the interface places the widget; one outside ends the placing", () => {
  const inside = { closest: (s: string) => (s === ".interface" ? {} : null) };
  const outside = { closest: () => null };
  assert.equal(endsPlacing(inside), false);
  assert.equal(endsPlacing(outside), true);
  assert.equal(endsPlacing(null), true);
});

test("the placing message is the one taken away when placing ends", () => {
  assert.equal(isPlacingToast("Click where the plot goes. Esc cancels."), true);
  assert.equal(isPlacingToast("Plots changed: click Apply."), false);
  assert.equal(isPlacingToast(null), false);
});

test("the placing message says Enter puts the widget in a free place", () => {
  assert.equal(isPlacingToast("Click where the button goes. Enter puts it in a free place. Esc cancels."), true);
});
