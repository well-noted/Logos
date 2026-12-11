import { test } from "node:test";
import assert from "node:assert/strict";
import { cardKeyTarget as k, rovingIndex } from "../src/firstrun/cardnav";

test("cards: down and up wrap", () => {
  assert.equal(k("ArrowDown", 0, 3, false), 1);
  assert.equal(k("ArrowDown", 2, 3, false), 0);
  assert.equal(k("ArrowUp", 1, 3, false), 0);
  assert.equal(k("ArrowUp", 0, 3, false), 2);
});

test("cards: left and right follow the reading direction", () => {
  assert.equal(k("ArrowRight", 0, 3, false), 1);
  assert.equal(k("ArrowLeft", 0, 3, false), 2);
  assert.equal(k("ArrowRight", 0, 3, true), 2);
  assert.equal(k("ArrowLeft", 0, 3, true), 1);
  assert.equal(k("ArrowLeft", 2, 3, true), 0);
  assert.equal(k("ArrowDown", 0, 3, true), 1);
});

test("cards: home and end", () => {
  assert.equal(k("Home", 2, 4, false), 0);
  assert.equal(k("End", 0, 4, false), 3);
  assert.equal(k("End", 0, 4, true), 3);
});

test("cards: one card, no cards, bad index", () => {
  for (const key of ["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight", "Home", "End"]) assert.equal(k(key, 0, 1, false), 0);
  for (const n of [0, -1, NaN, 1.5]) assert.equal(k("ArrowDown", 0, n, false), null);
  assert.equal(k("ArrowDown", -1, 3, false), 0);
  assert.equal(k("ArrowUp", -1, 3, false), 2);
  assert.equal(k("ArrowRight", -1, 3, true), 2);
  assert.equal(k("ArrowDown", 7, 3, false), 0);
  assert.equal(k("ArrowDown", 1.5, 3, false), 0);
});

test("cards: other keys are left alone", () => {
  for (const key of ["Tab", " ", "Enter", "a", "PageDown", "", "arrowdown"]) assert.equal(k(key, 1, 3, false), null);
});

test("cards: next then previous returns to the start", () => {
  for (let n = 1; n <= 6; n++) for (let i = 0; i < n; i++) for (const rtl of [false, true]) {
    assert.equal(k("ArrowUp", k("ArrowDown", i, n, rtl)!, n, rtl), i);
    assert.equal(k("ArrowLeft", k("ArrowRight", i, n, rtl)!, n, rtl), i);
  }
});

test("cards: exactly one Tab stop", () => {
  assert.equal(rovingIndex(1, 3), 1);
  assert.equal(rovingIndex(null, 3), 0);
  assert.equal(rovingIndex(undefined, 3), 0);
  assert.equal(rovingIndex(5, 3), 0);
  assert.equal(rovingIndex(-1, 3), 0);
  assert.equal(rovingIndex(0, 0), -1);
});
