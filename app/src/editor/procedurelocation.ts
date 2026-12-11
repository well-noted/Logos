import { $t, type Key, type Params } from "../i18n";

export interface ProcedureAt {
  kind: "to" | "to-report";
  name: string;
  /** 1-based line of the queried offset */
  line: number;
  /** 1-based line of the to / to-report keyword */
  startLine: number;
}

export type Formatter = (key: Key, params: Params) => string;

interface Tok {
  word: boolean;
  text: string;
  start: number;
  end: number;
}

interface Range {
  kind: "to" | "to-report";
  name: string;
  start: number;
  end: number;
  open: boolean;
}

const SECTION = "@#$#@#$#@";
const DELIM = new Set(["[", "]", "(", ")", "{", "}", ";", '"']);

function isWs(c: string): boolean {
  return (
    c === " " || c === "\t" || c === "\n" || c === "\r" || c === "\f" ||
    c === "\v" || c === "\u00a0" || c === "\ufeff"
  );
}

function clampOffset(source: string, offset: number): number {
  if (!Number.isFinite(offset)) return offset === Infinity ? source.length : 0;
  return Math.min(Math.max(Math.floor(offset), 0), source.length);
}

function tokenize(src: string): { toks: Tok[]; limit: number } {
  const toks: Tok[] = [];
  const n = src.length;
  let i = 0;
  while (i < n) {
    const c = src[i];
    if (isWs(c)) { i++; continue; }
    if (c === ";") {
      while (i < n && src[i] !== "\n" && src[i] !== "\r") i++;
      continue;
    }
    if (c === '"') {
      const s = i++;
      while (i < n) {
        const d = src[i];
        if (d === "\\") { i += 2; continue; }
        if (d === '"') { i++; break; }
        if (d === "\n" || d === "\r") break;
        i++;
      }
      i = Math.min(i, n);
      toks.push({ word: false, text: src.slice(s, i), start: s, end: i });
      continue;
    }
    if (DELIM.has(c)) {
      toks.push({ word: false, text: c, start: i, end: i + 1 });
      i++;
      continue;
    }
    const s = i;
    while (i < n && !isWs(src[i]) && !DELIM.has(src[i])) i++;
    const text = src.slice(s, i);
    if (text.startsWith(SECTION)) return { toks, limit: s };
    toks.push({ word: true, text, start: s, end: i });
  }
  return { toks, limit: n };
}

function procedures(src: string): Range[] {
  const { toks, limit } = tokenize(src);
  const out: Range[] = [];
  let cur: Range | null = null;
  for (let k = 0; k < toks.length; k++) {
    const t = toks[k];
    if (!t.word) continue;
    const lw = t.text.toLowerCase();
    if (lw === "to" || lw === "to-report") {
      if (cur) { cur.end = t.start; cur.open = false; out.push(cur); }
      const next = toks[k + 1];
      let name = "";
      if (next && next.word) { name = next.text; k++; }
      cur = { kind: lw, name, start: t.start, end: limit, open: true };
    } else if (lw === "end" && cur) {
      cur.end = t.end;
      cur.open = false;
      out.push(cur);
      cur = null;
    }
  }
  if (cur) out.push(cur);
  return out;
}

export function lineOf(source: string, offset: number): number {
  const o = clampOffset(source, offset);
  let line = 1;
  for (let i = 0; i < o; i++) {
    const c = source.charCodeAt(i);
    if (c === 10) line++;
    else if (c === 13 && source.charCodeAt(i + 1) !== 10) line++;
  }
  return line;
}

export function procedureAt(source: string, offset: number): ProcedureAt | null {
  const o = clampOffset(source, offset);
  for (const r of procedures(source)) {
    if (o >= r.start && (o < r.end || (r.open && o === r.end))) {
      return {
        kind: r.kind,
        name: r.name,
        line: lineOf(source, o),
        startLine: lineOf(source, r.start),
      };
    }
  }
  return null;
}

function lineStart(source: string, line1: number): number {
  if (line1 === 1) return 0;
  let line = 1;
  for (let i = 0; i < source.length; i++) {
    const c = source.charCodeAt(i);
    if (c === 13 && source.charCodeAt(i + 1) === 10) continue;
    if (c === 10 || c === 13) {
      line++;
      if (line === line1) return i + 1;
    }
  }
  return -1;
}

export function procedureAtLine(source: string, line1: number): ProcedureAt | null {
  if (!Number.isInteger(line1) || line1 < 1) return null;
  let pos = lineStart(source, line1);
  if (pos < 0) return null;
  while (pos < source.length) {
    const c = source[pos];
    if (c === "\n" || c === "\r" || !isWs(c)) break;
    pos++;
  }
  const p = procedureAt(source, pos);
  return p ? { ...p, line: line1 } : null;
}

export function locationText(
  source: string,
  span: [number, number] | undefined,
  t: Formatter = $t,
): string {
  if (!span) return "";
  const p = procedureAt(source, span[0]);
  if (p) return t("problems.in_procedure", { kind: p.kind, name: p.name, line: p.line });
  return t("problems.at_line", { line: lineOf(source, span[0]) });
}

export function withLocation(
  message: string,
  source: string,
  span?: [number, number],
  t: Formatter = $t,
): string {
  const text = locationText(source, span, t);
  return text ? `${message}  [${text}]` : message;
}

/** For a diagnostic that already says its line (the language server's): the procedure alone,
 *  `in to-report name`, or "" outside procedures. */
export function procedureOnlyText(source: string, line1: number, t: Formatter = $t): string {
  const p = procedureAtLine(source, line1);
  return p ? t("problems.in_procedure_only", { kind: p.kind, name: p.name }) : "";
}
