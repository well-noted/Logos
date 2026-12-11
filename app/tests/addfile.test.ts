// "Add my own file": the form's rules, the check card's words, the refusal wording, the shapes sent to the host.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  ATTEST_LABEL, KINDS, LARGE_BYTES, MAX_BYTES, NOT_ATTESTED, OTHER_UNITS, addedToast, baseName, cardLines, defaultUnits, errorWords, extOf, extensionRefusal, fixableByForm, freeName,
  goesInto, groupsFor, initialForm, isAttestRefusal, layerNameFrom, nameProblem, pendingEntry, pendingSummary, refusalLog, refusalView, sizeWords, unitsValue,
  validate, variableProblem, variableSuggestion, whatIs, withKind, type AddForm, type FileCheck,
} from "../src/datastep/addfilelogic";
import { normalizeCheck } from "../src/datastep/addfilehost";
import { DUSTBOWL_WORLD, FETCHED_WORLD } from "../dev/app-harness/datastep-fixtures";

const MB = 1024 * 1024;
const check = (over: Partial<FileCheck> = {}): FileCheck => ({
  format: "geotiff", bytes: 6.8 * MB, sha256: "ab", crs: "WGS 84 / UTM zone 12N", cells: [412, 380], cellM: 30, coverage: 1, min: 312, max: 447,
  suggestedName: "terraces-1912", suggestedKind: "relief", refusals: [], warnings: [], notes: [], ...over,
});
const filled = (over: Partial<AddForm> = {}): AddForm => ({
  ...initialForm(check(), { world: FETCHED_WORLD }), eraFrom: "1912", basis: "observed", source: "Smith, J. (2019). Field survey.", attested: true, ...over,
});

test("file names: extension, base name, layer name from a name", () => {
  assert.equal(baseName("C:\\maps\\Terraces 1912.TIF"), "Terraces 1912.TIF");
  assert.equal(baseName("/home/me/a.asc"), "a.asc");
  assert.equal(extOf("C:\\maps\\Terraces 1912.TIF"), ".tif");
  assert.equal(extOf("README"), "");
  assert.equal(layerNameFrom("C:/maps/Terraces 1912 (final).tif"), "terraces-1912-final");
  assert.equal(freeName("relief", ["relief", "relief-2"]), "relief-3");
  assert.equal(freeName("", []), "my-layer");
});

test("a layer name is letters, digits and dashes and not one the model has (R-18)", () => {
  assert.equal(nameProblem("terraces-1912", ["elevation"]), null);
  assert.match(nameProblem("", [])!, /Give the layer a name/);
  assert.match(nameProblem("Terraces 1912", [])!, /Try "terraces-1912"/);
  assert.equal(nameProblem("elevation", ["elevation"]), "This model already has a layer named \"elevation\". Choose another name.");
});

test("a variable must be a NetLogo name (R-19), with a suggestion", () => {
  assert.equal(variableProblem("elevation"), null);
  assert.equal(variableProblem("soil-depth-cm"), null);
  assert.equal(variableProblem("canal?"), null);
  assert.equal(variableProblem("1912 height"), "\"1912 height\" can't be a NetLogo variable: it can't start with a digit or hold spaces. Try \"v-1912-height\".");
  assert.match(variableProblem("")!, /Say which variable/);
  assert.equal(variableSuggestion("Land Cover"), "land-cover");
});

test("sizes in words", () => {
  assert.equal(sizeWords(900), "900 bytes");
  assert.equal(sizeWords(1.2 * 1024), "1.2 KB");
  assert.equal(sizeWords(6.8 * MB), "6.8 MB");
  assert.equal(sizeWords(120 * MB), "120 MB");
});

test("the first form: name from the file, kind and group from the kind, nothing chosen for the basis, box unticked", () => {
  const f = initialForm(check(), { world: FETCHED_WORLD });
  assert.deepEqual([f.name, f.kind, f.group, f.variable, f.units, f.basis, f.attested, f.site], ["terraces-1912", "relief", "land", "elevation", "m", "", false, ""]);
  // a name the model has gets a number
  assert.equal(initialForm(check({ suggestedName: "elevation" }), { world: FETCHED_WORLD }).name, "elevation-2");
  // a table is a series, whatever was asked
  const t = initialForm(check({ format: "csv", suggestedKind: "series", suggestedName: "rain-1981" }), { world: FETCHED_WORLD, kind: "relief" });
  assert.deepEqual([t.kind, t.group, t.variable, t.units], ["series", "weather", "rain", "mm"]);
  // "Add my data…" on a layer card preselects its kind
  assert.equal(initialForm(check(), { world: FETCHED_WORLD, kind: "soils" }).kind, "soils");
  assert.equal(initialForm(check(), { world: FETCHED_WORLD, kind: "nonsense" }).kind, "relief");
});

test("groups: the model's own, plus the kind's, plus the usual ones for a model with none", () => {
  assert.deepEqual(groupsFor(DUSTBOWL_WORLD, "relief"), ["land", "records", "soils", "weather"]);
  assert.deepEqual(groupsFor(DUSTBOWL_WORLD, "hydrology"), ["land", "records", "soils", "weather", "water"]);
  assert.deepEqual(groupsFor(null, "relief"), ["land", "water", "cover", "built", "weather", "records"]);
});

test("changing the kind moves the group, variable and units along unless the user typed their own", () => {
  const f = initialForm(check(), { world: FETCHED_WORLD });
  const v = withKind(f, "vegetation", FETCHED_WORLD);
  assert.deepEqual([v.group, v.variable, v.units], ["cover", "landcover", "classes"]);
  const typed = withKind({ ...f, variable: "height", touched: { variable: true } }, "soils", FETCHED_WORLD);
  assert.equal(typed.variable, "height");
  assert.equal(typed.group, "land");
  assert.equal(defaultUnits("series"), "mm");
  assert.equal(defaultUnits("soils"), "");
});

test("units are what the host is told: codes for the menus, text for the rest, null for nothing", () => {
  assert.equal(unitsValue(filled()), "m");
  assert.equal(unitsValue(filled({ units: "ft" })), "ft");
  assert.equal(unitsValue(filled({ kind: "soils", units: "", unitsText: " percent " })), "percent");
  assert.equal(unitsValue(filled({ kind: "soils", units: "", unitsText: "" })), null);
  assert.equal(unitsValue(filled({ kind: "series", units: OTHER_UNITS, unitsText: "degrees C" })), "degrees C");
});

test("Add stays off until the file passed, the fields are filled and the box is ticked, and the hint says the next step", () => {
  const w = FETCHED_WORLD;
  assert.equal(validate(filled(), null, { world: w }).hint, "Choose a file to start.");
  assert.equal(validate(filled(), check({ refusals: [{ id: "R-4", text: "x" }] }), { world: w }).hint, "The file didn't pass its checks.");
  assert.equal(validate(filled({ basis: "" }), check(), { world: w }).hint, "Choose how the data were made.");
  assert.equal(validate(filled({ source: "  " }), check(), { world: w }).hint, "Say where it came from.");
  const unticked = validate(filled({ attested: false }), check(), { world: w });
  assert.equal(unticked.canAdd, false);
  assert.equal(unticked.hint, `Tick "${ATTEST_LABEL}" to add it.`);
  assert.equal(unticked.problems.attested, `Tick "${ATTEST_LABEL}" to add it.`);
  assert.equal(validate(filled(), check(), { world: w, busy: true }).hint, "Checking the file…");
  const v = validate(filled(), check(), { world: w });
  assert.equal(v.canAdd, true);
  assert.equal(v.hint, null);
});

test("the layer sent to the host (NewLayer): every field, the stored answers, units and years", () => {
  const v = validate(filled({ license: "CC BY 4.0", site: "no", units: "ft" }), check(), { world: FETCHED_WORLD });
  assert.deepEqual(v.layer, {
    name: "terraces-1912", kind: "relief", group: "land", era: 1912, eraTo: null, basis: "observed", variable: "elevation", units: "ft",
    source: "Smith, J. (2019). Field survey.", license: "CC BY 4.0", attested: true, siteAnswer: "no",
  });
  // no license typed, or "I don't know": not recorded (null); the site question left alone: null
  assert.equal(validate(filled(), check(), { world: FETCHED_WORLD }).layer!.license, null);
  assert.equal(validate(filled({ license: "I don't know" }), check(), { world: FETCHED_WORLD }).layer!.license, null);
  assert.equal(validate(filled(), check(), { world: FETCHED_WORLD }).layer!.siteAnswer, null);
  // the basis chip "Stand-in" is sent as the host's word
  assert.equal(validate(filled({ basis: "stand-in" }), check(), { world: FETCHED_WORLD }).layer!.basis, "stand-in");
});

test("years: a year, a range, 'Not sure', BP and BC; a bad one is said in words; a table reads its own years", () => {
  const w = FETCHED_WORLD;
  assert.equal(validate(filled({ eraFrom: "AD 1100" }), check(), { world: w }).layer!.era, 1100);
  assert.equal(validate(filled({ eraFrom: "850 BP" }), check(), { world: w }).layer!.era, 1100);
  assert.equal(validate(filled({ eraFrom: "500 BC" }), check(), { world: w }).layer!.era, -499);
  const range = validate(filled({ eraMode: "range", eraFrom: "1912", eraTo: "1920" }), check(), { world: w }).layer!;
  assert.deepEqual([range.era, range.eraTo], [1912, 1920]);
  assert.match(validate(filled({ eraMode: "range", eraFrom: "1920", eraTo: "1912" }), check(), { world: w }).hint!, /first year must come before the last/);
  assert.match(validate(filled({ eraFrom: "last spring" }), check(), { world: w }).hint!, /isn't a year Logos can read/);
  assert.match(validate(filled({ eraFrom: "" }), check(), { world: w }).hint!, /Type a year/);
  const unsure = validate(filled({ eraMode: "unsure", eraFrom: "" }), check(), { world: w }).layer!;
  assert.deepEqual([unsure.era, unsure.eraTo], [null, null]);
  const series = validate(filled({ kind: "series", units: "mm", variable: "rain", eraFrom: "" }), check({ format: "csv" }), { world: w }).layer!;
  assert.deepEqual([series.era, series.eraTo, series.units], [null, null, "mm"]);
});

test("a new group is named in letters, digits and dashes", () => {
  const w = FETCHED_WORLD;
  assert.equal(validate(filled({ group: "__new", newGroup: "Old Canals" }), check(), { world: w }).layer!.group, "old-canals");
  assert.match(validate(filled({ group: "__new", newGroup: "" }), check(), { world: w }).hint!, /Name the new group/);
});

test("a name the model already has refuses (R-18)", () => {
  assert.match(validate(filled({ name: "rain" }), check(), { world: FETCHED_WORLD }).hint!, /already has a layer named "rain"/);
});

test("a file of 50 MB or more asks 'Add it anyway?' first (S21); one over 250 MB is refused by the host's R-20", () => {
  const big = check({ bytes: 120 * MB });
  assert.equal(validate(filled(), big, { world: FETCHED_WORLD }).hint, "This file is large. Choose Add anyway above first.");
  assert.equal(validate(filled({ largeOk: true }), big, { world: FETCHED_WORLD }).canAdd, true);
  const lines = cardLines(big, { fileName: "state-dem.tif" });
  assert.equal(lines.large, "This file is 120 MB. Adding it copies it into your model's folder, which uses that much space. Add it anyway?");
  assert.equal(cardLines(check({ bytes: 120 * MB, refusals: [{ id: "R-6", text: "x" }] }), { fileName: "a.tif" }).large, null);
  assert.equal(cardLines(check({ bytes: LARGE_BYTES - 1 }), { fileName: "a.tif" }).large, null);
  assert.equal(cardLines(check({ bytes: MAX_BYTES + 1 }), { fileName: "a.tif" }).large, null);
});

test("what the card says a file is", () => {
  assert.equal(whatIs(check()), "A GeoTIFF grid, 412 × 380 cells of 30 m, WGS 84 / UTM zone 12N");
  assert.equal(whatIs(check({ format: "asc", cellM: null, crs: null })), "A grid, 412 × 380 cells");
  assert.equal(whatIs(check({ format: "csv", rows: 45, from: 1981, to: 2025, min: 101, max: 388 })), "A year-value table, 45 rows, 1981 to 2025, values 101 to 388");
});

test("the card's lines for a good grid: it opens, covers the world, heights with units, then the host's notes and warnings", () => {
  const c = check({ notes: [{ id: "N-1", text: "Logos uses the file's first band." }], warnings: [{ id: "R-9", text: "It covers 62% of the world." }], coverage: 0.62 });
  const r = cardLines(c, { fileName: "t.tif", units: "ft", kind: "relief" });
  assert.deepEqual(r.lines.map((l) => [l.tone, l.text]), [
    ["ok", "It opens"], ["ok", "Heights 312 to 447 ft"], ["warn", "It covers 62% of the world."], ["note", "Logos uses the file's first band."],
  ]);
  assert.equal(cardLines(check(), { fileName: "t.tif", kind: "relief" }).lines[1].text, "Covers all of the world");
  assert.equal(cardLines(check({ format: "csv", wholeNumbers: false, dateForm: "year" }), { fileName: "t.csv" }).lines.map((l) => l.text).join("|"), "It opens|Columns: date, value|Dates are years, each once");
});

test("S19: no coordinate system says D4's words, with the way out for the file's kind", () => {
  const c = check({ refusals: [{ id: "R-4", text: "host words" }] });
  const v = refusalView(c.refusals[0], c, { fileName: "terraces-1912.asc" });
  assert.equal(v.title, "This file does not say where it is.");
  assert.equal(v.body, "It has no coordinate system, so Logos can't place it. Put a .prj file next to it, or choose one.");
  assert.equal(v.action, "prj");
  // a .prj chosen that the host did not take: say what to do
  assert.match(refusalView(c.refusals[0], c, { fileName: "t.asc", prjChosen: true }).body, /copy it next to the grid with the same name/);
  const g = refusalView({ id: "R-5", text: "x" }, c, { fileName: "t.tif" });
  assert.match(g.body, /Save it again with its coordinate system \(in QGIS: Export › Save As, with a CRS\)/);
  assert.equal(g.action, "another");
});

test("S20: no overlap says how far, in D4's words, rounded to 10 km", () => {
  const c = check({ distanceKm: 143, direction: "north-east", refusals: [{ id: "R-8", text: "host words" }] });
  const v = refusalView(c.refusals[0], c, { fileName: "t.tif" });
  assert.equal(v.title, "This file does not cover your area.");
  assert.equal(v.body, "It is about 140 km north-east of your area.");
  // no distance given: the host's own words
  assert.equal(refusalView({ id: "R-8", text: "host words" }, check(), { fileName: "t.tif" }).body, "host words");
});

test("S21: a file Logos can't read says what it reads; other refusals keep the host's words", () => {
  const r2 = extensionRefusal("C:/maps/canals.shp")!;
  assert.equal(r2.refusals[0].id, "R-2");
  assert.match(r2.refusals[0].text, /^Logos can't add a \.shp file\./);
  const v = refusalView(r2.refusals[0], r2, { fileName: "canals.shp" });
  assert.equal(v.title, "Logos can't read this file.");
  assert.equal(v.body, "Logos reads ESRI ASCII grids (.asc with a .prj file), GeoTIFF files, and date,value tables (.csv).");
  assert.match(refusalView({ id: "R-3", text: "The header is cut short." }, r2, { fileName: "a.tif" }).body, /The header is cut short\.$/);
  assert.equal(refusalView({ id: "R-6", text: "Logos can't place this GeoTIFF's coordinate system yet (EPSG:26912)." }, r2, { fileName: "a.tif" }).body, "Logos can't place this GeoTIFF's coordinate system yet (EPSG:26912).");
  for (const ok of ["a.asc", "a.TIF", "a.tiff", "a.csv"]) assert.equal(extensionRefusal(ok), null);
});

test("S18: the unticked box says D4's words, whether the dialog or the host said it", () => {
  assert.equal(NOT_ATTESTED.title, "Confirm you can use this file.");
  assert.equal(NOT_ATTESTED.body, "This file was not added. Tick the box to confirm you have the right to use it.");
  assert.equal(isAttestRefusal("The file wasn't added: the box \"I have the right to use this file\" isn't ticked."), true);
  assert.equal(isAttestRefusal("Say where this file came from."), false);
});

test("a host that doesn't have the commands yet says so in plain words", () => {
  assert.equal(errorWords("Command data_check_file not found"), "This version of Logos can't add files yet.");
  assert.equal(errorWords({ message: "disk full" }), "disk full");
  assert.equal(errorWords("No space left"), "No space left");
});

test("the log lines carry no file name or path (D4)", () => {
  const c = check({ distanceKm: 143.4 });
  assert.equal(refusalLog("R-1", c, "C:/secret/My Terraces.TIF"), "datastep add state=refused reason=not-attested ext=tif");
  assert.equal(refusalLog("R-4", c, "x/y/t.asc"), "datastep add state=refused reason=no-crs ext=asc");
  assert.equal(refusalLog("R-8", c, "t.tif"), "datastep add state=refused reason=no-overlap distance_km=143");
  assert.equal(refusalLog("R-2", c, "canals.shp"), "datastep add state=refused reason=unreadable ext=shp");
  assert.equal(refusalLog("R-20", check({ bytes: 300 * MB }), "big.tif"), "datastep add state=refused reason=large ext=tif size_mb=300");
  assert.equal(refusalLog("R-9", c, "t.tif"), null);
  for (const id of ["R-1", "R-4", "R-8", "R-2", "R-20"]) assert.doesNotMatch(refusalLog(id, c, "C:/secret/My Terraces.TIF") ?? "", /secret|Terraces/i);
});

test("the toast after an add, and where the file goes", () => {
  const layer = validate(filled({ license: "CC BY 4.0" }), check(), { world: FETCHED_WORLD }).layer!;
  assert.equal(addedToast(layer, 2026), "Added terraces-1912 (relief, observed, 1912) to the model's folder. Its credit is in ATTRIBUTION.md.");
  assert.equal(addedToast({ ...layer, era: 1912, eraTo: 1920, basis: "stand-in" }, 2026), "Added terraces-1912 (relief, stand-in, 1912 to 1920) to the model's folder. Its credit is in ATTRIBUTION.md.");
  assert.equal(addedToast({ ...layer, era: null, eraTo: null, kind: "series" }, 2026), "Added terraces-1912 (series, observed) to the model's folder. Its credit is in ATTRIBUTION.md.");
  assert.equal(goesInto("terraces-1912", "land"), "Goes into data/terraces-1912/ in the model's folder, with its credit.");
  assert.match(goesInto("terraces-1912", "picker"), /when you press Build/);
});

test("the pending entry for the picker carries the checked file and exactly what data_add_file will take", () => {
  const c = check();
  const layer = validate(filled({ license: "CC BY 4.0" }), c, { world: null }).layer!;
  const e = pendingEntry("C:/maps/terraces-1912.tif", c, layer, 2026);
  assert.equal(e.path, "C:/maps/terraces-1912.tif");
  assert.equal(e.fileName, "terraces-1912.tif");
  assert.equal(e.layer, layer);
  assert.equal(e.check, c);
  assert.deepEqual(e.summary, { name: "terraces-1912", kind: "Relief", variable: "elevation", era: 1912, short: "terraces-1912 1912", source: "Smith, J. (2019). Field survey.", license: "CC BY 4.0", attested: true });
  // no year given: the data panel's stop sits at today's
  assert.equal(pendingSummary({ ...layer, era: null }, 2026).era, 2026);
  assert.equal(pendingSummary({ ...layer, license: null }, 2026).license, "");
});

test("a host answer with its lists left out is filled in", () => {
  const c = normalizeCheck({ format: "csv", bytes: 5 });
  assert.deepEqual([c.refusals, c.warnings, c.notes, c.suggestedKind], [[], [], [], "relief"]);
  assert.deepEqual(normalizeCheck(null).refusals, []);
});

test("every kind has a group and a variable the dialog can fill", () => {
  for (const k of KINDS) { assert.ok(k.group && k.variable, k.id); assert.equal(variableProblem(k.variable), null); }
  assert.deepEqual(KINDS.map((k) => k.id), ["relief", "soils", "hydrology", "vegetation", "landuse", "built", "bedrock", "series"]);
});

test("a refusal the Units or Kind menu can clear keeps the form usable; the others do not", () => {
  assert.equal(fixableByForm(check({ refusals: [{ id: "R-10", text: "x" }] })), true);
  assert.equal(fixableByForm(check({ refusals: [{ id: "R-10", text: "x" }, { id: "R-4", text: "y" }] })), false);
  assert.equal(fixableByForm(check({ refusals: [{ id: "R-6", text: "x" }] })), false);
  assert.equal(fixableByForm(check()), false);
  assert.equal(fixableByForm(null), false);
});
