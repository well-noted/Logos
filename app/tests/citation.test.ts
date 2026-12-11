// Citation export (src/citation/format.ts): the three formats are read back with small strict parsers of
// their own, so every field is checked, not only that something was written.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  type CitationRecord, apaAuthors, bibEscape, chooseRecord, citeKey, copyrightYear, describedToRecord, fileName, gaps,
  howToCiteLine, licenseFromInfo, manifestToRecord, normalizeDoi, parseAuthorList, parseHowToCite, problems,
  replaceHowToCite, splitAuthor, toBibtex, toCff, toRis, render,
} from "../src/citation/format";

const full: CitationRecord = {
  authors: ["Rivera, Alex", "José Müller", "de Souza, Maria"],
  title: "Wolf Sheep Predation sample: Example County",
  year: 2026, version: "1.0.0", url: "https://github.com/well-noted/wolf-sheep-abm", doi: "https://doi.org/10.5281/zenodo.123",
  publisher: "CoMSES Net", license: "GPL-3.0-or-later", abstract: "Farmers, wind & drought:\n50% of land.", date: "2026-12-06",
};

// ---- strict readers -----------------------------------------------------------------------------

const MACRO_ACCENT: Record<string, string> = { "`": "̀", "'": "́", "^": "̂", "~": "̃", '"': "̈", c: "̧", v: "̌", r: "̊", "=": "̄", ".": "̇", H: "̋", k: "̨", u: "̆" };
const MACRO_LETTER: Record<string, string> = { o: "ø", O: "Ø", ss: "ß", ae: "æ", AE: "Æ", oe: "œ", OE: "Œ", l: "ł", L: "Ł", i: "ı", dh: "ð", DH: "Ð", th: "þ", TH: "Þ" };

/** The inverse of bibEscape. Throws on anything it doesn't know, so a stray raw special fails. */
function bibUnescape(v: string): string {
  let out = "";
  for (let i = 0; i < v.length; ) {
    const c = v[i];
    if (c === "\\") {
      const rest = v.slice(i);
      let m: RegExpExecArray | null;
      if ((m = /^\\(textbackslash|textasciitilde|textasciicircum)\{\}/.exec(rest))) { out += { textbackslash: "\\", textasciitilde: "~", textasciicircum: "^" }[m[1]]; i += m[0].length; continue; }
      if ((m = /^\\([{}&%$#_])/.exec(rest))) { out += m[1]; i += 2; continue; }
      throw new Error(`bare backslash at ${i} in ${v}`);
    }
    if (c === "{") {
      const close = v.indexOf("}", i);
      const inner = v.slice(i + 1, v.indexOf("}", i) );
      let m: RegExpExecArray | null;
      // {\'e}  {\'{\i}}  {\c c}  {\o}
      if ((m = /^\{\\([`'^~"=.])\{\\([ij])\}\}/.exec(v.slice(i)))) { out += (m[2] === "i" ? "i" : "j") + MACRO_ACCENT[m[1]]; i += m[0].length; continue; }
      if ((m = /^\{\\([`'^~"=.])(\p{L})\}/u.exec(v.slice(i)))) { out += m[2] + MACRO_ACCENT[m[1]]; i += m[0].length; continue; }
      if ((m = /^\{\\([cvrHku]) (\\?\p{L})\}/u.exec(v.slice(i)))) { out += (m[2] === "\\i" ? "i" : m[2]) + MACRO_ACCENT[m[1]]; i += m[0].length; continue; }
      if ((m = /^\{\\([A-Za-z]+)\}/.exec(v.slice(i))) && MACRO_LETTER[m[1]]) { out += MACRO_LETTER[m[1]]; i += m[0].length; continue; }
      throw new Error(`unknown brace group {${inner}} (${close}) in ${v}`);
    }
    if (/[&%$#_~^}]/.test(c) && c !== "~") throw new Error(`raw ${c} in ${v}`);
    out += c === "~" ? " " : c;
    i++;
  }
  return out.replace(/``/g, "“").replace(/''/g, "”").replace(/---/g, "—").replace(/--/g, "–").normalize("NFC");
}

/** A strict reader of one `@type{key, field = {value}, ...}` entry. */
function parseBib(text: string): { type: string; key: string; fields: Record<string, string> } {
  const head = /^@([a-z]+)\{([A-Za-z0-9:_-]+),\n/.exec(text);
  assert.ok(head, `entry head in ${text}`);
  assert.ok(text.endsWith("\n}\n"), "closes with a brace on its own line");
  const fields: Record<string, string> = {};
  let i = head[0].length;
  const end = text.length - 2;
  while (i < end) {
    const f = /^ {2}([a-z]+)\s*= \{/.exec(text.slice(i));
    assert.ok(f, `field at ${i}: ${text.slice(i, i + 30)}`);
    i += f[0].length;
    let depth = 1, j = i;
    for (; j < end && depth > 0; j++) {
      if (text[j] === "\\") { j++; continue; }
      if (text[j] === "{") depth++;
      if (text[j] === "}") depth--;
    }
    assert.equal(depth, 0, `balanced braces in ${f[1]}`);
    assert.ok(!(f[1] in fields), `duplicate field ${f[1]}`);
    fields[f[1]] = text.slice(i, j - 1);
    i = j;
    assert.match(text.slice(i), /^,?\n/);
    i += text[i] === "," ? 2 : 1;
  }
  return { type: head[1], key: head[2], fields };
}

function parseRis(text: string): [string, string][] {
  assert.ok(text.endsWith("\r\n"), "CRLF line ends");
  const lines = text.slice(0, -2).split("\r\n");
  const out = lines.map((l): [string, string] => {
    const m = /^([A-Z][A-Z0-9])  - ?(.*)$/.exec(l);
    assert.ok(m, `RIS line ${JSON.stringify(l)}`);
    return [m[1], m[2]];
  });
  assert.deepEqual(out[0], ["TY", "COMP"]);
  assert.deepEqual(out[out.length - 1], ["ER", ""]);
  return out;
}

/** A strict reader of the CFF subset the writer produces: `key: scalar` and one list of maps. */
function parseCff(text: string): { top: Record<string, string>; authors: Record<string, string>[] } {
  const top: Record<string, string> = {};
  const authors: Record<string, string>[] = [];
  let inAuthors = false;
  let lastKey = "";
  const scalar = (s: string) => (s.startsWith('"') ? (JSON.parse(s) as string) : s);
  assert.ok(text.endsWith("\n"));
  for (const line of text.slice(0, -1).split("\n")) {
    if (line.startsWith("#")) continue;
    let m: RegExpExecArray | null;
    if (inAuthors && (m = /^ {2}- ([a-z-]+): (.*)$/.exec(line))) { authors.push({ [m[1]]: scalar(m[2]) }); continue; }
    if (inAuthors && (m = /^ {4}([a-z-]+): (.*)$/.exec(line))) { authors[authors.length - 1][m[1]] = scalar(m[2]); continue; }
    if (/^ {2}- "/.test(line) && lastKey) { top[lastKey] += `|${scalar(line.slice(4))}`; continue; }
    m = /^([a-z-]+):(?: (.*))?$/.exec(line);
    assert.ok(m, `CFF line ${JSON.stringify(line)}`);
    lastKey = m[1];
    assert.ok(!(m[1] in top), `duplicate key ${m[1]}`);
    if (m[1] === "authors") { assert.equal(m[2], undefined); inAuthors = true; continue; }
    inAuthors = false;
    top[m[1]] = m[2] === undefined ? "" : scalar(m[2]);
  }
  return { top, authors };
}

// ---- names, keys, small pieces -----------------------------------------------------------------

test("names split both ways, and a single word is a family name", () => {
  assert.deepEqual(splitAuthor("Rivera, A."), { family: "Rivera", given: "A." });
  assert.deepEqual(splitAuthor("Alex Rivera"), { family: "Rivera", given: "Alex" });
  assert.deepEqual(splitAuthor("  Wilensky "), { family: "Wilensky", given: "" });
  assert.equal(apaAuthors(["Rivera, Alex", "Anne-Marie Smith", "de Souza, M."]), "Rivera, A., Smith, A.-M., and de Souza, M.");
  assert.equal(apaAuthors(["Rivera, Alex"]), "Rivera, A.");
});

test("the key is stable: author, year, first two significant title words", () => {
  assert.equal(citeKey({ authors: ["Rivera, Alex"], year: 2026, title: "Wolf Sheep Predation sample: Example County" }), "rivera2026wolfsheep");
  assert.equal(citeKey({ authors: ["Alex Rivera"], year: 2026, title: "Predator Prey" }), "rivera2026predatorprey");
  assert.equal(citeKey({ authors: ["Zoë Ørsted"], year: "2027", title: "The Hawk's Ridge canal irrigation model" }), "orsted2027hawksridge");
  assert.equal(citeKey({ authors: [], year: 2026, title: "" }), "2026");
});

test("DOIs are normalized from links and prefixes", () => {
  for (const d of ["10.5281/zenodo.1", "doi:10.5281/zenodo.1", "https://doi.org/10.5281/zenodo.1", " http://dx.doi.org/10.5281/zenodo.1. "])
    assert.equal(normalizeDoi(d), "10.5281/zenodo.1");
});

// ---- BibTeX ------------------------------------------------------------------------------------

test("BibTeX escapes braces, ampersands, accents and the rest, and reads back to every field", () => {
  const r: CitationRecord = {
    ...full,
    title: "Wind & drought {50%} in the O'odham_land: a~b #1 \\ ^ $5 — “Łódź” naïve Zoë",
    abstract: "Farmers, wind & drought:\n50% of land. Çağlar’s café, Ångström.",
  };
  const bib = toBibtex(r);
  assert.doesNotMatch(bib, /[^\x00-\x7F]/, "pure ASCII for classic BibTeX");
  const e = parseBib(bib);
  assert.equal(e.type, "software");
  assert.equal(e.key, "rivera2026winddrought");
  assert.equal(e.fields.author, bibEscape("Rivera, Alex") + " and " + bibEscape("Müller, José") + " and " + bibEscape("de Souza, Maria"));
  assert.deepEqual(e.fields.author.split(" and ").map(bibUnescape), ["Rivera, Alex", "Müller, José", "de Souza, Maria"]);
  assert.equal(bibUnescape(e.fields.title.slice(1, -1)), r.title.replace("—", "—").replace("“", "“").replace("”", "”"));
  assert.ok(e.fields.title.startsWith("{") && e.fields.title.endsWith("}"), "title braced against case changes");
  assert.equal(e.fields.year, "2026");
  assert.equal(e.fields.version, "1.0.0");
  assert.equal(e.fields.url, "https://github.com/well-noted/wolf-sheep-abm");
  assert.equal(e.fields.doi, "10.5281/zenodo.123");
  assert.equal(e.fields.publisher, "CoMSES Net");
  assert.equal(e.fields.license, "GPL-3.0-or-later");
  assert.equal(e.fields.date, "2026-12-06");
  assert.equal(bibUnescape(e.fields.abstract), "Farmers, wind & drought: 50% of land. Çağlar’s café, Ångström.".replace("’", "'"));
});

test("BibTeX accents are the control sequences BibTeX knows", () => {
  assert.equal(bibEscape("é ö ñ ç š å í ø ß ł"), "{\\'e} {\\\"o} {\\~n} {\\c c} {\\v s} {\\r a} {\\'{\\i}} {\\o} {\\ss} {\\l}");
  assert.equal(bibEscape("Fish & Chips_100%"), "Fish \\& Chips\\_100\\%");
  assert.equal(bibEscape("{x}"), "\\{x\\}");
});

test("BibTeX URLs keep their characters except % and #", () => {
  const e = parseBib(toBibtex({ ...full, url: "https://example.org/a_b&c=1%20x#top" }));
  assert.equal(e.fields.url, "https://example.org/a_b&c=1\\%20x\\#top");
});

test("BibTeX leaves out what the record lacks", () => {
  const e = parseBib(toBibtex({ authors: ["Alex Rivera"], title: "T", year: 2026, version: "", url: "" }));
  assert.deepEqual(Object.keys(e.fields), ["author", "title", "year"]);
});

// ---- RIS -----------------------------------------------------------------------------------------

test("RIS has TY - COMP, one AU per author, and every field", () => {
  const ris = parseRis(toRis(full));
  const get = (t: string) => ris.filter(([k]) => k === t).map(([, v]) => v);
  assert.deepEqual(get("AU"), ["Rivera, Alex", "Müller, José", "de Souza, Maria"]);
  assert.deepEqual(get("TI"), [full.title]);
  assert.deepEqual(get("PY"), ["2026"]);
  assert.deepEqual(get("DA"), ["2026/12/06"]);
  assert.deepEqual(get("ET"), ["1.0.0"]);
  assert.deepEqual(get("PB"), ["CoMSES Net"]);
  assert.deepEqual(get("UR"), [full.url]);
  assert.deepEqual(get("DO"), ["10.5281/zenodo.123"]);
  assert.deepEqual(get("AB"), ["Farmers, wind & drought: 50% of land."]);
  assert.deepEqual(get("N1"), ["License: GPL-3.0-or-later"]);
  assert.equal(ris.length, 1 + 3 + 9 + 1);
});

// ---- CFF -----------------------------------------------------------------------------------------

test("CFF 1.2.0 has its required keys and every field, with names split", () => {
  const { top, authors } = parseCff(toCff(full));
  assert.equal(top["cff-version"], "1.2.0");
  assert.equal(top.type, "software");
  assert.match(top.message, /please cite/);
  assert.equal(top.title, full.title);
  assert.equal(top.version, "1.0.0");
  assert.match(top["date-released"], /^\d{4}-\d{2}-\d{2}$/);
  assert.equal(top["date-released"], "2026-12-06");
  assert.equal(top.url, full.url);
  assert.equal(top.doi, "10.5281/zenodo.123");
  assert.equal(top.license, "GPL-3.0-or-later");
  assert.equal(top.abstract, "Farmers, wind & drought: 50% of land.");
  assert.deepEqual(authors, [
    { "family-names": "Rivera", "given-names": "Alex" },
    { "family-names": "Müller", "given-names": "José" },
    { "family-names": "de Souza", "given-names": "Maria" },
  ]);
});

test("CFF quotes what YAML would trip over, and drops a license that isn't an SPDX id", () => {
  const nasty = { ...full, title: 'Colons: "quotes", # hash, - dash, \\ slash', license: "Creative Commons by NC", authors: ["Wilensky"] };
  const { top, authors } = parseCff(toCff(nasty));
  assert.equal(top.title, nasty.title);
  assert.equal(top.license, undefined);
  assert.deepEqual(authors, [{ name: "Wilensky" }]);
  assert.equal(parseCff(toCff({ ...full, license: "https://www.gnu.org/licenses/gpl-3.0.html" })).top["license-url"], "https://www.gnu.org/licenses/gpl-3.0.html");
});

test("CFF takes alternatives as a list and leaves a conjunction out", () => {
  assert.equal(parseCff(toCff({ ...full, license: "MIT OR Apache-2.0" })).top.license, "|MIT|Apache-2.0");
  assert.equal(parseCff(toCff({ ...full, license: "MIT AND GPL-3.0-only" })).top.license, undefined);
});

test("file names, and what stops an export or is only a gap", () => {
  assert.equal(fileName("bibtex", full), "rivera2026wolfsheep.bib");
  assert.equal(fileName("ris", full), "rivera2026wolfsheep.ris");
  assert.equal(fileName("cff", full), "CITATION.cff");
  assert.deepEqual(problems({ authors: [" "], title: "", year: "", version: "", url: "" }), ["authors", "title", "year"]);
  assert.deepEqual(gaps({ authors: ["A"], title: "T", year: 2026, version: "", url: "" }), ["version", "url"]);
  assert.deepEqual(gaps({ ...full, url: "", doi: "10.1/x" }), []);
});

// ---- reading the Info tab: the real models' text ------------------------------------------------------

const PREDATOR_PREY = `## HOW TO CITE

Rivera, A. (2026). *Predator Prey* (version 1.0) [NetLogo model]. GitHub: (repository URL, to come). CoMSES Net: (URL, to come).

## CREDITS AND REFERENCES

Madsen, A. E. (2026). Increased demographic turnover. *Science* 394(6825), 792-798. doi:10.1126/science.aef6714

## COPYRIGHT AND LICENSE

Copyright 2026 Alex Rivera.

The model is released under the GNU General Public License, version 3 or (at your option) any later version. The data keep their own license, CC0 (see Data).
`;

const DUST = `# HOW TO CITE

Rivera, A. (2026). *Wolf Sheep Predation sample: Example County* (version to come) [NetLogo model]. GitHub: <repository URL, to come>. CoMSES Net: <URL, to come>.
`;

const SEDAV = `## How to cite

Rivera, A. (2026). *Hawk's Ridge canal irrigation model* (version 1) [NetLogo model]. GitHub: <repository URL, to come>. CoMSES Net: <URL, to come>.

## Credits and references
`;

const WOLF = `## HOW TO CITE

If you mention this model or the NetLogo software in a publication, we ask that you include the citations below.

For the model itself:

* Wilensky, U. (1997).  NetLogo Wolf Sheep Predation model.  http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation.  Center for Connected Learning and Computer-Based Modeling, Northwestern University, Evanston, IL.

## COPYRIGHT AND LICENSE

This work is licensed under the Creative Commons Attribution-NonCommercial-ShareAlike 3.0 License.
`;

test("Predator Prey: the How to cite line gives authors, title, year and version; the address is still to come", () => {
  const p = parseHowToCite(PREDATOR_PREY);
  assert.equal(p.heading, true);
  assert.deepEqual(p.record, { year: 2026, authors: ["Rivera, A."], title: "Predator Prey", version: "1.0" });
  assert.deepEqual(p.placeholders, ["url"]);
  assert.equal(licenseFromInfo(PREDATOR_PREY), "GPL-3.0-or-later");
  assert.equal(copyrightYear(PREDATOR_PREY), 2026);
});

test("Wolf Sheep and Hawk's Ridge: placeholders are not values", () => {
  const d = parseHowToCite(DUST);
  assert.deepEqual(d.record, { year: 2026, authors: ["Rivera, A."], title: "Wolf Sheep Predation sample: Example County" });
  assert.deepEqual(d.placeholders, ["version", "url"]);
  const s = parseHowToCite(SEDAV);
  assert.equal(s.record.title, "Hawk's Ridge canal irrigation model");
  assert.equal(s.record.version, "1");
});

test("NetLogo's own library style is read too: plain title, address, no version", () => {
  const p = parseHowToCite(WOLF);
  assert.deepEqual(p.record, { year: 1997, authors: ["Wilensky, U."], title: "NetLogo Wolf Sheep Predation model", url: "http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation" });
  assert.equal(licenseFromInfo(WOLF), "CC-BY-NC-SA-3.0");
});

test("author lists: initials, 'and', families with particles, full names", () => {
  assert.deepEqual(parseAuthorList("Madsen, A. E., Pushpakumara, T. V., Weerakoon, D. K., and de Souza, M."),
    ["Madsen, A. E.", "Pushpakumara, T. V.", "Weerakoon, D. K.", "de Souza, M."]);
  assert.deepEqual(parseAuthorList("Rivera, Alex and Smith, Jane"), ["Rivera, Alex", "Smith, Jane"]);
  assert.deepEqual(parseAuthorList("Alex Rivera and Jane Smith"), ["Alex Rivera", "Jane Smith"]);
  assert.deepEqual(parseAuthorList("Madsen, A. E., et al."), ["Madsen, A. E."]);
  assert.deepEqual(parseAuthorList("Northwestern University"), ["Northwestern University"]);
});

test("no heading, or a heading with no reference line", () => {
  assert.deepEqual(parseHowToCite("## WHAT IS IT?\n\nText."), { heading: false, line: null, record: {}, placeholders: [] });
  assert.equal(parseHowToCite("## HOW TO CITE\n\nAsk the author.\n").line, null);
  assert.equal(parseHowToCite("## HOW TO CITE\n\nAsk the author.\n").heading, true);
});

test("a DOI and a repository in the line are read", () => {
  const p = parseHowToCite("## HOW TO CITE\n\nSmith, J., and Rivera, A. (2027). *Herds* (version 2.1.0) [NetLogo model]. GitHub: https://github.com/well-noted/herds-abm. doi:10.5281/zenodo.9.\n");
  assert.deepEqual(p.record, { year: 2027, authors: ["Smith, J.", "Rivera, A."], title: "Herds", version: "2.1.0", url: "https://github.com/well-noted/herds-abm", doi: "10.5281/zenodo.9" });
  assert.deepEqual(p.placeholders, []);
});

// ---- choosing the record -----------------------------------------------------------------------

test("Predator Prey: what is chosen, from where, and what is assumed", () => {
  const c = chooseRecord({ info: PREDATOR_PREY, name: "predator-prey.nlogox", today: "2026-11-26" });
  assert.deepEqual(c.record, {
    authors: ["Rivera, A."], title: "Predator Prey", year: 2026, version: "1.0", url: "", license: "GPL-3.0-or-later", date: "2026-11-26",
  });
  assert.equal(c.from.title, "the Info tab's How to cite");
  assert.equal(c.from.license, "the Info tab");
  assert.deepEqual(c.assumed, ["date"]);
  assert.deepEqual(problems(c.record), []);
  assert.deepEqual(gaps(c.record), ["url"]);
});

test("Wolf Sheep: version is assumed 1.0.0; typed values and the declared description win in order", () => {
  const base = { info: DUST, name: "wolf-sheep-native.nlogox", today: "2026-11-26" };
  const c = chooseRecord(base);
  assert.equal(c.record.version, "1.0.0");
  assert.ok(c.assumed.includes("version"));
  const declared = chooseRecord({ ...base, declared: manifestToRecord({ name: "wolf-sheep-abm", title: "Wolf Sheep (manifest)", owner: "well-noted", version: "1.0.0", year: 2026, authors: ["Alex Rivera"], license_spdx: "GPL-3.0-or-later" }) });
  assert.equal(declared.record.url, "https://github.com/well-noted/wolf-sheep-abm");
  assert.equal(declared.record.title, "Wolf Sheep (manifest)");
  assert.deepEqual(declared.record.authors, ["Alex Rivera"]);
  const typed = chooseRecord({ ...base, declared: { url: "https://a" }, edited: { url: "https://b" } });
  assert.equal(typed.record.url, "https://b");
  assert.equal(typed.from.url, "typed in the dialog");
});

test("an Info with nothing falls back to the file name and today", () => {
  const c = chooseRecord({ info: "", name: "my_model.nlogox", today: "2026-11-26" });
  assert.equal(c.record.title, "My Model");
  assert.equal(c.record.year, "2026");
  assert.equal(c.record.version, "");
  assert.deepEqual(problems(c.record), ["authors"]);
});

test("the publish description maps to a record", () => {
  const r = describedToRecord({ title: "T", description: "D", version: "1.2.3", date: "2027-01-02", authors: [{ name: "Ada Lovelace" }], license: "MIT", repository: "https://github.com/x/y" });
  assert.deepEqual(r, { title: "T", abstract: "D", version: "1.2.3", date: "2027-01-02", year: "2027", authors: ["Ada Lovelace"], license: "MIT", url: "https://github.com/x/y" });
});

// ---- writing the record back into the Info -------------------------------------------------------

test("the How to cite line round-trips through its own parser", () => {
  const r: CitationRecord = { authors: ["Rivera, Alex", "de Souza, Maria"], title: "Predator Prey", year: 2026, version: "1.0.0", url: "https://github.com/well-noted/predator-prey-abm", doi: "10.5281/zenodo.5", license: "MIT" };
  const line = howToCiteLine(r);
  assert.equal(line, "Rivera, A., and de Souza, M. (2026). *Predator Prey* (version 1.0.0) [NetLogo model]. GitHub: https://github.com/well-noted/predator-prey-abm. doi:10.5281/zenodo.5.");
  const p = parseHowToCite(`## HOW TO CITE\n\n${line}\n`);
  assert.deepEqual(p.record, { year: 2026, authors: ["Rivera, A.", "de Souza, M."], title: "Predator Prey", version: "1.0.0", url: r.url, doi: r.doi });
});

test("replacing the line keeps the rest of the Info, the CoMSES address, and the line ends", () => {
  const r: CitationRecord = { authors: ["Alex Rivera"], title: "Predator Prey", year: 2026, version: "1.0.0", url: "https://github.com/well-noted/e", };
  const withComses = PREDATOR_PREY.replace("(URL, to come)", "https://www.comses.net/codebase-release/abc/");
  const out = replaceHowToCite(withComses, r);
  assert.ok(out.includes("GitHub: https://github.com/well-noted/e. CoMSES Net: https://www.comses.net/codebase-release/abc/"));
  assert.equal(out.split("\n").length, PREDATOR_PREY.split("\n").length);
  assert.ok(out.includes("## CREDITS AND REFERENCES") && out.includes("Copyright 2026 Alex Rivera."));
  const crlf = replaceHowToCite(PREDATOR_PREY.replace(/\n/g, "\r\n"), r);
  assert.ok(!/[^\r]\n/.test(crlf), "CRLF kept");
  assert.ok(replaceHowToCite("## WHAT IS IT?\n\nText.\n", r).endsWith("## HOW TO CITE\n\nRivera, A. (2026). *Predator Prey* (version 1.0.0) [NetLogo model]. GitHub: https://github.com/well-noted/e.\n"));
  assert.ok(replaceHowToCite("## HOW TO CITE\n\nAsk the author.\n", r).includes("## HOW TO CITE\n\nRivera, A. (2026)."));
});

// ---- edge cases in author names ----------------------------------------------------------------

test("odd given names don't crash the initials, so Write into Info can't throw", () => {
  assert.equal(apaAuthors(["Smith, J.-"]), "Smith, J.");
  assert.equal(apaAuthors(["Smith, Anne--Marie"]), "Smith, A.-M.");
  assert.equal(apaAuthors(["Smith, -"]), "Smith, ");
  assert.doesNotThrow(() => howToCiteLine({ authors: ["Smith, J.-", "Lee, -"], title: "T", year: 2026, version: "", url: "" }));
});

test("a field the person clears stays cleared; untouched fields still come from the Info", () => {
  const base = { info: PREDATOR_PREY, name: "e.nlogox", today: "2026-11-26" };
  const c = chooseRecord({ ...base, edited: { version: "", authors: [""], title: "" }, declared: { url: "https://a" } });
  assert.equal(c.record.version, "");
  assert.deepEqual(c.record.authors, [""]);
  assert.equal(c.record.title, "");
  assert.equal(c.record.url, "https://a");
  assert.equal(c.record.year, 2026);
  assert.deepEqual(problems(c.record), ["authors", "title"]);
  assert.ok(!c.assumed.includes("version") && !c.assumed.includes("title"));
  assert.equal(chooseRecord({ ...base, edited: { url: "" }, declared: { url: "https://a" } }).record.url, "");
});

test("a closing parenthesis after an address is not part of it, one inside it is", () => {
  const url = (t: string) => parseHowToCite(`## HOW TO CITE\n\nA, B. (2026). *T* (version 1) [NetLogo model]. ${t}\n`).record.url;
  assert.equal(url("GitHub: https://x/y)."), "https://x/y");
  assert.equal(url("(GitHub: https://x/y)."), "https://x/y");
  assert.equal(url("GitHub: <https://x/y>."), "https://x/y");
  assert.equal(url("GitHub: https://en.wikipedia.org/wiki/Foo_(bar)."), "https://en.wikipedia.org/wiki/Foo_(bar)");
});

// ---- blank and repeated authors ----------------------------------------------------------------

test("blank authors don't reach the Info line", () => {
  assert.equal(apaAuthors(["Rivera, Alex", "", "  "]), "Rivera, A.");
  assert.equal(apaAuthors(["Rivera, Alex", "", "Smith, Jane"]), "Rivera, A., and Smith, J.");
});

test("the release date and year are checked, and the message names them", () => {
  const ok = { ...full };
  assert.deepEqual(problems(ok), []);
  for (const d of ["Dec 6", "2026-13-01", "2026-02-30", "26-12-06", "2026/12/06"]) assert.deepEqual(problems({ ...ok, date: d }), ["date"], d);
  assert.deepEqual(problems({ ...ok, date: "" }), []);
  assert.deepEqual(problems({ ...ok, year: "202" }), ["year"]);
  assert.deepEqual(problems({ ...ok, year: "2026a" }), ["year"]);
});

test("an assumed release date stays out of BibTeX and RIS, and CFF keeps it", () => {
  const r = { ...full, date: "2026-11-26" };
  assert.ok(!toBibtex(r, { omitDate: true }).includes("date"));
  assert.ok(!parseRis(toRis(r, { omitDate: true })).some(([k]) => k === "DA"));
  assert.ok(toBibtex(r).includes("date      = {2026-11-26}"));
  assert.equal(parseCff(toCff(r)).top["date-released"], "2026-11-26");
  assert.ok(!render("bibtex", r, { omitDate: true }).includes("2026-11-26"));
});

test("one comma before a longer given name is one author", () => {
  assert.deepEqual(parseAuthorList("Smith, John Paul"), ["Smith, John Paul"]);
  assert.deepEqual(parseAuthorList("de Souza, Maria Kumar"), ["de Souza, Maria Kumar"]);
  assert.deepEqual(parseAuthorList("Alex Rivera, Jane Smith"), ["Alex Rivera", "Jane Smith"]);
  assert.deepEqual(parseAuthorList("Smith, J. P., and Lee, K."), ["Smith, J. P.", "Lee, K."]);
});

test("the whole CoMSES placeholder survives a rewrite", () => {
  const r: CitationRecord = { authors: ["Alex Rivera"], title: "E", year: 2026, version: "1.0.0", url: "https://github.com/well-noted/e" };
  const out = replaceHowToCite(PREDATOR_PREY, r);
  assert.ok(out.includes("CoMSES Net: (URL, to come)."), out);
  assert.ok(!out.includes("(URL, to come)).") && !out.includes("(URL, (URL"));
});
