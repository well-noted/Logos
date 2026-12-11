import { test } from "node:test";
import assert from "node:assert/strict";
import { approvedSources, readYears, withSource, withoutSource } from "../src/settings/opendatalogic";
import { PAGES, SETTINGS, settingOf } from "../src/settings/settingspages";

test("approved sources are the text entries, kept once", () => {
  assert.deepEqual(approvedSources(["cds", 3, "", " "]), ["cds"]);
  assert.deepEqual(approvedSources(undefined), []);
  assert.deepEqual(withSource(["cds"], "cds"), ["cds"]);
  assert.deepEqual(withSource(["cds"], "ncei"), ["cds", "ncei"]);
  assert.deepEqual(withoutSource(["cds", "ncei"], "cds"), ["ncei"]);
});

test("the years read as whole years, in either order, or not at all", () => {
  assert.deepEqual(readYears("1950", "2000"), { from: 1950, to: 2000 });
  assert.deepEqual(readYears("2000", "1950"), { from: 1950, to: 2000 });
  assert.equal(readYears("", "2000"), null);
  assert.equal(readYears("19x0", "2000"), null);
  assert.equal(readYears("1950.5", "2000"), null);
  assert.equal(readYears("1950", "3000"), null);
});

test("Settings has an Open data page, shown only where the build has open data, with rows the search finds", () => {
  const page = PAGES.find((p) => p.id === "opendata");
  assert.ok(page);
  assert.equal(page.feature, "open-data");
  for (const id of ["opendata-keys", "opendata-allowed"]) {
    const s = settingOf(id);
    assert.ok(s, id);
    assert.equal(s.page, "opendata");
  }
  assert.equal(SETTINGS.filter((s) => s.page === "opendata").length, 2);
});
