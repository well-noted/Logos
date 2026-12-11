// The data-step view setting: the default, the one-time chooser's rule, and that a choice is written to
// settings.json through the ordinary settings mechanism and read back.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  PLACE_VIEW_DEFAULT, chooserAnswer, chooserDue, isPlaceView, placeViewChosen, placeViewOf, placeViewPatch,
} from "../src/datastep/placeviewlogic";
import { S } from "../src/datastep/strings";
import { PAGES, SETTINGS, pagesOn, resolveTarget, searchSettings } from "../src/settings/settingspages";

test("By era is the default for everyone, and a stray value counts as unset", () => {
  assert.equal(PLACE_VIEW_DEFAULT, "eras");
  assert.equal(placeViewOf({}), "eras");
  assert.equal(placeViewChosen({}), false);
  assert.equal(placeViewOf({ placeDataView: "sources" }), "sources");
  assert.equal(placeViewOf({ placeDataView: "eras" }), "eras");
  for (const bad of ["era", "source", "", null, 3, undefined]) {
    assert.equal(isPlaceView(bad), false);
    assert.equal(placeViewOf({ placeDataView: bad }), "eras");
    assert.equal(placeViewChosen({ placeDataView: bad }), false);
  }
});

test("the one-time chooser is due until a choice is recorded, and every answer records one", () => {
  const unset = {};
  assert.equal(chooserDue(unset), true);
  // Each button on the chooser writes a value, so the chooser is not due again.
  for (const a of ["era", "source", "not-now"] as const) {
    const after = { ...unset, ...placeViewPatch(chooserAnswer(a)) };
    assert.equal(chooserDue(after), false, a);
  }
  // Use By era and Not now both record By era; Not now keeps the default.
  assert.equal(chooserAnswer("era"), "eras");
  assert.equal(chooserAnswer("not-now"), "eras");
  assert.equal(chooserAnswer("source"), "sources");
  // A user who finished setup now has a value written at Finish, so never sees it.
  assert.equal(chooserDue({ walkthrough: 3, placeDataView: "eras" }), false);
  // A user who finished setup before the setting existed has none, so sees it once.
  assert.equal(chooserDue({ walkthrough: 3 }), true);
});

test("a choice is written to settings.json through saveSettings and read back", async () => {
  const written: Record<string, unknown>[] = [];
  (globalThis as any).window = (globalThis as any).window ?? globalThis;
  // Just enough of a page for applyTheme, which saveSettings calls.
  const g = globalThis as any;
  g.document = g.document ?? { documentElement: { style: { setProperty() {}, removeProperty() {} }, dataset: {} }, head: { append() {} }, createElement: () => ({ style: {}, dataset: {} }), getElementById: () => null };
  g.matchMedia = g.matchMedia ?? (() => ({ matches: false, addEventListener() {} }));
  (globalThis as any).__TAURI_INTERNALS__ = {
    invoke: async (cmd: string, args: any) => { if (cmd === "settings_set") written.push(structuredClone(args.settings)); return null; },
    transformCallback: () => 1,
  };
  const { settings } = await import("../src/state");
  const { usePlaceDataView } = await import("../src/datastep/placeview");
  settings.value = { recent: [], theme: "", fontSize: 0, codeFontSize: 0, walkthrough: 3 };
  let h = usePlaceDataView();
  assert.deepEqual([h.view, h.chosen, h.chooserDue], ["eras", false, true]);
  await h.answerChooser("not-now");
  assert.equal(written.at(-1)?.placeDataView, "eras");
  h = usePlaceDataView();
  assert.deepEqual([h.view, h.chosen, h.chooserDue], ["eras", true, false]);
  await h.setView("sources");
  assert.equal(written.at(-1)?.placeDataView, "sources");
  // What the host stores comes back as the same choice on the next start.
  settings.value = { ...written.at(-1)! } as typeof settings.value;
  h = usePlaceDataView();
  assert.deepEqual([h.view, h.chosen, h.chooserDue], ["sources", true, false]);
  // The rest of the settings are kept.
  assert.equal(written.at(-1)?.walkthrough, 3);
});

test("the strings are the D1 strings, in plain American words with no stray codes", () => {
  assert.equal(S["view.era.name"], "By era");
  assert.equal(S["view.source.name"], "By source");
  assert.equal(S["chooser.not_now"], "Not now");
  for (const [k, v] of Object.entries(S)) {
    assert.ok(v.length > 0, k);
    assert.doesNotMatch(v, /paradigm/i, k);
  }
});

test("Real places is a Settings page only in a build with model-new-from-place", () => {
  const page = PAGES.find((p) => p.id === "places")!;
  assert.equal(page.name, "Real places");
  assert.equal(page.group, "Logos");
  // After Running models.
  const ids = PAGES.map((p) => p.id);
  assert.equal(ids[ids.indexOf("running") + 1], "places");
  assert.ok(SETTINGS.some((s) => s.id === "place-data-view" && s.page === "places"));
  assert.ok(!pagesOn([]).some((p) => p.id === "places"));
  assert.ok(pagesOn(["model-new-from-place"]).some((p) => p.id === "places"));
  // Search finds the row by its words, but not in a build without the feature.
  assert.equal(searchSettings("slider", ["model-new-from-place"])[0].id, "place-data-view");
  assert.equal(searchSettings("checklist", ["model-new-from-place"])[0].id, "place-data-view");
  assert.ok(!searchSettings("checklist", []).some((s) => s.id === "place-data-view"));
  assert.deepEqual(resolveTarget("place-data-view", null), { page: "places", setting: "place-data-view" });
});
