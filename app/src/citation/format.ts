// A model's own citation, written for reference managers. Pure: no
// window, no files. One record in, BibTeX (@software), RIS (TY - COMP) or CFF 1.2.0 out, and the
// record read back out of the Info tab's "How to cite" line so there is one source of truth.
//
// Open formats, not a vendor connection: Zotero, Mendeley, EndNote and Paperpile all read .bib and
// .ris; GitHub and Zenodo read CITATION.cff. The Rust side's `logos-publish` already writes a full
// CITATION.cff for a publishing package from `[publication]` and `[[authors]]` (meta.rs); this is the
// quick per-model one, from what the Info tab says, and `describedToRecord` takes that description
// when the publish command has it, so the two can't disagree.

export interface CitationRecord {
  /** "Last, First" or "First Last", one string per person. */
  authors: string[];
  title: string;
  year: number | string;
  /** The release, such as 1.0.0. */
  version: string;
  /** Where the model is kept: its repository address. */
  url: string;
  doi?: string;
  publisher?: string;
  /** An SPDX id such as GPL-3.0-or-later. */
  license?: string;
  abstract?: string;
  /** The release date, YYYY-MM-DD; CFF's `date-released`. */
  date?: string;
}

export const EMPTY_RECORD: CitationRecord = { authors: [], title: "", year: "", version: "", url: "" };

export type CitationFormat = "bibtex" | "ris" | "cff";

export const FORMATS: { format: CitationFormat; label: string; ext: string; mime: string; detail: string }[] = [
  { format: "bibtex", label: "BibTeX", ext: "bib", mime: "application/x-bibtex", detail: "Zotero, Mendeley, EndNote, Paperpile, LaTeX" },
  { format: "ris", label: "RIS", ext: "ris", mime: "application/x-research-info-systems", detail: "Zotero, Mendeley, EndNote, Paperpile" },
  { format: "cff", label: "CITATION.cff", ext: "cff", mime: "text/yaml", detail: "GitHub, Zenodo, Zotero" },
];

// ---- names ---------------------------------------------------------------------------------

/** Splits one name into family and given parts: "Rivera, A." or "Alex Rivera". A single word is a
 *  family name (an organization, or a person who gave one name). */
export function splitAuthor(name: string): { family: string; given: string } {
  const n = name.trim().replace(/\s+/g, " ");
  const comma = n.indexOf(",");
  if (comma >= 0) return { family: n.slice(0, comma).trim(), given: n.slice(comma + 1).trim() };
  const at = n.lastIndexOf(" ");
  if (at < 0) return { family: n, given: "" };
  return { family: n.slice(at + 1), given: n.slice(0, at) };
}

const fullName = (a: string) => {
  const { family, given } = splitAuthor(a);
  return given ? `${family}, ${given}` : family;
};

/** "Alex" → "A."; "Anne-Marie K." → "A.-M. K.". */
function initials(given: string): string {
  return given
    .split(/\s+/)
    .filter(Boolean)
    .map((w) => w.split("-").filter(Boolean).map((p) => (/^\p{Lu}\.?$/u.test(p) ? p.replace(/\.?$/, ".") : `${p[0].toUpperCase()}.`)).join("-"))
    .join(" ");
}

/** The authors as an APA list: "Rivera, A., Smith, J., and de Souza, M.". */
export function apaAuthors(authors: readonly string[]): string {
  const names = authors.filter((a) => a.trim()).map((a) => {
    const { family, given } = splitAuthor(a);
    return given ? `${family}, ${initials(given)}` : family;
  });
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")}, and ${names[names.length - 1]}`;
}

// ---- keys, dois, small helpers ---------------------------------------------------------------

const STOP = new Set(["a", "an", "the", "of", "on", "in", "for", "and", "to", "with", "model", "netlogo"]);

const ascii = (s: string) => s.replace(/[øØ]/g, "o").replace(/[łŁ]/g, "l").replace(/ß/g, "ss").replace(/[æÆ]/g, "ae").replace(/[œŒ]/g, "oe").normalize("NFD").replace(/\p{M}/gu, "").replace(/[^A-Za-z0-9]+/g, "").toLowerCase();

/** A stable BibTeX key: first author's family name, the year and the first two significant
 *  words of the title's main part: `rivera2026wolfsheep`. */
export function citeKey(r: Pick<CitationRecord, "authors" | "year" | "title">): string {
  const family = r.authors.length ? ascii(splitAuthor(r.authors[0]).family) : "";
  const main = r.title.split(/[:\u2013\u2014]| - /)[0];
  const words = main.split(/\s+/).map((w) => ascii(w)).filter((w) => w && !STOP.has(w));
  const key = `${family}${r.year}${words.slice(0, 2).join("")}`;
  return key || "model";
}

/** "https://doi.org/10.1/x" or "doi:10.1/x" → "10.1/x". */
export function normalizeDoi(d: string): string {
  return d.trim().replace(/^(?:https?:\/\/(?:dx\.)?doi\.org\/|doi:\s*)/i, "").replace(/[.,;]+$/, "");
}

const oneLine = (s: string) => s.replace(/\s+/g, " ").trim();

const isSpdx = (l: string) => /^[A-Za-z0-9][A-Za-z0-9.+-]*$/.test(l);

/** YYYY-MM-DD naming a day that exists. */
export function validDate(d: string): boolean {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(d);
  if (!m) return false;
  const t = new Date(Date.UTC(+m[1], +m[2] - 1, +m[3]));
  return t.getUTCFullYear() === +m[1] && t.getUTCMonth() === +m[2] - 1 && t.getUTCDate() === +m[3];
}

/** What stops a record from making a reference at all: the fields every format needs. */
export function problems(r: CitationRecord): string[] {
  const out: string[] = [];
  if (!r.authors.some((a) => a.trim())) out.push("authors");
  if (!r.title.trim()) out.push("title");
  if (!/^\d{4}$/.test(String(r.year).trim())) out.push("year");
  if (r.date?.trim() && !validDate(r.date.trim())) out.push("date");
  return out;
}

/** What a good reference also has, which the formats leave out when it is missing. */
export function gaps(r: CitationRecord): string[] {
  const out: string[] = [];
  if (!r.version.trim()) out.push("version");
  if (!r.url.trim() && !r.doi?.trim()) out.push("url");
  return out;
}

// ---- BibTeX --------------------------------------------------------------------------------

// Accents BibTeX can't read as UTF-8 (classic BibTeX, many publishers' styles): written as the
// control sequences it knows. Symbol accents need no space after them; letter ones do.
const ACCENT: Record<string, [string, boolean]> = {
  "\u0300": ["`", false], "\u0301": ["'", false], "\u0302": ["^", false], "\u0303": ["~", false],
  "\u0308": ['"', false], "\u0327": ["c", true], "\u030C": ["v", true], "\u030A": ["r", true],
  "\u0304": ["=", false], "\u0307": [".", false], "\u030B": ["H", true], "\u0328": ["k", true], "\u0306": ["u", true],
};
const LETTER: Record<string, string> = {
  "\u00F8": "{\\o}", "\u00D8": "{\\O}", "\u00DF": "{\\ss}", "\u00E6": "{\\ae}", "\u00C6": "{\\AE}",
  "\u0153": "{\\oe}", "\u0152": "{\\OE}", "\u0142": "{\\l}", "\u0141": "{\\L}", "\u0131": "{\\i}",
  "\u00F0": "{\\dh}", "\u00D0": "{\\DH}", "\u00FE": "{\\th}", "\u00DE": "{\\TH}",
};
const PUNCT: Record<string, string> = {
  "\\": "\\textbackslash{}", "{": "\\{", "}": "\\}", "&": "\\&", "%": "\\%", "$": "\\$", "#": "\\#", _: "\\_",
  "~": "\\textasciitilde{}", "^": "\\textasciicircum{}",
  "\u2018": "`", "\u2019": "'", "\u201C": "``", "\u201D": "''", "\u2013": "--", "\u2014": "---", "\u2026": "...",
  "\u00A0": "~",
};

/** Text for a BibTeX field value: braces, backslashes, & % $ # _ ~ ^ and accents made safe. */
export function bibEscape(text: string): string {
  const out: string[] = [];
  const chars = [...oneLine(text).normalize("NFD")];
  for (let i = 0; i < chars.length; i++) {
    const c = chars[i];
    const next = chars[i + 1];
    if (PUNCT[c]) { out.push(PUNCT[c]); continue; }
    if (next && ACCENT[next] && /\p{L}/u.test(c)) {
      const [cmd, letterCmd] = ACCENT[next];
      const dotless = c === "i" || c === "j";
      const base = dotless ? `\\${c}` : c;
      out.push(letterCmd ? `{\\${cmd} ${base}}` : `{\\${cmd}${dotless ? `{${base}}` : base}}`);
      i++;
      continue;
    }
    if (ACCENT[c]) continue; // a lone combining mark
    out.push(LETTER[c] ?? c);
  }
  return out.join("").normalize("NFC");
}

/** URLs and DOIs: verbatim, but % and # would end or comment the field. */
const bibVerbatim = (s: string) => oneLine(s).replace(/([%#])/g, "\\$1").replace(/[{}]/g, (b) => encodeURIComponent(b));

export interface RenderOptions {
  /** Leave the release date out (an assumed one, which BibTeX and RIS would show as a fact). */
  omitDate?: boolean;
}

export function toBibtex(r: CitationRecord, o: RenderOptions = {}): string {
  const field = (name: string, value: string) => `  ${name.padEnd(9)} = {${value}},\n`;
  let out = `@software{${citeKey(r)},\n`;
  const authors = r.authors.filter((a) => a.trim());
  if (authors.length) out += field("author", authors.map((a) => bibEscape(fullName(a))).join(" and "));
  out += field("title", `{${bibEscape(r.title)}}`);
  out += field("year", String(r.year).trim());
  if (r.date && !o.omitDate) out += field("date", r.date);
  if (r.version.trim()) out += field("version", bibEscape(r.version));
  if (r.url.trim()) out += field("url", bibVerbatim(r.url));
  if (r.doi?.trim()) out += field("doi", bibVerbatim(normalizeDoi(r.doi)));
  if (r.publisher?.trim()) out += field("publisher", bibEscape(r.publisher));
  if (r.license?.trim()) out += field("license", bibEscape(r.license));
  if (r.abstract?.trim()) out += field("abstract", bibEscape(r.abstract));
  return `${out.replace(/,\n$/, "\n")}}\n`;
}

// ---- RIS -----------------------------------------------------------------------------------

export function toRis(r: CitationRecord, o: RenderOptions = {}): string {
  const lines: string[] = ["TY  - COMP"];
  const add = (tag: string, v: string | undefined) => { if (v?.trim()) lines.push(`${tag}  - ${oneLine(v)}`); };
  for (const a of r.authors.filter((x) => x.trim())) add("AU", fullName(a));
  add("TI", r.title);
  add("PY", String(r.year).trim());
  if (r.date && !o.omitDate) add("DA", r.date.replace(/-/g, "/"));
  add("ET", r.version);
  add("PB", r.publisher);
  add("UR", r.url);
  add("DO", r.doi ? normalizeDoi(r.doi) : undefined);
  add("AB", r.abstract);
  if (r.license?.trim()) add("N1", `License: ${r.license}`);
  lines.push("ER  - ");
  return `${lines.join("\r\n")}\r\n`;
}

// ---- CFF 1.2.0 -----------------------------------------------------------------------------

/** A YAML scalar: JSON's double-quoted string is one, and escapes what YAML would trip over. */
const yaml = (s: string) => JSON.stringify(s);

export const CFF_MESSAGE = "If you use this model, please cite it as below.";

export function toCff(r: CitationRecord): string {
  const out: string[] = ["cff-version: 1.2.0", `message: ${yaml(CFF_MESSAGE)}`, "type: software", `title: ${yaml(oneLine(r.title))}`];
  if (r.version.trim()) out.push(`version: ${yaml(r.version.trim())}`);
  if (r.date) out.push(`date-released: ${yaml(r.date)}`);
  if (r.doi?.trim()) out.push(`doi: ${yaml(normalizeDoi(r.doi))}`);
  if (r.url.trim()) out.push(`url: ${yaml(r.url.trim())}`);
  const l = r.license?.trim();
  if (l) {
    // CFF takes one SPDX id, or a list of them as alternatives ("MIT OR Apache-2.0"); a conjunction can't be said.
    const either = l.split(/\s+OR\s+/);
    if (l.startsWith("http")) out.push(`license-url: ${yaml(l)}`);
    else if (isSpdx(l)) out.push(`license: ${yaml(l)}`);
    else if (either.length > 1 && either.every(isSpdx)) out.push("license:", ...either.map((x) => `  - ${yaml(x)}`));
    else out.push(`# license "${oneLine(l).replace(/"/g, "'")}" is not an SPDX id: left out`);
  }
  if (r.abstract?.trim()) out.push(`abstract: ${yaml(oneLine(r.abstract))}`);
  out.push("authors:");
  for (const a of r.authors.filter((x) => x.trim())) {
    const { family, given } = splitAuthor(a);
    if (given) out.push(`  - family-names: ${yaml(family)}`, `    given-names: ${yaml(given)}`);
    else out.push(`  - name: ${yaml(family)}`);
  }
  return `${out.join("\n")}\n`;
}

export function render(format: CitationFormat, r: CitationRecord, o: RenderOptions = {}): string {
  return format === "bibtex" ? toBibtex(r, o) : format === "ris" ? toRis(r, o) : toCff(r);
}

/** The file name to offer: `rivera2026wolfsheep.bib`, `rivera2026wolfsheep.ris`, `CITATION.cff`. */
export function fileName(format: CitationFormat, r: CitationRecord): string {
  return format === "cff" ? "CITATION.cff" : `${citeKey(r)}.${format === "bibtex" ? "bib" : "ris"}`;
}

// ---- reading the record from the Info tab ------------------------------------------------------

export interface ParsedCitation {
  /** Whether the Info has a "How to cite" heading at all. */
  heading: boolean;
  /** The reference line that was read, as written, or null. */
  line: string | null;
  record: Partial<CitationRecord>;
  /** Fields the line names but leaves as "to come". */
  placeholders: string[];
}

const HEADING = /^(#{1,6})\s*how to cite\s*#*\s*$/i;
const ANY_HEADING = /^#{1,6}\s/;

const isPlaceholder = (s: string) => /to come|\btbd\b|\btba\b|^\s*$/i.test(s);

function isGiven(t: string): boolean {
  return /^(?:\p{Lu}\.?[\s-]*)+$/u.test(t) || /^\p{Lu}[\p{L}'’-]+(?: \p{Lu}\.?)*$/u.test(t);
}

/** "Rivera, A., and Smith, J." / "Madsen, A. E., ..., and de Souza, M." / "Alex Rivera and Jane Smith". */
export function parseAuthorList(text: string): string[] {
  const flat = text.replace(/,?\s+(?:and|&)\s+/gi, ", ").replace(/\s+/g, " ").trim().replace(/[,;]$/, "");
  const tokens = flat.split(/\s*[,;]\s+|,\s*(?=\S)/).map((t) => t.trim()).filter((t) => t && !/^(?:et al\.?|others)$/i.test(t));
  // One comma between a family name and a longer given name ("Smith, John Paul") is one person.
  const familyLike = (t: string) => !/\s/.test(t) || /^\p{Ll}/u.test(t);
  if (tokens.length === 2 && familyLike(tokens[0]) && /^\p{Lu}[\p{L}'’.-]*(?: \p{Lu}[\p{L}'’.-]*)+$/u.test(tokens[1])) return [`${tokens[0]}, ${tokens[1]}`];
  if (tokens.length && tokens.every((t) => /\s/.test(t) && !isGiven(t))) return tokens;
  const out: string[] = [];
  for (let i = 0; i < tokens.length; i++) {
    const next = tokens[i + 1];
    if (next !== undefined && isGiven(next)) { out.push(`${tokens[i]}, ${next}`); i++; } else out.push(tokens[i]);
  }
  return out;
}

const lastUrl = (s: string) => {
  let u = s.replace(/^<|>$/g, "");
  // Trailing punctuation, and a closing parenthesis that has no opening one inside the address.
  for (;;) {
    const t = u.replace(/[.,;]+$/, "");
    const v = t.endsWith(")") && !t.includes("(") ? t.slice(0, -1) : t;
    if (v === u) return u;
    u = v;
  }
};

/** Reads the reference line in the "How to cite" section: `Authors (YEAR). *Title* (version V)
 *  [NetLogo model]. GitHub: URL. CoMSES Net: URL.` and NetLogo's own library style
 *  `Authors (YEAR). NetLogo Title model. http://...`. */
export function parseHowToCite(info: string): ParsedCitation {
  const lines = info.split(/\r?\n/);
  const at = lines.findIndex((l) => HEADING.test(l.trim()));
  const none: ParsedCitation = { heading: at >= 0, line: null, record: {}, placeholders: [] };
  if (at < 0) return none;
  let end = lines.length;
  for (let i = at + 1; i < lines.length; i++) if (ANY_HEADING.test(lines[i].trim())) { end = i; break; }
  const line = lines.slice(at + 1, end).map((l) => l.trim().replace(/^[*-]\s+/, "")).find((l) => /\(\d{4}[a-z]?\)/.test(l));
  if (!line) return none;
  const m = /^(.+?)\s*\((\d{4})[a-z]?\)\.?\s*(.*)$/s.exec(line);
  if (!m) return { ...none, line };
  const record: Partial<CitationRecord> = { year: Number(m[2]) };
  const placeholders: string[] = [];
  const authors = parseAuthorList(m[1].replace(/\*/g, ""));
  if (authors.length) record.authors = authors;
  let rest = m[3];
  const italic = /^(?:\*([^*]+)\*|_([^_]+)_)/.exec(rest);
  if (italic) { record.title = oneLine(italic[1] ?? italic[2]); rest = rest.slice(italic[0].length); }
  else {
    const sentence = /^(.+?)\.(?:\s|$)/s.exec(rest);
    if (sentence) { record.title = oneLine(sentence[1]); rest = rest.slice(sentence[0].length); }
  }
  const ver = /\((?:version|v\.?)\s*([^)]*)\)/i.exec(rest);
  if (ver) { if (isPlaceholder(ver[1])) placeholders.push("version"); else record.version = ver[1].trim(); }
  const urlOf = (label: string) => {
    const g = new RegExp(`${label}:\\s*(<[^>]*>|\\S+)`, "i").exec(rest);
    if (!g) return undefined;
    const v = lastUrl(g[1]);
    return isPlaceholder(v) || !/^https?:\/\//i.test(v) ? "" : v;
  };
  const github = urlOf("GitHub");
  const comses = urlOf("CoMSES Net");
  if (github) record.url = github;
  else if (github === "") placeholders.push("url");
  if (!record.url && comses) record.url = comses;
  if (!record.url) {
    const any = /https?:\/\/[^\s<>)]+/i.exec(rest);
    if (any) { record.url = lastUrl(any[0]); const i = placeholders.indexOf("url"); if (i >= 0) placeholders.splice(i, 1); }
  }
  const doi = /(?:doi:\s*|doi\.org\/)(10\.\S+)/i.exec(rest);
  if (doi) record.doi = normalizeDoi(doi[1]);
  return { heading: true, line, record, placeholders };
}

/** The license the Info's "Copyright and license" section names, as an SPDX id, when it names one. */
export function licenseFromInfo(info: string): string | undefined {
  const lines = info.split(/\r?\n/);
  const at = lines.findIndex((l) => /^#{1,6}\s*copyright and license\s*$/i.test(l.trim()));
  if (at < 0) return undefined;
  let end = lines.length;
  for (let i = at + 1; i < lines.length; i++) if (ANY_HEADING.test(lines[i].trim())) { end = i; break; }
  const t = lines.slice(at + 1, end).join(" ").toLowerCase();
  if (/gnu general public license/.test(t)) return /version 3 or \(at your option\) any later|version 3 or later|any later version/.test(t) ? "GPL-3.0-or-later" : "GPL-3.0-only";
  if (/\bapache license/.test(t)) return "Apache-2.0";
  if (/\bmit license\b/.test(t)) return "MIT";
  if (/cc0|public domain dedication/.test(t)) return "CC0-1.0";
  if (/attribution-noncommercial-sharealike 3\.0|by-nc-sa\/3\.0/.test(t)) return "CC-BY-NC-SA-3.0";
  if (/attribution-noncommercial-sharealike 4\.0|by-nc-sa\/4\.0/.test(t)) return "CC-BY-NC-SA-4.0";
  if (/attribution 4\.0|by\/4\.0/.test(t)) return "CC-BY-4.0";
  return undefined;
}

/** The year in "Copyright 2026 Alex Rivera." */
export function copyrightYear(info: string): number | undefined {
  const m = /copyright\s+(?:\(c\)\s*|©\s*)?(\d{4})/i.exec(info);
  return m ? Number(m[1]) : undefined;
}

export interface Chosen {
  record: CitationRecord;
  /** Where each field came from, in words, for the dialog. */
  from: Partial<Record<keyof CitationRecord, string>>;
  /** Fields that were filled with an assumption the person should look at. */
  assumed: (keyof CitationRecord)[];
}

/** The model's name from its file: `predator-prey.nlogox` → "Predator Prey". */
export function titleFromName(name: string): string {
  return name.replace(/\.nlogox?$/i, "").split(/[-_\s]+/).filter(Boolean).map((w) => w[0].toUpperCase() + w.slice(1)).join(" ");
}

export interface Sources {
  /** The Info tab's text. */
  info: string;
  /** The model's file name. */
  name: string;
  /** What the person has typed in the dialog, over everything else. */
  edited?: Partial<CitationRecord>;
  /** The publish description (`publish_describe`), or a manifest entry, when there is one. */
  declared?: Partial<CitationRecord>;
  /** Today, YYYY-MM-DD, for the release date when nothing gives one. */
  today: string;
}

/** The record for a model, and why each field has the value it has. Order: what the person typed,
 *  then the declared description (logos.toml `[publication]` / the export manifest), then the Info
 *  tab's How to cite line, then what the rest of the Info says (copyright year, license), then
 *  defaults that are marked as assumed. */
export function chooseRecord(s: Sources): Chosen {
  const parsed = parseHowToCite(s.info);
  const layers: [string, Partial<CitationRecord>][] = [
    ["typed in the dialog", s.edited ?? {}],
    ["the model's publishing description", s.declared ?? {}],
    ["the Info tab's How to cite", parsed.record],
    ["the Info tab", { year: copyrightYear(s.info), license: licenseFromInfo(s.info) }],
  ];
  const record: CitationRecord = { ...EMPTY_RECORD };
  const from: Chosen["from"] = {};
  const assumed: Chosen["assumed"] = [];
  const has = (v: unknown) => (Array.isArray(v) ? v.some((x) => String(x).trim()) : v !== undefined && v !== null && String(v).trim() !== "");
  for (const key of Object.keys(EMPTY_RECORD).concat(["doi", "publisher", "license", "abstract", "date"]) as (keyof CitationRecord)[]) {
    for (const [why, layer] of layers) {
      const v = layer[key];
      // What the person typed wins even when it is empty, so a field can be cleared.
      if (has(v) || (layer === layers[0][1] && v !== undefined)) { (record as unknown as Record<string, unknown>)[key] = v; from[key] = why; break; }
    }
  }
  const cleared = (k: keyof CitationRecord) => s.edited?.[k] !== undefined;
  if (!has(record.title) && !cleared("title")) { record.title = titleFromName(s.name); from.title = "the model's file name"; assumed.push("title"); }
  if (!has(record.version) && has(s.info) && !cleared("version")) { record.version = "1.0.0"; from.version = "the first release's number"; assumed.push("version"); }
  if (!has(record.date) && !cleared("date")) { record.date = s.today; from.date = "today"; assumed.push("date"); }
  if (!has(record.year) && !cleared("year")) { record.year = s.today.slice(0, 4); from.year = "today"; assumed.push("year"); }
  return { record, from, assumed };
}

// ---- other sources of the record ----------------------------------------------------------------

/** `publish_describe`'s description (crates/logos-publish describe.rs, camelCase JSON). */
export interface DescribedFields {
  title: string;
  description?: string | null;
  version: string;
  date: string;
  authors: { name: string; orcid?: string | null }[];
  license?: string | null;
  repository?: string | null;
}

export function describedToRecord(d: DescribedFields): Partial<CitationRecord> {
  return {
    title: d.title, abstract: d.description ?? undefined, version: d.version, date: d.date,
    year: d.date.slice(0, 4), authors: d.authors.map((a) => a.name), license: d.license ?? undefined, url: d.repository ?? undefined,
  };
}

/** One `[[model]]` of the per-model export manifest (`model-repos.toml` in the publishing folder, branch
 *  `model-export`), joined with its `[defaults]`: `owner`, `version`, `year`, `authors`. Its
 *  repository is `repository`, else `https://github.com/<owner>/<name>`. */
export interface ManifestEntry {
  name: string;
  title: string;
  description?: string;
  owner?: string;
  version?: string;
  year?: number;
  authors?: string[];
  license_spdx?: string;
  /** Overrides the address made from `owner` and `name`. */
  repository?: string;
}

export function manifestToRecord(e: ManifestEntry): Partial<CitationRecord> {
  return {
    title: e.title, abstract: e.description, version: e.version, year: e.year, authors: e.authors,
    license: e.license_spdx, url: e.repository ?? (e.owner ? `https://github.com/${e.owner}/${e.name}` : undefined),
  };
}

// ---- writing the record back into the Info tab ------------------------------------------------------

/** The "How to cite" line for a record, in the form the research models use. `tail` carries over
 *  what the old line said after the repository, such as the CoMSES Net address. */
export function howToCiteLine(r: CitationRecord, tail = ""): string {
  const authors = apaAuthors(r.authors);
  let line = `${authors} (${String(r.year).trim()}). *${oneLine(r.title)}*`;
  if (r.version.trim()) line += ` (version ${r.version.trim()})`;
  line += " [NetLogo model].";
  if (r.url.trim()) line += ` GitHub: ${r.url.trim()}.`;
  if (r.doi?.trim()) line += ` doi:${normalizeDoi(r.doi)}.`;
  if (tail) line += ` ${tail}${tail.endsWith(".") ? "" : "."}`;
  return line;
}

/** Replaces the reference line in the Info's "How to cite" section (adds the section at the end when
 *  there is none). Everything else in the Info stays as it was. */
export function replaceHowToCite(info: string, r: CitationRecord): string {
  const eol = info.includes("\r\n") ? "\r\n" : "\n";
  const lines = info.split(/\r?\n/);
  const at = lines.findIndex((l) => HEADING.test(l.trim()));
  if (at < 0) return `${info.replace(/\s+$/, "")}${eol}${eol}## HOW TO CITE${eol}${eol}${howToCiteLine(r)}${eol}`;
  let end = lines.length;
  for (let i = at + 1; i < lines.length; i++) if (ANY_HEADING.test(lines[i].trim())) { end = i; break; }
  const idx = lines.findIndex((l, i) => i > at && i < end && /\(\d{4}[a-z]?\)/.test(l));
  if (idx < 0) { lines.splice(at + 1, 0, "", howToCiteLine(r)); return lines.join(eol); }
  const old = lines[idx];
  const comses = /CoMSES Net:\s*(<[^>]*>|\([^)]*\)|\S+)/i.exec(old);
  lines[idx] = howToCiteLine(r, comses ? `CoMSES Net: ${comses[1]}` : "");
  return lines.join(eol);
}
