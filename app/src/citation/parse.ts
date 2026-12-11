// Reading reference files: BibTeX, RIS and CSL-JSON into the one record (record.ts).
// A malformed entry is skipped with a message and never stops the rest; nothing here touches
// the network.

import { cleanKey, type ParseResult, type Person, type RefType, type Reference, type Skipped } from "./record";

// ---- LaTeX text ------------------------------------------------------------------------------

const MARKS: Record<string, string> = {
  "`": "̀", "'": "́", "^": "̂", "~": "̃", "=": "̄", "u": "̆", ".": "̇",
  '"': "̈", "r": "̊", "H": "̋", "v": "̌", "c": "̧", "k": "̨",
};
const LETTERS: Record<string, string> = {
  ss: "ß", o: "ø", O: "Ø", l: "ł", L: "Ł", aa: "å", AA: "Å", ae: "æ", AE: "Æ", oe: "œ", OE: "Œ", i: "ı", j: "ȷ",
};

/** LaTeX accents and escapes as Unicode: `{\"o}`, `\'e`, `\c{c}`, `\ss`, `\&`; braces dropped. */
export function latexText(s: string): string {
  let t = s
    // \"o  \'{e}  {\v s}  \c{c}
    .replace(/\\([`'^~="\.])\s*(?:\{\s*(\\?[\p{L}])\s*\}|(\\?[\p{L}]))/gu, (_m, a: string, b?: string, c?: string) =>
      accent(a, b ?? c ?? ""))
    .replace(/\\([uvrHck])(?:\s*\{\s*(\\?[\p{L}])\s*\}|\s+([\p{L}]))/gu, (_m, a: string, b?: string, c?: string) =>
      accent(a, b ?? c ?? ""))
    .replace(/\\(ss|oe|OE|ae|AE|aa|AA|[oOlLij])(?![\p{L}])\s?/gu, (_m, w: string) => LETTERS[w] ?? w)
    .replace(/\\([&%$#_{}])/g, "$1")
    .replace(/---/g, "—").replace(/--/g, "–")
    .replace(/~/g, " ")
    .replace(/\\(?:textit|textbf|emph|textsc|texttt|mathrm|textrm)\s*\{([^{}]*)\}/g, "$1")
    .replace(/\$([^$]*)\$/g, "$1");
  t = t.replace(/[{}]/g, "").replace(/\\[a-zA-Z]+\s?/g, "").replace(/\s+/g, " ").trim();
  return t.normalize("NFC");
}

function accent(mark: string, letter: string): string {
  const l = letter === "\\i" ? "i" : letter === "\\j" ? "j" : letter.startsWith("\\") ? (LETTERS[letter.slice(1)] ?? letter.slice(1)) : letter;
  return l + (MARKS[mark] ?? "");
}

// ---- people ----------------------------------------------------------------------------------

/** Splits at ` and ` outside braces. */
function splitAnd(s: string): string[] {
  const out: string[] = [];
  let depth = 0, start = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "{") depth++;
    else if (c === "}") depth = Math.max(0, depth - 1);
    else if (depth === 0 && /\s/.test(c)) {
      const m = /^\s+and\s+/i.exec(s.slice(i));
      if (m) { out.push(s.slice(start, i)); i += m[0].length - 1; start = i + 1; }
    }
  }
  out.push(s.slice(start));
  return out.map((x) => x.trim()).filter(Boolean);
}

function person(raw: string): Person | null {
  const braced = /^\{(.*)\}$/s.exec(raw.trim());
  if (braced && !/[{}]/.test(braced[1])) return { family: latexText(braced[1]) }; // {World Bank}: one name
  const comma = splitTop(raw, ",");
  if (comma.length >= 2) {
    const family = latexText(comma[0]);
    const given = latexText(comma.slice(1).join(" ")); // "Family, Given" and "Family, Jr, Given"
    return family ? { family, given: given || undefined } : null;
  }
  const words = splitTop(raw, " ");
  if (words.length === 1) { const f = latexText(words[0]); return f ? { family: f } : null; }
  // "Given von Family": the family starts at the first lower-case word before the last, else is the last word.
  let at = words.length - 1;
  for (let i = 1; i < words.length - 1; i++) if (/^\p{Ll}/u.test(words[i])) { at = i; break; }
  return { family: latexText(words.slice(at).join(" ")), given: latexText(words.slice(0, at).join(" ")) || undefined };
}

function splitTop(s: string, sep: string): string[] {
  const out: string[] = [];
  let depth = 0, cur = "";
  for (const c of s.trim()) {
    if (c === "{") depth++;
    else if (c === "}") depth = Math.max(0, depth - 1);
    if (depth === 0 && (sep === " " ? /\s/.test(c) : c === sep)) { if (cur) out.push(cur); cur = ""; } else cur += c;
  }
  if (cur) out.push(cur);
  return out.map((x) => x.trim()).filter(Boolean);
}

function people(value: string): { authors: Person[]; etAl: boolean } {
  const authors: Person[] = [];
  let etAl = false;
  for (const raw of splitAnd(value)) {
    if (/^others$/i.test(raw)) { etAl = true; continue; }
    const p = person(raw);
    if (p) authors.push(p);
  }
  return { authors, etAl };
}

// ---- BibTeX ----------------------------------------------------------------------------------

const BIB_TYPES: Record<string, RefType> = {
  article: "article", book: "book", booklet: "book", inbook: "chapter", incollection: "chapter",
  inproceedings: "inproceedings", conference: "inproceedings", proceedings: "book", techreport: "report",
  phdthesis: "thesis", mastersthesis: "thesis", thesis: "thesis", software: "software", misc: "misc",
  online: "misc", unpublished: "misc", manual: "report", dataset: "misc",
};

class BibReader {
  i = 0;
  constructor(readonly s: string) {}
  ws() { while (this.i < this.s.length && /\s/.test(this.s[this.i])) this.i++; }
}

/** A braced value from `{` (at i) to its matching `}`, or null when the file ends first. */
function braced(r: BibReader): string | null {
  let depth = 0;
  const start = r.i + 1;
  for (; r.i < r.s.length; r.i++) {
    const c = r.s[r.i];
    if (c === "\\") r.i++;
    else if (c === "{") depth++;
    else if (c === "}" && --depth === 0) { const v = r.s.slice(start, r.i); r.i++; return v; }
  }
  return null;
}

function quoted(r: BibReader): string | null {
  let depth = 0;
  const start = r.i + 1;
  for (r.i++; r.i < r.s.length; r.i++) {
    const c = r.s[r.i];
    if (c === "\\") r.i++;
    else if (c === "{") depth++;
    else if (c === "}") depth--;
    else if (c === '"' && depth === 0) { const v = r.s.slice(start, r.i); r.i++; return v; }
  }
  return null;
}

/** One field value: parts joined with `#`, each braced, quoted, a number or a macro name (kept as its name). */
function fieldValue(r: BibReader, macros: Set<string>): string | null {
  let out = "";
  for (;;) {
    r.ws();
    const c = r.s[r.i];
    let part: string | null;
    if (c === "{") part = braced(r);
    else if (c === '"') part = quoted(r);
    else {
      const m = /^[^\s,#{}()"=]+/.exec(r.s.slice(r.i, r.i + 200));
      if (!m) return null;
      r.i += m[0].length;
      part = m[0];
      if (/\D/.test(part) && !MONTHS.test(part)) macros.add(part);
    }
    if (part === null) return null;
    out += part;
    r.ws();
    if (r.s[r.i] === "#") r.i++;
    else return out;
  }
}

const MONTHS = /^(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)$/i;
// The next entry after a broken one: an @, a kind and an opening bracket, not part of a word or address.
const NEXT_ENTRY = /(?<![\w.])@[A-Za-z]+\s*[{(]/g;

export function parseBibtex(text: string): ParseResult {
  const entries: Reference[] = [], skipped: Skipped[] = [], notes: string[] = [];
  const macros = new Set<string>();
  let strings = 0;
  const s = text.replace(/^﻿/, "");
  const r = new BibReader(s);
  const seen = new Set<string>();
  let line = 1, nlAt = 0, nl = 0; // line number of the entry, counted forward as the file is read
  for (;;) {
    const at = s.indexOf("@", r.i);
    if (at < 0) break;
    r.i = at + 1;
    const head = /^\s*([A-Za-z]+)\s*([{(])/.exec(s.slice(r.i, r.i + 60));
    if (!head) continue; // an @ in stray text
    const kind = head[1].toLowerCase();
    const open = r.i + head[0].length - 1;
    const close = head[2] === "{" ? "}" : ")";
    while ((nl = s.indexOf("\n", nlAt)) >= 0 && nl < at) { line++; nlAt = nl + 1; }
    const where = `line ${line}`;
    const resync = () => {
      NEXT_ENTRY.lastIndex = open;
      const m = NEXT_ENTRY.exec(s);
      r.i = m ? m.index : s.length;
    };
    if (kind === "comment" || kind === "preamble" || kind === "string") {
      if (kind === "string") strings++;
      r.i = open;
      if (head[2] === "{") { if (braced(r) === null) { skipped.push({ where, why: `an unclosed @${kind}` }); resync(); } }
      else { const end = s.indexOf(")", open); r.i = end < 0 ? s.length : end + 1; }
      continue;
    }
    r.i = open + 1;
    try {
      const keyEnd = s.indexOf(",", r.i);
      const brace = s.indexOf(close, r.i);
      if (keyEnd < 0 || (brace >= 0 && brace < keyEnd)) { skipped.push({ where, why: `@${kind} has no key or no fields` }); resync(); continue; }
      const rawKey = s.slice(r.i, keyEnd).trim();
      r.i = keyEnd + 1;
      const fields = new Map<string, string>();
      let ok = false;
      for (;;) {
        r.ws();
        if (r.s[r.i] === ",") { r.i++; continue; }
        if (r.s[r.i] === close) { r.i++; ok = true; break; }
        const name = /^[A-Za-z][A-Za-z0-9_\-:]*/.exec(s.slice(r.i, r.i + 80));
        if (!name) break;
        r.i += name[0].length;
        r.ws();
        if (s[r.i] !== "=") break;
        r.i++;
        const v = fieldValue(r, macros);
        if (v === null) break;
        fields.set(name[0].toLowerCase(), v);
      }
      if (!ok) { skipped.push({ where: `${where}${rawKey ? ` (${rawKey})` : ""}`, why: "the entry is cut off or has unbalanced braces or quotes" }); resync(); continue; }
      const ref = bibEntry(kind, rawKey, fields);
      if (typeof ref === "string") { skipped.push({ where: `${where} (${rawKey})`, why: ref }); continue; }
      if (seen.has(ref.key)) { skipped.push({ where: `${where} (${rawKey})`, why: "the key is already used by an earlier entry (the first was kept)" }); continue; }
      seen.add(ref.key);
      entries.push(ref);
    } catch (e) {
      skipped.push({ where, why: `could not be read (${e instanceof Error ? e.message : String(e)})` });
      resync();
    }
  }
  if (strings) notes.push(`${strings} @string definition${strings === 1 ? "" : "s"} ignored${macros.size ? `; fields that used a macro keep its name as text (${[...macros].slice(0, 5).join(", ")})` : ""}.`);
  return { entries, skipped, notes };
}

function bibEntry(kind: string, rawKey: string, f: Map<string, string>): Reference | string {
  const type = BIB_TYPES[kind];
  if (!type) return `@${kind} is not a kind of entry Logos imports`;
  const key = cleanKey(rawKey);
  if (!key) return "the entry has no key";
  const t = (n: string) => { const v = f.get(n); return v === undefined ? undefined : latexText(v) || undefined; };
  const title = t("title");
  if (!title) return "the entry has no title";
  const { authors, etAl } = people(f.get("author") ?? f.get("editor") ?? "");
  const year = /\d{4}/.exec(f.get("year") ?? f.get("date") ?? "")?.[0];
  const doi = (t("doi") ?? "").replace(/^https?:\/\/(dx\.)?doi\.org\//i, "").replace(/^doi:\s*/i, "") || undefined;
  return compact({
    key, type, authors, etAl: etAl || undefined, year, title,
    container: t("journal") ?? t("journaltitle") ?? t("booktitle") ?? t("series"),
    volume: t("volume"), issue: t("number") ?? t("issue"),
    pages: t("pages")?.replace(/\s*[–—-]+\s*/, "-"),
    publisher: t("publisher") ?? t("institution") ?? t("school") ?? t("organization"),
    doi, url: t("url"),
  });
}

function compact(r: Reference): Reference {
  const o: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(r)) if (v !== undefined && v !== "") o[k] = v;
  return o as unknown as Reference;
}

// ---- RIS -------------------------------------------------------------------------------------

const RIS_TYPES: Record<string, RefType> = {
  JOUR: "article", JFULL: "article", MGZN: "article", NEWS: "article", BOOK: "book", EBOOK: "book", EDBOOK: "book",
  CHAP: "chapter", ECHAP: "chapter", CONF: "inproceedings", CPAPER: "inproceedings", RPRT: "report",
  THES: "thesis", COMP: "software", DATA: "misc", ELEC: "misc", GEN: "misc", WEB: "misc", UNPB: "misc",
};

export function parseRis(text: string): ParseResult {
  const skipped: Skipped[] = [], notes: string[] = [];
  const raw: { line: number; tags: [string, string][] }[] = [];
  let cur: { line: number; tags: [string, string][] } | null = null;
  const lines = text.replace(/^﻿/, "").split(/\r?\n/);
  let last: [string, string] | null = null;
  lines.forEach((l, n) => {
    const m = /^([A-Z][A-Z0-9])\s{2}-\s?(.*)$/.exec(l);
    if (!m) { if (last && l.trim() && cur) last[1] += ` ${l.trim()}`; return; } // a wrapped value
    const [, tag, value] = m;
    if (tag === "TY") { last = null; if (cur) skipped.push({ where: `line ${cur.line}`, why: "the record has no ER end line" }); cur = { line: n + 1, tags: [] }; }
    if (!cur) return;
    if (tag === "ER") { raw.push(cur); cur = null; last = null; return; }
    last = [tag, value.trim()];
    cur.tags.push(last);
  });
  if (cur) skipped.push({ where: `line ${(cur as { line: number }).line}`, why: "the file ends inside a record (no ER line)" });
  const entries: Reference[] = [];
  const seen = new Set<string>();
  for (const rec of raw) {
    const get = (...t: string[]) => rec.tags.find(([k]) => t.includes(k))?.[1];
    const all = (...t: string[]) => rec.tags.filter(([k]) => t.includes(k)).map(([, v]) => v);
    const where = `line ${rec.line}`;
    const part = ["CHAP", "ECHAP", "CPAPER", "CONF"].includes(get("TY") ?? "");
    const title = part ? get("TI", "T1", "CT") : get("TI", "T1", "CT", "BT");
    if (!title) { skipped.push({ where, why: "the record has no title" }); continue; }
    const authors = all("AU", "A1").map(risPerson).filter((p): p is Person => !!p);
    const year = /\d{4}/.exec(get("PY", "Y1", "DA") ?? "")?.[0];
    const sp = get("SP"), ep = get("EP");
    const pages = sp ? (ep && ep !== sp ? `${sp}-${ep}` : sp) : undefined;
    const doi = (get("DO", "DOI") ?? "").replace(/^https?:\/\/(dx\.)?doi\.org\//i, "").replace(/^doi:\s*/i, "") || undefined;
    let key = cleanKey(get("ID") ?? get("LB") ?? "");
    if (!key) key = makeKey(authors, year, title);
    key = unique(key, seen);
    const ty = get("TY") ?? "";
    entries.push(compact({
      key, type: RIS_TYPES[ty] ?? "misc", authors, year, title,
      container: part ? get("T2", "BT", "JO", "JF", "JA") : get("T2", "JO", "JF", "JA", "BT") !== title ? get("T2", "JO", "JF", "JA", "BT") : undefined,
      volume: get("VL"), issue: get("IS"), pages, publisher: get("PB"), doi, url: get("UR"),
    }));
  }
  return { entries, skipped, notes };
}

function risPerson(s: string): Person | null {
  if (!s.includes(",")) {
    // "Smith J" or "Smith JK": trailing capital initials are the given name.
    const m = /^(.+?)\s+([A-Z]{1,3}\.?)$/.exec(s.trim());
    if (m) return { family: m[1], given: m[2] };
  }
  const [family, ...rest] = s.split(",");
  const f = family.trim();
  if (!f) return null;
  const given = rest.join(" ").trim();
  return given ? { family: f, given } : { family: f };
}

const STOP = new Set(["a", "an", "the", "on", "of", "in", "and", "for", "to"]);

function makeKey(authors: Person[], year: string | undefined, title: string): string {
  const fam = (authors[0]?.family ?? "").toLowerCase().normalize("NFD").replace(/[^a-z0-9]/g, "");
  const word = title.toLowerCase().split(/\W+/).find((w) => w && !STOP.has(w)) ?? "";
  return cleanKey(`${fam || word || "ref"}${year ?? ""}`) || "ref";
}

function unique(key: string, seen: Set<string>): string {
  let k = key, n = 0;
  while (seen.has(k)) k = `${key}${String.fromCharCode(97 + (n++ % 26))}${n > 26 ? n : ""}`;
  seen.add(k);
  return k;
}

// ---- CSL-JSON --------------------------------------------------------------------------------

const CSL_TYPES: Record<string, RefType> = {
  "article-journal": "article", "article-magazine": "article", "article-newspaper": "article", article: "article",
  book: "book", chapter: "chapter", "paper-conference": "inproceedings", report: "report", thesis: "thesis", software: "software",
};

export function parseCslJson(text: string): ParseResult {
  const skipped: Skipped[] = [], notes: string[] = [];
  let data: unknown;
  try { data = JSON.parse(text.replace(/^﻿/, "")); }
  catch (e) { return { entries: [], skipped: [{ where: "the file", why: `is not valid JSON (${e instanceof Error ? e.message : String(e)})` }], notes }; }
  const list = Array.isArray(data) ? data : Array.isArray((data as { items?: unknown })?.items) ? (data as { items: unknown[] }).items : null;
  if (!list) return { entries: [], skipped: [{ where: "the file", why: "is not a CSL-JSON list of items" }], notes };
  const entries: Reference[] = [];
  const seen = new Set<string>();
  list.forEach((item, n) => {
    const where = `item ${n + 1}`;
    const o = item as Record<string, unknown>;
    if (!o || typeof o !== "object") { skipped.push({ where, why: "is not an object" }); return; }
    const str = (k: string): string | undefined => {
      const v = o[k];
      return typeof v === "string" ? v.trim() || undefined : typeof v === "number" ? String(v) : Array.isArray(v) && typeof v[0] === "string" ? v[0] : undefined;
    };
    const title = typeof o.title === "string" ? o.title.trim() || undefined : undefined;
    if (!title) { skipped.push({ where, why: "has no title" }); return; }
    const authors: Person[] = [];
    for (const a of Array.isArray(o.author) ? o.author as Record<string, unknown>[] : []) {
      const fam = typeof a?.family === "string" ? a.family : typeof a?.literal === "string" ? a.literal : "";
      if (fam) authors.push({ family: fam, ...(typeof a.given === "string" && a.given ? { given: a.given } : {}) });
    }
    const parts = (o.issued as { "date-parts"?: unknown[][] } | undefined)?.["date-parts"]?.[0]?.[0];
    const year = (typeof parts === "number" || typeof parts === "string" ? String(parts) : /\d{4}/.exec(str("issued") ?? "")?.[0]) || undefined;
    const rawKey = str("id") ?? str("citation-key");
    let key = cleanKey(rawKey ?? "") || makeKey(authors, year, title);
    if (rawKey && seen.has(key)) { skipped.push({ where: `${where} (${key})`, why: "the id is already used by an earlier item (the first was kept)" }); return; }
    key = unique(key, seen);
    entries.push(compact({
      key, type: CSL_TYPES[str("type") ?? ""] ?? "misc", authors, year, title,
      container: str("container-title"), volume: str("volume"), issue: str("issue"), pages: str("page")?.replace(/[–—]/, "-"),
      publisher: str("publisher"), doi: str("DOI")?.replace(/^https?:\/\/(dx\.)?doi\.org\//i, ""), url: str("URL"),
    }));
  });
  return { entries, skipped, notes };
}

// ---- any of the three ------------------------------------------------------------------------

export type Format = "bibtex" | "ris" | "csl-json";

/** The format a file's text is in, or null when it is none of the three. */
export function detectFormat(text: string): Format | null {
  const t = text.replace(/^﻿/, "").trimStart();
  if (/^(\[\s*(\]|\{|"|\[)|\{\s*")/.test(t)) return "csl-json";
  if (/^TY {2}- /m.test(t)) return "ris";
  if (/^\s*@[A-Za-z]+\s*[{(]/m.test(t)) return "bibtex";
  return null;
}

export function parseReferences(text: string): ParseResult & { format: Format | null } {
  const format = detectFormat(text);
  if (!format) return { format, entries: [], skipped: [{ where: "the file", why: "is not BibTeX, RIS or CSL-JSON" }], notes: [] };
  const r = format === "bibtex" ? parseBibtex(text) : format === "ris" ? parseRis(text) : parseCslJson(text);
  return { format, ...r };
}

/** Largest references file read (bytes). */
export const MAX_BYTES = 10 * 1024 * 1024;

/** A file's bytes as text: UTF-8, UTF-16 with a byte-order mark, or else Windows-1252 (EndNote
 * and older Mendeley exports), with a note when it was not UTF-8. */
export function decodeReferences(bytes: Uint8Array): { text: string; note?: string } {
  if (bytes.length >= 2 && ((bytes[0] === 0xff && bytes[1] === 0xfe) || (bytes[0] === 0xfe && bytes[1] === 0xff))) {
    return { text: new TextDecoder(bytes[0] === 0xff ? "utf-16le" : "utf-16be").decode(bytes), note: "The file was UTF-16; read as such." };
  }
  try { return { text: new TextDecoder("utf-8", { fatal: true }).decode(bytes) }; }
  catch { return { text: new TextDecoder("windows-1252").decode(bytes), note: "The file is not UTF-8; read as Windows-1252 (Latin-1). Check accented names." }; }
}
