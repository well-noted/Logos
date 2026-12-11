// Monitors that wrap (docs/widget-wrap.md, a format any NetLogo-compatible tool can read). A monitor whose report is a sentence can show it on
// several lines, as many as its height allows, when the author asks with one comment line in the code,
//
//   ; @widget-wrap "Story so far"
//
// naming the monitor by its display name (what NetLogo shows when it has none: its source text), case does not matter, and every monitor with
// that name wraps. NetLogo ignores the line; nothing wraps there. It changes only how the text is laid out: it is no change to Apply and no part
// of the model's stamp, as with `@widget-color`.

import { words } from "../landscape/publicview";
import { nameLines } from "./widgetlabel";

export const WRAP_TAG = "@widget-wrap";

const TAGS = [WRAP_TAG];

/** The tag a wrap line starts with, after its `;`s, or null: the tag must end the word (`@widget-wrapper` is not a wrap line). */
function tagOf(line: string): string | null {
  const t = line.trimStart();
  if (!t.startsWith(";")) return null;
  const rest = t.replace(/^;+\s*/, "");
  for (const tag of TAGS) if (rest.startsWith(tag) && (rest.length === tag.length || /\s/.test(rest[tag.length]))) return tag;
  return null;
}

/** A wrap line: the monitor's name and the line it is on (counting from 1). */
export interface WrapLine { name: string; line: number }

/** The wrap lines of a model's code. A line with no name is passed over. */
export function wrapLines(code: string): WrapLine[] {
  const out: WrapLine[] = [];
  code.split("\n").forEach((raw, i) => {
    const line = raw.replace(/\r$/, "");
    const tag = tagOf(line);
    if (!tag) return;
    const w = words(line.trimStart().replace(/^;+\s*/, "").slice(tag.length).trim());
    if (w.length && w[0].trim()) out.push({ name: w[0].trim(), line: i + 1 });
  });
  return out;
}

/** The monitor names the code asks to wrap, in lower case. */
export function wrapsOf(code: string): string[] {
  return wrapLines(code).map((l) => l.name.toLowerCase());
}

/** The code without its wrap lines, for telling whether the code NetLogo compiles changed. */
export function stripWraps(code: string): string {
  if (!code.includes(WRAP_TAG)) return code;
  return code.split(/(?<=\n)/).filter((l) => tagOf(l.replace(/\r?\n$/, "")) === null).join("");
}

/** How many lines a monitor's text gets: as many as it needs, as many as its height allows, at least one (the same rule as a widget's name). */
export function monitorLines(room: number, line: number, textWidth: number, inner: number): number {
  return nameLines(room, line, textWidth, inner);
}

/** Wrap lines that name no monitor of the model, for the Interface tab's warning strip. */
export function wrapProblems(code: string, monitorNames: readonly string[]): string[] {
  const have = new Set(monitorNames.map((n) => n.toLowerCase()));
  return wrapLines(code).filter((l) => !have.has(l.name.toLowerCase())).map((l) => `Wrap text, line ${l.line}: no monitor is named "${l.name}".`);
}
