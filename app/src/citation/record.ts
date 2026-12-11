// The reference record, how it reads as text, and the References block kept at the end of a
// model's Info text (docs/citations.md). No network and no reference-manager connection: entries
// come from BibTeX, RIS or CSL-JSON files (parse.ts).
//
// The block is plain Markdown that NetLogo 7.0.4 shows as a bullet list; each line ends with an
// HTML comment holding the record, which NetLogo draws as nothing and Logos reads back:
//
//   <!--references:begin-->
//   - Madsen, A. E. (2026). Title. *Science* 394, 792-798. doi:10.1126/x <!--ref:{"key":"madsen2026",...}-->
//   <!--references:end-->
//
// The Info text cites an entry with visible author-year text and a comment, `(Madsen et al. 2026)
// <!--cite: madsen2026-->`.

export type RefType = "article" | "book" | "chapter" | "inproceedings" | "report" | "thesis" | "software" | "misc";

export interface Person { family: string; given?: string }

export interface Reference {
  key: string;
  type: RefType;
  authors: Person[];
  /** The author list was cut short in the source ("and others"). */
  etAl?: boolean;
  year?: string;
  title: string;
  /** Journal, book or proceedings title. */
  container?: string;
  volume?: string;
  issue?: string;
  pages?: string;
  publisher?: string;
  doi?: string;
  url?: string;
}

export interface Skipped { where: string; why: string }

export interface ParseResult { entries: Reference[]; skipped: Skipped[]; notes: string[] }

/** A key safe inside `<!--cite: ...-->` and in a list of keys: no spaces, commas, semicolons or `>`. */
export const cleanKey = (k: string) =>
  k.trim().replace(/[^\p{L}\p{N}_:.\-/]+/gu, "_").replace(/-{2,}/g, "-").replace(/^-+|-+$/g, "");

export const CITE = /<!--\s*cite:\s*([^>]*?)\s*-->/gi;

export function citeKeys(list: string): string[] {
  return list.split(/[,;\s]+/).filter(Boolean);
}

const initials = (given: string) =>
  given.split(/\s+/).filter(Boolean).map((w) => w.split("-").map((p) => (/^\p{L}/u.test(p) ? p[0].toUpperCase() + "." : p)).join("-")).join(" ");

const personText = (p: Person) => (p.given ? `${p.family}, ${initials(p.given)}` : p.family);

/** `Madsen et al. 2026`, `Blondel and Guillaume 2008`, `Wilensky 1999`: what the Info text shows. */
export function shortCite(r: Reference): string {
  const f = r.authors.map((a) => a.family);
  const who = f.length === 0 ? (r.title.split(/\s+/).slice(0, 3).join(" ") || r.key)
    : f.length === 1 && !r.etAl ? f[0]
    : f.length === 2 && !r.etAl ? `${f[0]} and ${f[1]}`
    : `${f[0]} et al.`;
  return `${who} ${r.year ?? "n.d."}`;
}

/** The authors as a reference list gives them: all of up to six, then "X, and others". */
function authorList(r: Reference): string {
  const a = r.authors.map(personText);
  if (a.length === 0) return "";
  if (r.etAl) return `${a.join(", ")}, and others`;
  if (a.length === 1) return a[0];
  return a.length <= 6 ? `${a.slice(0, -1).join(", ")}, and ${a[a.length - 1]}` : `${a[0]}, and others`;
}

/** The reference as plain text (the popover, the tooltip). */
export function plainReference(r: Reference): string {
  const names = authorList(r);
  const vol = r.volume ? ` ${r.volume}${r.issue ? `(${r.issue})` : ""}` : "";
  const parts = [
    `${names ? names + " " : ""}(${r.year ?? "n.d."}).`,
    r.title ? `${r.title.replace(/[.?!]$/, "")}.` : "",
    r.container ? `${r.container}${vol}${r.pages ? `, ${r.pages}` : ""}.` : r.pages ? `${r.pages}.` : "",
    r.publisher ? `${r.publisher}.` : "",
    r.doi ? `doi:${r.doi}` : r.url ?? "",
  ];
  return parts.filter(Boolean).join(" ").trim();
}

const mdEscape = (s: string) => s.replace(/[\\*_`[\]<>&]/g, (c) => (c === "<" ? "&lt;" : c === ">" ? "&gt;" : c === "&" ? "&amp;" : `\\${c}`));

/** The reference as a Markdown line (the container in italics). */
function markdownReference(r: Reference): string {
  const names = authorList(r);
  const vol = r.volume ? ` ${r.volume}${r.issue ? `(${r.issue})` : ""}` : "";
  return [
    `${names ? mdEscape(names) + " " : ""}(${mdEscape(r.year ?? "n.d.")}).`,
    r.title ? `${mdEscape(r.title.replace(/[.?!]$/, ""))}.` : "",
    r.container ? `*${mdEscape(r.container)}*${mdEscape(vol)}${r.pages ? `, ${mdEscape(r.pages)}` : ""}.` : r.pages ? `${mdEscape(r.pages)}.` : "",
    r.publisher ? `${mdEscape(r.publisher)}.` : "",
    r.doi ? `doi:${mdEscape(r.doi)}` : r.url ? mdEscape(r.url) : "",
  ].filter(Boolean).join(" ").trim();
}

// ---- the block -------------------------------------------------------------------------------

export const BEGIN = "<!--references:begin-->";
export const END = "<!--references:end-->";
const REF_COMMENT = /<!--ref:(\{[^\r\n]*\})-->\s*$/;
const BLOCK = /<!--references:begin-->([\s\S]*?)<!--references:end-->/;

// JSON.stringify leaves U+2028 and U+2029 as they are; escaped, no character can end the line early.
const LINE_SEPARATORS = new RegExp(`[${String.fromCharCode(0x2028)}${String.fromCharCode(0x2029)}]`, "g");
const recordComment = (r: Reference) =>
  `<!--ref:${JSON.stringify(r).replace(/--/g, "\\u002d\\u002d").replace(LINE_SEPARATORS, (c) => "\\u" + c.charCodeAt(0).toString(16))}-->`;

const TYPES: RefType[] = ["article", "book", "chapter", "inproceedings", "report", "thesis", "software", "misc"];

/** A record read from a hidden comment, rebuilt from known string fields only: the Info text comes
 * from the model file and may be hostile, so nothing else in it is ever used. Null when it has no
 * usable key or title. */
export function sanitizeRecord(v: unknown): Reference | null {
  if (!v || typeof v !== "object" || Array.isArray(v)) return null;
  const o = v as Record<string, unknown>;
  const str = (k: string) => {
    const x = Object.prototype.hasOwnProperty.call(o, k) ? o[k] : undefined;
    return typeof x === "string" ? x.slice(0, 2000) : typeof x === "number" ? String(x) : undefined;
  };
  const key = cleanKey(str("key") ?? "");
  const title = typeof o.title === "string" ? o.title.slice(0, 2000) : undefined;
  if (!key || title === undefined || !Array.isArray(o.authors)) return null;
  const authors: Person[] = [];
  for (const a of o.authors.slice(0, 200)) {
    if (!a || typeof a !== "object") continue;
    const { family, given } = a as Record<string, unknown>;
    if (typeof family === "string" && family) authors.push({ family: family.slice(0, 200), ...(typeof given === "string" && given ? { given: given.slice(0, 200) } : {}) });
  }
  const type = TYPES.find((t) => t === o.type) ?? "misc";
  const r: Reference = { key, type, authors, title };
  if (o.etAl === true) r.etAl = true;
  for (const f of ["year", "container", "volume", "issue", "pages", "publisher", "doi", "url"] as const) {
    const x = str(f);
    if (x) r[f] = x;
  }
  return r;
}

/** The entries the Info's References block holds, and the lines of it Logos could not read. */
export function blockEntries(info: string): { entries: Reference[]; unreadable: number } {
  const { entries, unreadable } = readBlock(info);
  return { entries, unreadable: unreadable.filter((l) => /<!--ref:/.test(l)).length };
}

/** The first References block (the one rule for "the block": the first begin marker to the first
 * end marker after it): its readable entries, and every other non-blank line as written. */
function readBlock(info: string): { entries: Reference[]; unreadable: string[] } {
  const body = BLOCK.exec(info)?.[1];
  if (body === undefined) return { entries: [], unreadable: [] };
  const entries: Reference[] = [];
  const unreadable: string[] = [];
  for (const line of body.split(/\r?\n/)) {
    if (!line.trim()) continue;
    const m = REF_COMMENT.exec(line.trimEnd());
    try {
      const r = m ? sanitizeRecord(JSON.parse(m[1])) : null;
      if (r) entries.push(r); else unreadable.push(line);
    } catch { unreadable.push(line); }
  }
  return { entries, unreadable };
}

const sortKey = (r: Reference) => `${(r.authors[0]?.family ?? r.title).toLowerCase()} ${r.year ?? ""} ${r.key}`;

/** The Info text with `incoming` merged into its References block by key (the same key is
 * replaced); the block is made at the end when there is none. */
export function mergeReferences(info: string, incoming: Reference[]): { info: string; added: number; updated: number; unchanged: number } {
  const read = readBlock(info);
  const have = new Map(read.entries.map((r) => [r.key, r]));
  let added = 0, updated = 0, unchanged = 0;
  for (const given of incoming) {
    const r = sanitizeRecord(given); // the same shape the block reads back, so a re-import compares equal
    if (!r) continue;
    const old = have.get(r.key);
    if (!old) added++;
    else if (JSON.stringify(old) !== JSON.stringify(r)) updated++;
    else unchanged++;
    have.set(r.key, r);
  }
  const lines = [...have.values()].sort((a, b) => (sortKey(a) < sortKey(b) ? -1 : 1))
    .map((r) => `- ${markdownReference(r)} ${recordComment(r)}`);
  // A line Logos cannot read is the author's: it stays, after the list, until they fix or delete it.
  const block = `${BEGIN}\n${[...lines, ...read.unreadable].join("\n")}\n${END}`;
  const next = BLOCK.test(info) ? info.replace(BLOCK, () => block)
    : `${info.replace(/\s*$/, "")}${info.trim() ? "\n\n" : ""}## REFERENCES\n\n${block}\n`;
  return { info: next, added, updated, unchanged };
}

// ---- checks ----------------------------------------------------------------------------------

export interface CiteCheck {
  /** Keys cited in the text that no entry has. */
  missing: string[];
  /** Entries no citation in the text names. */
  uncited: string[];
  /** Lines of the block that could not be read back. */
  unreadable: number;
  /** References blocks after the first, which are not read. */
  extraBlocks: number;
}

/** Every cited key against every entry: a warning list, never an error. The block itself is not
 * text that cites. */
export function checkCitations(info: string): CiteCheck {
  const { entries, unreadable } = blockEntries(info);
  const text = info.replace(new RegExp(BLOCK.source, "g"), ""); // every block, so a second one cites nothing
  const cited = new Set<string>();
  for (const m of text.matchAll(CITE)) for (const k of citeKeys(m[1])) cited.add(cleanKey(k));
  const known = new Set(entries.map((e) => e.key));
  return {
    missing: [...cited].filter((k) => !known.has(k)),
    uncited: entries.map((e) => e.key).filter((k) => !cited.has(k)),
    unreadable,
    extraBlocks: Math.max(0, (info.match(/<!--references:begin-->/g) ?? []).length - 1),
  };
}

/** What the Info tab's toolbar says about the citations; empty when there is nothing to say. */
export function citeWarnings(c: CiteCheck): string[] {
  const out: string[] = [];
  if (c.missing.length) out.push(`Cited but not in the References: ${c.missing.join(", ")}.`);
  if (c.uncited.length) out.push(`In the References but never cited: ${c.uncited.join(", ")}.`);
  if (c.unreadable) out.push(`${c.unreadable} line${c.unreadable === 1 ? "" : "s"} of the References block could not be read.`);
  if (c.extraBlocks) out.push(`The Info has ${c.extraBlocks + 1} References blocks; only the first is read.`);
  return out;
}

/** The toast after an import. */
export function importSummary(added: number, updated: number, unchanged: number, skipped: Skipped[]): string {
  const parts = [`${added} added`];
  if (updated) parts.push(`${updated} updated`);
  if (unchanged) parts.push(`${unchanged} already there`);
  if (skipped.length) parts.push(`${skipped.length} skipped`);
  return `References: ${parts.join(", ")}.`;
}
