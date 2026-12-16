// The run strip's seed field: what it accepts, and that setup sends the same `random-seed N` command
// whether the seed was typed or drawn. The app has no DOM test environment, so the parsing is run
// directly and the wiring in state.ts and the strip is checked by its source.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { SEED_MAX, SEED_MIN, drawSeed, parseSeed } from "../src/interface/seedlogic";
import en from "../src/i18n/en.json";

const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8");

test("an empty field means a fresh seed each setup", () => {
  assert.deepEqual(parseSeed(""), { kind: "none" });
  assert.deepEqual(parseSeed("   "), { kind: "none" });
});

test("whole numbers in NetLogo's seed range are seeds", () => {
  assert.deepEqual(parseSeed("42"), { kind: "seed", seed: 42 });
  assert.deepEqual(parseSeed(" -7 "), { kind: "seed", seed: -7 });
  assert.deepEqual(parseSeed("+5"), { kind: "seed", seed: 5 });
  assert.deepEqual(parseSeed("0"), { kind: "seed", seed: 0 });
  assert.deepEqual(parseSeed("-0"), { kind: "seed", seed: 0 });
  assert.deepEqual(parseSeed("2147483647"), { kind: "seed", seed: SEED_MAX });
  assert.deepEqual(parseSeed("-2147483648"), { kind: "seed", seed: SEED_MIN });
});

test("anything else says what is wrong", () => {
  for (const bad of ["abc", "1.5", "1e3", "4 2", "--3", "0x10", "٣"]) {
    assert.deepEqual(parseSeed(bad), { kind: "invalid", problem: "seed.not_a_whole_number" }, bad);
  }
  for (const big of ["2147483648", "-2147483649", "99999999999999999999"]) {
    assert.deepEqual(parseSeed(big), { kind: "invalid", problem: "seed.out_of_range" }, big);
  }
});

test("every problem and label has English text", () => {
  for (const k of ["seed.label", "seed.placeholder", "seed.tip", "seed.not_a_whole_number", "seed.out_of_range"] as const) {
    assert.ok(en[k] && en[k].length > 0, k);
  }
});

test("the drawn seed stays in the range, at both ends of the random draw", () => {
  assert.equal(drawSeed(() => 0), SEED_MIN);
  assert.equal(drawSeed(() => 0.9999999999999999), SEED_MAX);
  assert.equal(drawSeed(() => 0.5), 0);
});

test("setup sends one random-seed command either way, and records the same seed where it did before", () => {
  const state = read("state.ts");
  assert.match(state, /seed = typed\.kind === "seed" \? typed\.seed : drawSeed\(\);\s*await ipc\.command\(m\.id, `random-seed \$\{seed\}`, "observer"\);\s*runSeed\.value = seed;/);
  // A seed that does not parse stops the press instead of setting up with another one.
  assert.match(state, /typed\.kind === "invalid"\) \{.*return;/);
  // The field is not stored with the settings.
  assert.doesNotMatch(state, /saveSettings\([^)]*seedField/);
  assert.match(read("interface/tab.tsx"), /<SeedField \/>/);
});
