// The logic of "Add my own file". Pure: no host calls, no drawing.
// The dialog (AddFileDialog.tsx) draws what this works out: the check card's lines, the form's problems, the layer to send.
// A few refusals have fixed wording of their own here; every other refusal shows the host's own text.

import { BASIS, readYear, thisYear } from "./logic";
import type { PendingFile, WorldInfoWide } from "./types";

// ---- what the host takes and gives ------------------------------------------------------

/** The area as a box in decimal degrees (the host's `PlaceArea`). */
export interface AddArea { west: number; south: number; east: number; north: number }

/** What the file is checked against: an open model, or (the new-place page, before Create) the area and patch size. */
export type CheckTarget = { id: number } | { area: AddArea; patchSizeM: number };

export interface CheckMessage { id: string; text: string }

/** `data_check_file`'s answer (camelCase). Everything the file alone can say; nothing is written. */
export interface FileCheck {
  format: "asc" | "geotiff" | "csv";
  bytes: number;
  sha256: string;
  /** The coordinate system in words ("WGS 84 / UTM zone 12N"), when the file has one. */
  crs?: string | null;
  epsg?: number | null;
  cells?: [number, number] | null;
  cellM?: number | null;
  /** 0 to 1: the share of the world's patches the file covers. */
  coverage?: number | null;
  distanceKm?: number | null;
  /** One of eight compass words ("north-east"). */
  direction?: string | null;
  min?: number | null;
  max?: number | null;
  wholeNumbers?: boolean;
  rows?: number | null;
  from?: number | null;
  to?: number | null;
  dateForm?: "year" | "month" | "day" | null;
  suggestedName: string;
  suggestedKind: string;
  refusals: CheckMessage[];
  warnings: CheckMessage[];
  notes: CheckMessage[];
}

/** `data_add_file`'s second argument (camelCase). `siteAnswer` is the stored site and community answer. */
export interface NewLayer {
  name: string;
  kind: string;
  group: string;
  /** Astronomical years; null = not given. A series reads its years from the file, so both stay null. */
  era: number | null;
  eraTo: number | null;
  basis: string;
  variable: string;
  units: string | null;
  source: string;
  license: string | null;
  attested: boolean;
  /** "yes", "no" or "unsure"; null when the question was left alone. A record, never a block. */
  siteAnswer: string | null;
}

/** What the new-place page keeps until Build, then hands to `data_add_file` (one call per entry). */
export interface PendingAddFile {
  /** The path the user chose. */
  path: string;
  fileName: string;
  /** Exactly the second argument of `data_add_file`. */
  layer: NewLayer;
  /** What the read-only check said when the file was chosen. */
  check: FileCheck;
  /** The same file as the data panel's choices hold it (`DataSelection.added`). */
  summary: PendingFile;
}

// ---- constants ---------------------------------------------------------------------------------------------------------

/** the most the host adds. `read_geotiff` reads the whole file into memory. */
export const MAX_BYTES = 250 * 1024 * 1024;
/** From here the dialog asks "Add it anyway?" first. */
export const LARGE_BYTES = 50 * 1024 * 1024;
export const ACCEPTED = [".asc", ".tif", ".tiff", ".csv"];

export const ATTEST_LABEL = "I have the right to use this file";
export const ATTEST_NOTE = "Logos keeps this answer with the file. Nothing is uploaded: the file stays in your model's folder and goes wherever the model goes.";
export const SITE_QUESTION = "Does this file include archaeological sites, or data that a community governs?";
export const SITE_NOTE = "Logos keeps your answer with the file. It never stops you from adding it.";
export const SITE_CHOICES: { id: string; label: string }[] = [{ id: "yes", label: "Yes" }, { id: "no", label: "No" }, { id: "unsure", label: "I'm not sure" }];
export const ANOTHER_ERA = { label: "Add as another era of an existing layer", what: "Keep your file as another era of a layer the model already has." };

/** The basis chips an added file can have: all but "none". */
export const ADD_BASES: { id: string; word: string; tip: string; glyph: string }[] = (["observed", "reconstructed", "corrected", "analog", "standin", "assumed"] as const)
  .map((id) => ({ id: id === "standin" ? "stand-in" : id, word: BASIS[id].word, tip: BASIS[id].tip, glyph: BASIS[id].glyph }));

export const LICENSE_CHIPS = ["Public domain", "CC BY 4.0", "CC BY-SA 4.0", "My own work", "I don't know"];
export const SOURCE_CHIPS: { label: string; text: string }[] = [
  { label: "My own field work", text: "My own field work" },
  { label: "A colleague's data", text: "A colleague's data: " },
];

export interface UnitChoice { value: string; label: string }
export interface KindSpec {
  id: string;
  label: string;
  group: string;
  variable: string;
  /** Fixed choices for the units menu; empty = free text. */
  units: UnitChoice[];
  /** A menu that also lets the user type their own ("Something else"). */
  freeToo?: boolean;
}

export const KINDS: KindSpec[] = [
  { id: "relief", label: "Relief (height of the land)", group: "land", variable: "elevation", units: [{ value: "m", label: "meters" }, { value: "ft", label: "feet" }] },
  { id: "soils", label: "Soils", group: "land", variable: "soil", units: [] },
  { id: "hydrology", label: "Rivers and canals (hydrology)", group: "water", variable: "canal", units: [] },
  { id: "vegetation", label: "Plants and land cover", group: "cover", variable: "landcover", units: [{ value: "classes", label: "classes (whole numbers)" }] },
  { id: "landuse", label: "Land use", group: "cover", variable: "landuse", units: [{ value: "classes", label: "classes (whole numbers)" }] },
  { id: "built", label: "Built environment", group: "built", variable: "built", units: [] },
  { id: "bedrock", label: "Bedrock", group: "land", variable: "bedrock", units: [] },
  { id: "series", label: "A series over time", group: "weather", variable: "rain", units: [{ value: "mm", label: "millimeters" }, { value: "in", label: "inches" }], freeToo: true },
];
export const kindSpec = (id: string): KindSpec => KINDS.find((k) => k.id === id) ?? KINDS[0];
/** The groups every model can offer even before it holds a layer of that kind. */
export const DEFAULT_GROUPS = ["land", "water", "cover", "built", "weather", "records"];
export const NEW_GROUP = "__new";
export const OTHER_UNITS = "__other";

// ---- file names ---------------------------------------------------------------------------------------------------------

/** "C:\maps\Terraces 1912.TIF" -> "Terraces 1912.TIF". */
export function baseName(path: string): string { return path.split(/[\\/]/).pop() ?? path; }
/** ".tif": the extension, lower-cased, with its dot ("" when none). */
export function extOf(path: string): string { const b = baseName(path); const i = b.lastIndexOf("."); return i > 0 ? b.slice(i).toLowerCase() : ""; }
export function isAccepted(path: string): boolean { return ACCEPTED.includes(extOf(path)); }

/** "Terraces 1912.tif" -> "terraces-1912": letters, digits and dashes. */
export function layerNameFrom(text: string): string {
  const stem = baseName(text).replace(/\.[^.]+$/, "");
  return stem.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
}

/** The first name from `base` not already used: terraces, terraces-2, terraces-3... */
export function freeName(base: string, taken: string[]): string {
  const b = base || "my-layer";
  if (!taken.includes(b)) return b;
  for (let n = 2; n < 1000; n++) if (!taken.includes(`${b}-${n}`)) return `${b}-${n}`;
  return b;
}

/** The name rule: Null when the name is fine. */
export function nameProblem(name: string, taken: string[]): string | null {
  if (!name.trim()) return "Give the layer a name: letters, digits and dashes.";
  if (!/^[a-z0-9][a-z0-9-]*$/.test(name)) return `Use letters, digits and dashes only (lower case). Try "${layerNameFrom(name) || "my-layer"}".`;
  if (taken.includes(name)) return `This model already has a layer named "${name}". Choose another name.`;
  return null;
}

/** a NetLogo name can't start with a digit or hold spaces. */
export function variableProblem(text: string): string | null {
  const t = text.trim();
  if (!t) return "Say which variable this fills (for example elevation).";
  if (!/^[A-Za-z_][A-Za-z0-9_-]*\??$/.test(t)) return `"${t}" can't be a NetLogo variable: it can't start with a digit or hold spaces. Try "${variableSuggestion(t)}".`;
  return null;
}
export function variableSuggestion(text: string): string {
  let s = text.trim().toLowerCase().replace(/[^a-z0-9_]+/g, "-").replace(/^-+|-+$/g, "");
  if (!s) return "value";
  if (/^[0-9]/.test(s)) s = `v-${s}`;
  return s;
}

// ---- sizes and numbers --------------------------------------------------------------------------------------------------

export function sizeWords(bytes: number): string {
  if (bytes < 1024) return `${bytes} bytes`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10 * 1024 ? 1 : 0)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 / 1024).toFixed(bytes < 10 * 1024 * 1024 ? 1 : 0)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}
export function numWords(n: number): string {
  const digits = Math.abs(n) >= 100 ? 0 : Math.abs(n) >= 10 ? 1 : 2;
  return n.toLocaleString("en-US", { maximumFractionDigits: digits });
}

// ---- the form -----------------------------------------------------------------------------------------------------------

export type EraMode = "year" | "range" | "unsure";

export interface AddForm {
  name: string;
  kind: string;
  group: string;
  newGroup: string;
  eraMode: EraMode;
  eraFrom: string;
  eraTo: string;
  basis: string;
  variable: string;
  /** A units menu value, or `OTHER_UNITS` with `unitsText`, or free text for kinds with no menu. */
  units: string;
  unitsText: string;
  source: string;
  license: string;
  site: string;
  attested: boolean;
  /** "Add anyway" pressed for a large file. */
  largeOk: boolean;
  /** The user typed in this field: later changes of kind leave it alone. */
  touched: { name?: boolean; group?: boolean; variable?: boolean; units?: boolean };
}

export function groupsFor(world: WorldInfoWide | null, kind: string): string[] {
  const mine = world ? Object.keys(world.groups) : [];
  const want = kindSpec(kind).group;
  const out = [...mine];
  if (!out.includes(want)) out.push(want);
  if (!mine.length) for (const g of DEFAULT_GROUPS) if (!out.includes(g)) out.push(g);
  return out;
}

export function defaultUnits(kind: string): string { return kindSpec(kind).units[0]?.value ?? ""; }

/** The form as it first appears for a checked file. */
export function initialForm(check: FileCheck | null, o: { kind?: string | null; world: WorldInfoWide | null; fileName?: string }): AddForm {
  const taken = o.world?.layers.map((l) => l.name) ?? [];
  const suggested = check?.suggestedKind && KINDS.some((k) => k.id === check.suggestedKind) ? check.suggestedKind : "relief";
  const kind = check?.format === "csv" ? "series" : o.kind && KINDS.some((k) => k.id === o.kind) ? o.kind : suggested;
  const spec = kindSpec(kind);
  return {
    name: freeName(layerNameFrom(check?.suggestedName || o.fileName || ""), taken),
    kind,
    group: groupsFor(o.world, kind).includes(spec.group) ? spec.group : groupsFor(o.world, kind)[0],
    newGroup: "",
    eraMode: "year", eraFrom: "", eraTo: "",
    basis: "", variable: spec.variable, units: defaultUnits(kind), unitsText: "",
    source: "", license: "", site: "", attested: false, largeOk: false, touched: {},
  };
}

/** The user changed the kind: group, variable and units follow unless the user typed their own. */
export function withKind(f: AddForm, kind: string, world: WorldInfoWide | null): AddForm {
  const spec = kindSpec(kind);
  const groups = groupsFor(world, kind);
  return {
    ...f, kind,
    group: f.touched.group && groups.includes(f.group) ? f.group : spec.group,
    variable: f.touched.variable ? f.variable : spec.variable,
    units: f.touched.units && spec.units.some((u) => u.value === f.units) ? f.units : defaultUnits(kind),
    unitsText: spec.units.length ? "" : f.unitsText,
  };
}

/** The units the host is told: "m", "ft", "mm", "in", "classes", free text, or null. */
export function unitsValue(f: AddForm): string | null {
  const spec = kindSpec(f.kind);
  if (!spec.units.length) return f.unitsText.trim() || null;
  if (f.units === OTHER_UNITS) return f.unitsText.trim() || null;
  return f.units || null;
}
export function unitsWords(units: string | null): string {
  if (!units) return "";
  return { m: "meters", ft: "feet", mm: "millimeters", in: "inches", classes: "classes" }[units] ?? units;
}

/** The group's name as stored. */
export function groupValue(f: AddForm): string { return f.group === NEW_GROUP ? layerNameFrom(f.newGroup) : f.group; }

/** One year box: "1912", "AD 1100", "850 BP". Empty means nothing typed. */
function eraBox(text: string, today: number): { year: number | null; problem: string | null } {
  if (!text.trim()) return { year: null, problem: "Type a year (1912, AD 1100 or 850 BP), or choose Not sure." };
  const r = readYear(text, today);
  return r.ok ? { year: r.year, problem: null } : { year: null, problem: r.message };
}

export interface Problems { name?: string; group?: string; era?: string; basis?: string; variable?: string; units?: string; source?: string; attested?: string }

/** The words beside a required field that is empty or wrong, with the dialog's own hints. */
export const MISSING = {
  basis: "Choose how these data were made (Observed, Reconstructed, Corrected, Analog, Stand-in or Assumed).",
  source: "Say where this file came from: a citation, a web address, or \"My own field work\". It travels with the file as its credit.",
  attested: `Tick "${ATTEST_LABEL}" to add it.`,
};

export interface Validity {
  problems: Problems;
  /** The one short line beside the Add button: the first thing still to do, or null when it can be added. */
  hint: string | null;
  layer: NewLayer | null;
  canAdd: boolean;
}

/** The refusals of a check that stop an add (the host's, plus a file the dialog already knows it can't read). */
export const refused = (c: FileCheck | null): boolean => !!c && c.refusals.length > 0;
/** Refusals the user can clear in the form itself (wrong units, land-cover classes that aren't whole numbers): the Kind and Units menus stay usable. */
export const fixableByForm = (c: FileCheck | null): boolean => !!c && c.refusals.length > 0 && c.refusals.every((r) => r.id === "R-10" || r.id === "R-12");
export const isLarge = (c: FileCheck | null): boolean => !!c && c.bytes >= LARGE_BYTES && c.bytes <= MAX_BYTES;

export function validate(f: AddForm, check: FileCheck | null, o: { world: WorldInfoWide | null; today?: number; busy?: boolean }): Validity {
  const today = o.today ?? thisYear();
  const taken = o.world?.layers.map((l) => l.name) ?? [];
  const p: Problems = {};
  const nm = nameProblem(f.name, taken);
  if (nm) p.name = nm;
  const grp = groupValue(f);
  if (!grp || !/^[a-z0-9][a-z0-9-]*$/.test(grp)) p.group = "Name the new group: letters, digits and dashes.";
  let era: number | null = null, eraTo: number | null = null;
  if (kindSpec(f.kind).id !== "series" && f.eraMode !== "unsure") {
    const a = eraBox(f.eraFrom, today);
    if (a.problem) p.era = a.problem; else era = a.year;
    if (f.eraMode === "range" && !a.problem) {
      const b = eraBox(f.eraTo, today);
      if (b.problem) p.era = b.problem;
      else if (b.year! < a.year!) p.era = "The first year must come before the last.";
      else eraTo = b.year;
    }
  }
  if (!f.basis) p.basis = MISSING.basis;
  const vp = variableProblem(f.variable);
  if (vp) p.variable = vp;
  if (!f.source.trim()) p.source = MISSING.source;
  if (!f.attested) p.attested = MISSING.attested;

  let hint: string | null = null;
  if (!check) hint = "Choose a file to start.";
  else if (refused(check)) hint = "The file didn't pass its checks.";
  else if (o.busy) hint = "Checking the file…";
  else if (p.name) hint = p.name;
  else if (p.group) hint = p.group;
  else if (p.era) hint = p.era;
  else if (p.basis) hint = "Choose how the data were made.";
  else if (p.variable) hint = p.variable;
  else if (p.source) hint = "Say where it came from.";
  else if (isLarge(check) && !f.largeOk) hint = "This file is large. Choose Add anyway above first.";
  else if (p.attested) hint = p.attested;

  const layer: NewLayer | null = hint === null && check ? {
    name: f.name, kind: f.kind, group: grp, era, eraTo, basis: f.basis, variable: f.variable.trim(), units: unitsValue(f),
    source: f.source.trim(), license: f.license.trim() && f.license.trim() !== "I don't know" ? f.license.trim() : null,
    attested: true, siteAnswer: f.site || null,
  } : null;
  return { problems: p, hint, layer, canAdd: layer !== null };
}

// ---- the check card -----------------------------------------------------------------------------------------------------

export type Tone = "ok" | "warn" | "err" | "note";
export interface CardLine { tone: Tone; text: string; id?: string }
/** The glyph beside a line: text, never color alone. */
export const TONE_GLYPH: Record<Tone, string> = { ok: "✓", warn: "▲", err: "✕", note: "i" };
export const TONE_LABEL: Record<Tone, string> = { ok: "Passed", warn: "Warning", err: "Problem", note: "Note" };

function yearText(n: number | null | undefined): string {
  if (n === null || n === undefined) return "";
  return String(Math.floor(n));
}

/** "A grid, 412 × 380 cells of 30 m, WGS 84 / UTM zone 12N" or "A year-value table, 45 rows, 1981 to 2025, values 101 to 388". */
export function whatIs(c: FileCheck): string {
  if (c.format === "csv") {
    const parts = ["A year-value table"];
    if (c.rows != null) parts.push(`${c.rows} ${c.rows === 1 ? "row" : "rows"}`);
    if (c.from != null && c.to != null) parts.push(`${yearText(c.from)} to ${yearText(c.to)}`);
    if (c.min != null && c.max != null) parts.push(`values ${numWords(c.min)} to ${numWords(c.max)}`);
    return parts.join(", ");
  }
  let s = c.format === "geotiff" ? "A GeoTIFF grid" : "A grid";
  if (c.cells) s += `, ${c.cells[0].toLocaleString("en-US")} × ${c.cells[1].toLocaleString("en-US")} cells`;
  if (c.cellM != null) s += ` of ${numWords(c.cellM)} m`;
  if (c.crs) s += `, ${c.crs}`;
  return s;
}

/** The words of one refusal: fixed wording for the known cases, else the host's. A title may stand before the body. */
export interface RefusalView { id: string; title: string | null; body: string; action: "another" | "prj" | null }

export function refusalView(r: CheckMessage, c: FileCheck, o: { fileName: string; prjChosen?: boolean }): RefusalView {
  const ext = extOf(o.fileName);
  switch (r.id) {
    case "R-4":
    case "R-5": {
      const body = r.id === "R-4"
        ? "It has no coordinate system, so Logos can't place it. Put a .prj file next to it, or choose one."
        : "It has no coordinate system, so Logos can't place it. Save it again with its coordinate system (in QGIS: Export › Save As, with a CRS), then choose it again.";
      const again = o.prjChosen && r.id === "R-4" ? " Logos didn't take that .prj: copy it next to the grid with the same name (for example terraces.prj beside terraces.asc), then choose the grid again." : "";
      return { id: r.id, title: "This file does not say where it is.", body: body + again, action: r.id === "R-4" && ext === ".asc" ? "prj" : "another" };
    }
    case "R-8": {
      const d = c.distanceKm != null ? `${numWords(Math.round(c.distanceKm / 10) * 10 || c.distanceKm)} km` : null;
      return { id: r.id, title: "This file does not cover your area.", body: d ? `It is about ${d}${c.direction ? ` ${c.direction}` : ""} of your area.` : r.text, action: "another" };
    }
    case "R-2":
      return { id: r.id, title: "Logos can't read this file.", body: "Logos reads ESRI ASCII grids (.asc with a .prj file), GeoTIFF files, and date,value tables (.csv).", action: "another" };
    case "R-3":
      return { id: r.id, title: "Logos can't read this file.", body: `Logos reads ESRI ASCII grids (.asc with a .prj file), GeoTIFF files, and date,value tables (.csv). ${r.text}`, action: "another" };
    default:
      return { id: r.id, title: null, body: r.text, action: "another" };
  }
}

/** The words that appear when the add is tried without the box ticked, here or from the host. */
export const NOT_ATTESTED = { title: "Confirm you can use this file.", body: "This file was not added. Tick the box to confirm you have the right to use it." };

/** The check card's lines: what passed, what warns, what is refused, what is noted. Refusals come back as views, not lines. */
export function cardLines(c: FileCheck, o: { fileName: string; units?: string | null; kind?: string }): { lines: CardLine[]; refusals: RefusalView[]; large: string | null } {
  const lines: CardLine[] = [];
  const refusals = c.refusals.map((r) => refusalView(r, c, { fileName: o.fileName }));
  const openFailed = c.refusals.some((r) => r.id === "R-2" || r.id === "R-3");
  if (!openFailed) lines.push({ tone: "ok", text: "It opens" });
  if (!refusals.length) {
    if (c.format === "csv") {
      lines.push({ tone: "ok", text: "Columns: date, value" });
      if (c.dateForm) lines.push({ tone: "ok", text: `Dates are ${c.dateForm === "year" ? "years" : c.dateForm === "month" ? "months" : "days"}, each once` });
    } else if (c.coverage != null && c.coverage >= 0.995) {
      lines.push({ tone: "ok", text: "Covers all of the world" });
    }
    if (c.min != null && c.max != null && c.format !== "csv") {
      const u = o.units === "ft" ? " ft" : o.units === "m" ? " m" : "";
      lines.push({ tone: "ok", text: `${o.kind === "relief" ? "Heights" : c.wholeNumbers ? "Classes" : "Values"} ${numWords(c.min)} to ${numWords(c.max)}${u}` });
    }
  }
  for (const w of c.warnings) lines.push({ tone: "warn", text: w.text, id: w.id });
  for (const n of c.notes) lines.push({ tone: "note", text: n.text, id: n.id });
  const large = isLarge(c) && !refusals.length ? `This file is ${sizeWords(c.bytes)}. Adding it copies it into your model's folder, which uses that much space. Add it anyway?` : null;
  return { lines, refusals, large };
}

/** A file whose extension the host would refuse, found before any host call. A check shaped like the host's answer. */
export function extensionRefusal(path: string): FileCheck | null {
  if (isAccepted(path)) return null;
  const ext = extOf(path) || "(no extension)";
  return {
    format: "asc", bytes: 0, sha256: "", suggestedName: layerNameFrom(path), suggestedKind: "relief", warnings: [], notes: [],
    refusals: [{ id: "R-2", text: `Logos can't add a ${ext} file. It adds grids (an .asc with its .prj, or a GeoTIFF) and year-value tables (a .csv with date and value columns). Lines, points, and scanned maps: Coming soon.` }],
  };
}

// ---- the add's own words ------------------------------------------------------------------------------------------------

/** What the toast says after an add: "Added terraces-1912 (relief, observed, 1912) to the model's folder. Its credit is in ATTRIBUTION.md." */
export function addedToast(l: NewLayer, today = thisYear()): string {
  const spec = kindSpec(l.kind);
  const when = l.era === null ? "" : l.eraTo !== null && l.eraTo !== l.era ? `, ${yearName(l.era, today)} to ${yearName(l.eraTo, today)}` : `, ${yearName(l.era, today)}`;
  const basis = ADD_BASES.find((b) => b.id === l.basis)?.word.toLowerCase() ?? l.basis;
  const what = l.kind === "series" ? "series" : spec.label.replace(/ \(.*\)$/, "").toLowerCase();
  return `Added ${l.name} (${what}, ${basis}${when}) to the model's folder. Its credit is in ATTRIBUTION.md.`;
}
function yearName(y: number, today: number): string { return y >= today ? "today" : y <= 0 ? `${1 - y} BC` : y < 1000 ? `AD ${y}` : String(y); }

/** A host rejection (a string or an object with a message) as words. The host's refusal that the rights box was not ticked shows the fixed wording. */
export function errorWords(e: unknown): string {
  const raw = typeof e === "string" ? e : e && typeof e === "object" && "message" in e ? String((e as { message: unknown }).message) : String(e);
  if (/Command \S+ not found/i.test(raw)) return "This version of Logos can't add files yet.";
  return raw;
}
export function isAttestRefusal(text: string): boolean { return /isn't ticked|not ticked|not attested/i.test(text); }

/** Where an added file goes, in words. */
export function goesInto(name: string, host: "picker" | "land"): string {
  return host === "picker"
    ? `Goes into data/${name}/ in the model's folder when you press Build, with its credit.`
    : `Goes into data/${name}/ in the model's folder, with its credit.`;
}

/** The data panel's own record of a pending file (`DataSelection.added`). A file with no year given sits at today's. */
export function pendingSummary(l: NewLayer, today = thisYear()): PendingFile {
  const spec = kindSpec(l.kind);
  const era = l.era ?? today;
  return {
    name: l.name, kind: spec.label.replace(/ \(.*\)$/, ""), variable: l.variable, era,
    short: l.era === null ? l.name : `${l.name} ${yearName(l.era, today)}`,
    source: l.source, license: l.license ?? "", attested: l.attested,
  };
}

export function pendingEntry(path: string, check: FileCheck, layer: NewLayer, today = thisYear()): PendingAddFile {
  return { path, fileName: baseName(path), layer, check, summary: pendingSummary(layer, today) };
}

/** The log line of a refusal: no file name, no path. Levels are info. */
export function refusalLog(id: string, c: FileCheck | null, path: string): string | null {
  const ext = extOf(path).replace(/^\./, "") || "none";
  switch (id) {
    case "R-1": return `datastep add state=refused reason=not-attested ext=${ext}`;
    case "R-4": case "R-5": return `datastep add state=refused reason=no-crs ext=${ext}`;
    case "R-8": return `datastep add state=refused reason=no-overlap distance_km=${c?.distanceKm != null ? Math.round(c.distanceKm) : "unknown"}`;
    case "R-2": case "R-3": return `datastep add state=refused reason=unreadable ext=${ext}`;
    case "R-20": return `datastep add state=refused reason=large ext=${ext} size_mb=${c ? Math.round(c.bytes / 1024 / 1024) : 0}`;
    default: return null;
  }
}
