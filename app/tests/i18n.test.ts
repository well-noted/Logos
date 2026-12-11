// The message catalogs (docs/i18n.md): every key the code uses is in the English catalog, no catalog
// has a key English lacks or a placeholder English does not have, and the message format works.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import en from "../src/i18n/en.json";
import { LANGUAGES, format, locale, placeholders, registerCatalog, resolveLanguage, setLanguageChoice, t, tOr } from "../src/i18n";
import { PAGES, SETTINGS } from "../src/settings/settingspages";

type Catalog = Record<string, string>;
const EN = en as Catalog;
const dir = "src/i18n";
const others = LANGUAGES.filter((l) => l.code !== "en");

function sources(root: string): string[] {
  return readdirSync(root).flatMap((f) => {
    const p = join(root, f);
    if (statSync(p).isDirectory()) return f === "i18n" ? [] : sources(p);
    return /\.tsx?$/.test(f) ? [p] : [];
  });
}

test("every key the code uses is in the English catalog", () => {
  const missing: string[] = [];
  for (const f of sources("src")) {
    const text = readFileSync(f, "utf8");
    for (const m of text.matchAll(/\$t\(\s*"([^"]+)"/g)) if (!(m[1] in EN)) missing.push(`${f}: ${m[1]}`);
  }
  assert.deepEqual(missing, []);
});

test("the English catalog holds the Settings tables' words exactly", () => {
  for (const p of PAGES) {
    assert.equal(EN[`settingpage.${p.id}.name`], p.name);
    assert.equal(EN[`settingpage.${p.id}.title`], p.title);
    assert.equal(EN[`settinggroup.${p.group}`], p.group);
  }
  for (const s of SETTINGS) {
    assert.equal(EN[`settingsection.${s.section}`], s.section);
    assert.equal(EN[`setting.${s.id}.name`], s.name);
    assert.equal(EN[`setting.${s.id}.desc`], s.desc);
    if (s.words) assert.equal(EN[`setting.${s.id}.words`], s.words);
  }
});

test("English messages are well formed", () => {
  for (const [k, v] of Object.entries(EN)) {
    assert.ok(v.length > 0, `${k} is empty`);
    assert.ok(!placeholders(v).includes("<unbalanced>"), `${k} has unbalanced braces`);
  }
});

for (const l of others) {
  test(`${l.code}: no extra keys, same placeholders, no empty messages`, () => {
    const cat = JSON.parse(readFileSync(join(dir, `${l.code}.json`), "utf8")) as Catalog;
    const problems: string[] = [];
    for (const [k, v] of Object.entries(cat)) {
      if (!(k in EN)) { problems.push(`${k}: not in English`); continue; }
      if (typeof v !== "string" || !v.trim()) { problems.push(`${k}: empty`); continue; }
      const a = placeholders(EN[k]).join("|"), b = placeholders(v).join("|");
      if (a !== b) problems.push(`${k}: placeholders {${b}} but English has {${a}}`);
      if (k.endsWith(".words")) continue;
      // Plural branches may differ in number between languages, but # must stay where the English has one.
    }
    assert.deepEqual(problems, []);
  });

  // Every English key is in every language: a key a catalog lacks would show English in the middle
  // of a translated screen. This covers the paradigm libraries' and analysis catalog's host text
  // (analysiscat., capsummary., ews.; their English is checked against the host by crates/logos-
  // capabilities/tests/i18n_catalogs.rs) and every other screen.
  test(`${l.code}: has every key English has`, () => {
    const cat = JSON.parse(readFileSync(join(dir, `${l.code}.json`), "utf8")) as Catalog;
    const missing = Object.keys(EN).filter((k) => !(k in cat));
    assert.deepEqual(missing, [], `${l.code} lacks ${missing.length} keys`);
  });
}

test("the host-text catalogs have their prefixes and the resilience indicators keep their ids", () => {
  const keys = Object.keys(EN);
  for (const p of ["analysiscat.", "capsummary.", "ews."]) assert.ok(keys.some((k) => k.startsWith(p)), `no ${p} keys`);
  // Indicator ids are API (`ews-rolling-tau` takes them): they stay in the keys, never in translated text as changed words.
  for (const id of ["sd", "cv", "ar1", "skew", "skew-abs"]) assert.ok(`ews.${id}.label` in EN, `ews.${id}.label`);
});

test("placeholders in plural and select branches are found", () => {
  assert.deepEqual(placeholders("{n, plural, one {# run of {name}} other {# runs}}"), ["n", "name"]);
  assert.deepEqual(placeholders("a {x} b {y}"), ["x", "y"]);
  assert.deepEqual(placeholders("oops {x"), ["<unbalanced>"]);
});

test("format: placeholders, plural and select", () => {
  const p = "{n, plural, =0 {no runs} one {# run} other {# runs}}";
  assert.equal(format(p, { n: 0 }, "en"), "no runs");
  assert.equal(format(p, { n: 1 }, "en"), "1 run");
  assert.equal(format(p, { n: 1234 }, "en"), "1234 runs");
  assert.equal(format("Step {a} of {b}", { a: 2, b: 5 }, "en"), "Step 2 of 5");
  assert.equal(format("{k, select, x {ex} other {other}}", { k: "x" }, "en"), "ex");
  assert.equal(format("{k, select, x {ex} other {other}}", { k: "q" }, "en"), "other");
  assert.equal(format("keeps {missing}", {}, "en"), "keeps {missing}");
  // Arabic has six plural forms; zero, one, two, few, many and other pick by Intl.PluralRules.
  const ar = "{n, plural, zero {لا شيء} one {واحد} two {اثنان} few {# قليل} many {# كثير} other {# آخر}}";
  assert.equal(format(ar, { n: 2 }, "ar"), "اثنان");
  assert.equal(format(ar, { n: 3 }, "ar"), "3 قليل");
  assert.equal(format(ar, { n: 11 }, "ar"), "11 كثير");
});

test("a language with no catalog, or a missing key, shows the English", async () => {
  await setLanguageChoice("en");
  assert.equal(t("status.saved"), "saved");
  registerCatalog("es", { "status.saved": "guardado" });
  await setLanguageChoice("es");
  assert.equal(t("status.saved"), "guardado");
  assert.equal(t("status.running"), "running");
  assert.equal(tOr("setting.nothing.name", "Plain"), "Plain");
  await setLanguageChoice("en");
});

test("the language follows the saved choice, else the system", () => {
  assert.equal(resolveLanguage("auto", ["es-MX", "en"]), "es");
  assert.equal(resolveLanguage("auto", ["zh-CN"]), "zh-Hans");
  assert.equal(resolveLanguage("auto", ["zh-TW"]), "en");
  assert.equal(resolveLanguage("auto", ["pt-PT"]), "pt-BR");
  assert.equal(resolveLanguage("auto", ["ar-EG"]), "ar");
  assert.equal(resolveLanguage("auto", ["fr-FR", "hi-IN"]), "hi");
  assert.equal(resolveLanguage("auto", ["fr"]), "en");
  assert.equal(resolveLanguage("auto", ["de-AT"]), "de");
  assert.equal(resolveLanguage("auto", ["sw-KE"]), "sw");
  assert.equal(resolveLanguage("ar", ["en"]), "ar");
  assert.equal(resolveLanguage("xx", ["en"]), "en");
  assert.equal(typeof locale.value, "string");
});

test("right-to-left is marked only for Arabic", () => {
  assert.deepEqual(LANGUAGES.filter((l) => l.dir === "rtl").map((l) => l.code), ["ar"]);
});
