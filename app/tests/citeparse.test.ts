// Importing references: BibTeX, RIS and CSL-JSON into one record, the References block in the
// Info text, the cite comments and the checks (docs/citations.md).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { decodeReferences, detectFormat, latexText, parseBibtex, parseCslJson, parseReferences, parseRis } from "../src/citation/parse";
import {
  blockEntries, checkCitations, citeWarnings, importSummary, mergeReferences, plainReference, shortCite, type Reference,
} from "../src/citation/record";
import { renderInfo } from "../src/info/markdown";

const sample = (n: string) => readFileSync(`tests/citation-samples/${n}`, "utf8");
const by = (r: { entries: Reference[] }, key: string) => r.entries.find((e) => e.key === key)!;

test("LaTeX accents and escapes become Unicode", () => {
  assert.equal(latexText('Bergstr{\\"o}m'), "Bergström");
  assert.equal(latexText("M{\\'e}ndez and Garc\\'{\\i}a"), "Méndez and García");
  assert.equal(latexText("{\\AA}ngstr{\\\"o}m \\& co."), "Ångström & co.");
  assert.equal(latexText("\\c{C}elik, \\v{S}koda, Stra{\\ss}e, \\o{}re"), "Çelik, Škoda, Straße, øre");
  assert.equal(latexText("pages 12--15"), "pages 12–15");
});

test("a Zotero-style BibTeX file: fields, authors, accents, a macro month, a quoted year", () => {
  const r = parseBibtex(sample("zotero.bib"));
  const m = by(r, "madsen_increased_2026");
  assert.equal(m.type, "article");
  assert.equal(m.year, "2026");
  assert.equal(m.pages, "792-798");
  assert.equal(m.doi, "10.1126/science.aef6714");
  assert.equal(m.authors.length, 5);
  assert.deepEqual(m.authors[4], { family: "de Souza", given: "Maria" });
  assert.equal(m.title, "Increased demographic turnover and isolation precede social fragmentation in Asian elephants");
  assert.equal(by(r, "blondel_fast_2008").year, "2008");
  assert.equal(by(r, "wilensky_netlogo_1999").type, "book");
  assert.equal(by(r, "wilensky_netlogo_1999").title, "NetLogo");
  assert.equal(by(r, "logos_2026").type, "software");
});

test("names: braced organization, 'and others', accents in the author list", () => {
  const b = by(parseBibtex(sample("zotero.bib")), "bergstrom_gotland_2020");
  assert.deepEqual(b.authors.map((a) => a.family), ["Bergström", "World Bank Group", "García-Méndez", "Müller"]);
  assert.equal(b.etAl, true);
  assert.equal(b.title, "Gotland's Röngu: a study of Méndez, García and Ångström & co.");
  assert.equal(shortCite(b), "Bergström et al. 2020");
});

test("a missing field is kept as it is: no year reads n.d.", () => {
  const r = parseBibtex(sample("zotero.bib"));
  const d = by(r, "no_year_note");
  assert.equal(d.year, undefined);
  assert.equal(shortCite(d), "Doe n.d.");
  assert.match(plainReference(d), /^Doe, J\. \(n\.d\.\)\. A web page without a date\./);
});

test("malformed, duplicate and unwanted entries are skipped with a message and the rest still import", () => {
  const r = parseBibtex(sample("zotero.bib"));
  const keys = r.entries.map((e) => e.key);
  assert.ok(keys.includes("logos_2026") && keys.includes("macro_use"), "entries after the broken one are read");
  assert.ok(!keys.includes("broken_entry"));
  assert.ok(r.skipped.some((s) => /broken_entry/.test(s.where) && /unbalanced|cut off/.test(s.why)));
  assert.ok(r.skipped.some((s) => /already used/.test(s.why)));
  assert.equal(by(r, "madsen_increased_2026").year, "2026", "the first of a duplicated key is kept");
  assert.equal(r.entries.length, 7);
});

test("@string is ignored with a note, a macro and a concatenation read as text", () => {
  const r = parseBibtex(sample("zotero.bib"));
  assert.ok(r.notes.some((n) => /@string/.test(n) && /sci/.test(n)));
  const m = by(r, "macro_use");
  assert.equal(m.container, "sci");
  assert.equal(m.year, "2019");
});

test("garbage never throws: empty, binary, lone @, unclosed braces", () => {
  for (const t of ["", "@", "@article", "@article{", "@article{k,", "@article{k, title={x", "{{{{", "\u0000\u0001@@@{{", "@comment{ never ends"]) {
    const r = parseBibtex(t);
    assert.ok(Array.isArray(r.entries) && Array.isArray(r.skipped));
  }
});

test("a very large file is read in linear time, with every entry", () => {
  const one = (i: number) => `@article{k${i},\n  title = {Title ${i} {with} nested {braces {here}}},\n  author = {Family${i}, Given and Other, A.},\n  year = {${2000 + (i % 25)}},\n  journal = {J}\n}\n\n`;
  const big = Array.from({ length: 20000 }, (_, i) => one(i)).join("") + "@article{broken, title = {x\n" + one(99999);
  const t0 = Date.now();
  const r = parseBibtex(big);
  assert.equal(r.entries.length, 20001);
  assert.equal(r.skipped.length, 1);
  assert.ok(Date.now() - t0 < 5000, `took ${Date.now() - t0} ms`);
});

test("a Mendeley-style RIS file: authors, pages, wrapped title, dates, generated keys", () => {
  const r = parseRis(sample("mendeley.ris"));
  assert.equal(r.entries.length, 4);
  const [a, b, c, d] = r.entries;
  assert.equal(a.key, "mccomb2001");
  assert.equal(a.pages, "491-494");
  assert.equal(a.year, "2001");
  assert.equal(a.authors.length, 5);
  assert.deepEqual(a.authors[0], { family: "McComb", given: "Karen" });
  assert.equal(a.container, "Science");
  assert.equal(b.title, "Leadership in elephants: the adaptive value of age");
  assert.equal(b.container, "Proceedings of the Royal Society B: Biological Sciences");
  assert.equal(b.key, "mccomb2011");
  assert.equal(c.type, "book");
  assert.equal(c.authors[0].family, "García-Méndez");
  assert.equal(d.type, "chapter");
  assert.equal(d.authors.length, 0);
  assert.equal(shortCite(d), "A chapter with n.d.");
  assert.equal(r.skipped.length, 2);
  assert.ok(r.skipped.some((s) => /no title/.test(s.why)) && r.skipped.some((s) => /no ER/.test(s.why)));
});

test("RIS keys that collide get a letter", () => {
  const ris = "TY  - JOUR\nAU  - Roe, R.\nT1  - One\nPY  - 2000\nER  - \nTY  - JOUR\nAU  - Roe, R.\nT1  - Two\nPY  - 2000\nER  - \n";
  assert.deepEqual(parseRis(ris).entries.map((e) => e.key), ["roe2000", "roe2000a"]);
});

test("CSL-JSON: Zotero's and Mendeley's shapes, date-parts, literal names, bad items skipped", () => {
  const json = JSON.stringify([
    { id: "madsen2026", type: "article-journal", title: "T", author: [{ family: "Madsen", given: "A. E." }, { literal: "The Consortium" }],
      issued: { "date-parts": [[2026, 10]] }, "container-title": "Science", volume: "394", issue: 6825, page: "792–798", DOI: "https://doi.org/10.1/x" },
    { id: "madsen2026", type: "book", title: "Dup" },
    { id: "x", title: 5 },
    "nonsense",
    { type: "software", title: "No id", author: [{ family: "Rivera" }], issued: { "date-parts": [["2026"]] } },
  ]);
  const r = parseCslJson(json);
  assert.equal(r.entries.length, 2);
  const m = r.entries[0];
  assert.equal(m.year, "2026");
  assert.equal(m.pages, "792-798");
  assert.equal(m.doi, "10.1/x");
  assert.equal(m.issue, "6825");
  assert.deepEqual(m.authors[1], { family: "The Consortium" });
  assert.equal(r.entries[1].key, "rivera2026");
  assert.equal(r.skipped.length, 3);
  assert.ok(parseCslJson("{not json").skipped[0].why.includes("not valid JSON"));
  assert.equal(parseCslJson('{"items":[{"id":"a","title":"A"}]}').entries.length, 1);
});

test("the format is found from the text, and anything else is refused with a message", () => {
  assert.equal(detectFormat(sample("zotero.bib")), "bibtex");
  assert.equal(detectFormat(sample("mendeley.ris")), "ris");
  assert.equal(detectFormat("  [ ]"), "csl-json");
  assert.equal(detectFormat("hello"), null);
  const r = parseReferences("hello");
  assert.equal(r.entries.length, 0);
  assert.match(r.skipped[0].why, /not BibTeX, RIS or CSL-JSON/);
  assert.equal(parseReferences(sample("zotero.bib")).format, "bibtex");
});

const info = "## WHAT IS IT?\n\nCommunities form (Madsen et al. 2026) <!--cite: madsen_increased_2026-->, as found before (Blondel et al. 2008) <!--cite: blondel_fast_2008, nokey-->.\n";

test("importing writes a References block at the end, again replaces it, and keeps other text", () => {
  const first = mergeReferences(info, parseBibtex(sample("zotero.bib")).entries);
  assert.equal(first.added, 7);
  assert.match(first.info, /^## WHAT IS IT\?/);
  assert.match(first.info, /\n## REFERENCES\n\n<!--references:begin-->\n- /);
  assert.equal(blockEntries(first.info).entries.length, 7);
  const again = mergeReferences(first.info, parseBibtex(sample("zotero.bib")).entries);
  assert.equal(again.added, 0);
  assert.equal(again.unchanged, 7);
  assert.equal(again.info, first.info, "importing the same file twice changes nothing");
  const changed = mergeReferences(first.info, [{ ...by(parseBibtex(sample("zotero.bib")), "logos_2026"), year: "2027" }]);
  assert.equal(changed.updated, 1);
  assert.equal(blockEntries(changed.info).entries.length, 7);
});

test("an author's own marker lines decide where the block goes", () => {
  const own = "A\n\n### Sources\n\n<!--references:begin-->\n<!--references:end-->\n\n## COPYRIGHT\nB";
  const r = mergeReferences(own, parseRis(sample("mendeley.ris")).entries);
  assert.ok(r.info.indexOf("### Sources") < r.info.indexOf("<!--references:begin-->"));
  assert.ok(r.info.indexOf("<!--references:end-->") < r.info.indexOf("## COPYRIGHT"));
  assert.equal(r.info.match(/## REFERENCES/g), null);
});

test("the block reads as plain text for NetLogo: visible lines, comments only for Logos, no '--' inside a comment", () => {
  const r = mergeReferences("", [{ ...by(parseBibtex(sample("zotero.bib")), "madsen_increased_2026"), title: "A--B --> C" }]);
  const line = r.info.split("\n").find((l) => l.startsWith("- "))!;
  assert.match(line, /^- Madsen, A\. E\., Pushpakumara, T\. V\., Weerathunga, U\. S\., Weerakoon, D\. K\., and de Souza, M\. \(2026\)\./);
  assert.match(line, /\*Science\* 394\(6825\), 792-798\. doi:10\.1126\/science\.aef6714 <!--ref:/);
  const comment = line.slice(line.indexOf("<!--ref:") + 4, line.lastIndexOf("-->"));
  assert.ok(!comment.includes("-->") && !comment.includes("--"), comment);
  assert.equal(blockEntries(r.info).entries[0].title, "A--B --> C");
});

test("the checks: cited keys missing, entries never cited, unreadable lines; a warning list only", () => {
  const withBlock = mergeReferences(info, parseBibtex(sample("zotero.bib")).entries).info;
  const c = checkCitations(withBlock);
  assert.deepEqual(c.missing, ["nokey"]);
  assert.ok(c.uncited.includes("wilensky_netlogo_1999") && !c.uncited.includes("madsen_increased_2026"));
  const w = citeWarnings(c);
  assert.match(w[0], /Cited but not in the References: nokey/);
  assert.match(w[1], /never cited: .*wilensky_netlogo_1999/);
  assert.deepEqual(citeWarnings(checkCitations("no references here")), []);
  const bad = withBlock.replace(/<!--ref:\{"key":"logos_2026".*?-->/, "<!--ref:{broken-->");
  assert.equal(checkCitations(bad).unreadable, 1);
  assert.equal(importSummary(3, 1, 0, [{ where: "x", why: "y" }]), "References: 3 added, 1 updated, 1 skipped.");
});

test("in the Info tab a cite comment is a button with the reference; the block's comments draw nothing", () => {
  const withBlock = mergeReferences(info, parseBibtex(sample("zotero.bib")).entries).info;
  const html = renderInfo(withBlock, () => false);
  assert.match(html, /\(Madsen et al\. 2026\)\s*<button type="button" class="info-cite" data-info-cite="madsen_increased_2026"/);
  assert.match(html, /title="Madsen, A\. E\., [^"]*\(2026\)\. Increased demographic turnover/);
  assert.match(html, /info-cite-broken" data-info-cite="nokey"/);
  assert.ok(!/&lt;!--/.test(html) && !html.includes("<!--"), "no comment text leaks into the page");
  assert.match(html, /<li>Madsen, A\. E\./);
  const plain = renderInfo("Text (A 2000) <!--cite: a-->", () => false);
  assert.match(plain, /info-cite-broken/);
});

test("an author list cut short in the source says so, whatever its length", () => {
  const r = parseBibtex("@article{k, author = {McComb, K. and others}, title = {T}, year = {2011}}");
  assert.equal(plainReference(r.entries[0]), "McComb, K., and others (2011). T.");
  assert.equal(shortCite(r.entries[0]), "McComb et al. 2011");
});

const wrap = (rec: string) => `<!--references:begin-->\n- x <!--ref:${rec}-->\n<!--references:end-->`;

test("a hostile record in the block is repaired or dropped and never throws anywhere", () => {
  const evil = [
    '{"key":"k","title":"t","authors":[null]}',
    '{"key":"k","title":"t","authors":[{"family":5},{"family":"Ok","given":7},"x",[]]}',
    '{"key":"k","title":"t","authors":[],"year":{"a":1},"doi":["x"],"type":"nonsense","__proto__":{"polluted":1},"constructor":5}',
    '{"key":"","title":"t","authors":[]}', '{"key":"k","title":5,"authors":[]}', '{"key":"k","title":"t","authors":{}}', "[1]", "null", "5",
  ];
  for (const rec of evil) {
    const info = wrap(rec);
    const { entries } = blockEntries(info);
    for (const e of entries) { plainReference(e); shortCite(e); }
    mergeReferences(info, []);
    checkCitations(info);
    renderInfo(info + "\n(A 1) <!--cite: k-->", () => false);
  }
  assert.deepEqual(blockEntries(wrap(evil[1])).entries[0].authors, [{ family: "Ok" }]);
  const third = blockEntries(wrap(evil[2])).entries[0];
  assert.equal(third.type, "misc");
  assert.equal(third.year, undefined);
  assert.equal(({} as { polluted?: number }).polluted, undefined);
});

test("block markers: a stray end before the block, a second block, keys with '--'", () => {
  const info = "text <!--references:end--> more\n\n" + mergeReferences("", parseRis(sample("mendeley.ris")).entries).info + "\n<!--references:begin-->\n<!--references:end-->\n";
  assert.equal(blockEntries(info).entries.length, 4);
  assert.ok(citeWarnings(checkCitations(info)).some((w) => /2 References blocks/.test(w)));
  assert.equal(blockEntries(mergeReferences(info, []).info).entries.length, 4);
  const r = parseBibtex("@article{a--b--, title = {T}, year = {2000}}");
  assert.equal(r.entries[0].key, "a-b");
  assert.equal(checkCitations(mergeReferences("(x) <!--cite: a--b-->", r.entries).info).missing.length, 0);
});

test("one broken BibTeX entry mid-line, or at the start, does not lose the entries after it", () => {
  const r = parseBibtex("@article{a, title={x @article{b, title = {Bee}, year = {2001}}\n@article{c, title = {Cee}}");
  assert.deepEqual(r.entries.map((e) => e.key), ["b", "c"]);
  assert.equal(r.skipped.length, 1);
  assert.deepEqual(parseBibtex("@article{a, title={x @misc{m, title={M}}").entries.map((e) => e.key), ["m"]);
});

test("references files: UTF-8, UTF-16 and Latin-1 are decoded, and a leading [ in RIS is not JSON", () => {
  assert.equal(decodeReferences(new TextEncoder().encode("AU  - García")).note, undefined);
  const latin = decodeReferences(new Uint8Array([...("AU  - Garc").split("").map((c) => c.charCodeAt(0)), 0xed, 0x61]));
  assert.equal(latin.text, "AU  - García");
  assert.match(latin.note ?? "", /Windows-1252/);
  const u16 = new Uint8Array([0xff, 0xfe, ...[..."TY  - JOUR"].flatMap((c) => [c.charCodeAt(0), 0])]);
  assert.equal(decodeReferences(u16).text.replace(/^﻿/, ""), "TY  - JOUR");
  assert.equal(detectFormat("[Note]\nTY  - JOUR\nT1  - x\nER  - "), "ris");
  assert.equal(detectFormat('[{"id":"a"}]'), "csl-json");
});

test("a title with U+2028 or a newline survives the block, and an unreadable line is kept on the next import", () => {
  const odd: Reference = { key: "odd", type: "misc", authors: [{ family: "Roe" }], title: "Line one two\nthree", year: "2000" };
  const m = mergeReferences("", [odd]);
  assert.equal(blockEntries(m.info).entries[0].title, odd.title);
  assert.equal(blockEntries(m.info).unreadable, 0);
  const edited = m.info.replace("<!--references:end-->", "- Hand-written line that Logos cannot read <!--ref:{broken-->\nJust a note\n<!--references:end-->");
  assert.equal(blockEntries(edited).unreadable, 1);
  const again = mergeReferences(edited, parseRis(sample("mendeley.ris")).entries);
  assert.match(again.info, /Hand-written line that Logos cannot read <!--ref:\{broken-->/);
  assert.match(again.info, /\nJust a note\n/);
  assert.equal(blockEntries(again.info).entries.length, 5);
});

test("only the first block is read, and a second one cites nothing", () => {
  const first = mergeReferences("(A 1) <!--cite: odd-->", [{ key: "odd", type: "misc", authors: [], title: "T" }]).info;
  const info = first + "\n```\n<!--references:begin-->\n(B 2) <!--cite: other-->\n<!--references:end-->\n```\n";
  const c = checkCitations(info);
  assert.deepEqual(c.missing, []);
  assert.equal(c.extraBlocks, 1);
});

test("RIS: 'Smith J' names, no leftover wrapped text after a skipped TY, a chapter keeps its book title as container", () => {
  const ris = "TY  - JOUR\nAU  - Smith J\nAU  - Lee, Kim\nT1  - First\nPY  - 2000\nER  - \n"
    + "TY  - JOUR\nT1  - Cut off\nTY  - JOUR\n  stray continuation\nT1  - Second\nPY  - 2001\nER  - \n"
    + "TY  - CHAP\nAU  - Roe, R.\nT1  - The chapter\nBT  - The Book\nPY  - 2002\nER  - \n";
  const r = parseRis(ris);
  assert.deepEqual(r.entries[0].authors, [{ family: "Smith", given: "J" }, { family: "Lee", given: "Kim" }]);
  const second = r.entries.find((e) => e.title === "Second")!;
  assert.ok(second);
  const ch = r.entries.find((e) => e.type === "chapter")!;
  assert.equal(ch.title, "The chapter");
  assert.equal(ch.container, "The Book");
  assert.ok(r.skipped.some((s) => /no ER/.test(s.why)));
});
