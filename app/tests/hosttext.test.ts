// Host text (app/src/hosttext.ts): English from the capability layer is shown translated when the
// catalog has its exact English, and as the host sent it otherwise.
import { test } from "node:test";
import assert from "node:assert/strict";
import en from "../src/i18n/en.json";
import { registerCatalog, setLanguageChoice } from "../src/i18n";
import { analysisText, ewsText, summaryText } from "../src/hosttext";

const EN = en as Record<string, string>;

test("host English is looked up by its text, and unknown text passes through", async () => {
  const title = EN["analysiscat.line_over_ticks.title"];
  const apply = EN["capsummary.fire_spread.apply"];
  const label = EN["ews.ar1.label"];
  assert.ok(title && apply && label);
  registerCatalog("de", {
    "analysiscat.line_over_ticks.title": "Kennzahlen über die Zeit",
    "capsummary.fire_spread.apply": "Die Feuerausbreitungs-Bibliothek hinzufügen",
    "ews.ar1.label": "Lag-1-Autokorrelation",
  });
  await setLanguageChoice("de");
  assert.equal(analysisText(title), "Kennzahlen über die Zeit");
  assert.equal(summaryText(apply), "Die Feuerausbreitungs-Bibliothek hinzufügen");
  assert.equal(ewsText("ar1", "label", label), "Lag-1-Autokorrelation");
  // An extension's analysis, a summary built from parameters, a changed host string: as sent.
  assert.equal(analysisText("My extension's analysis"), "My extension's analysis");
  assert.equal(summaryText("Set slider density to 40"), "Set slider density to 40");
  assert.equal(ewsText("ar1", "label", "Something else"), "Something else");
  await setLanguageChoice("en");
  assert.equal(analysisText(title), title);
});
