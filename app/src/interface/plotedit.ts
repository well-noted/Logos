// The plot editor's rules and edits (plotui.tsx draws them): NetLogo's pen colors, what a pen
// or an axis may be, and the interface edits that put a pen, its mode and its commands in the
// model file in the form NetLogo 7.0.4 reads (`<pen interval mode display color legend>` with
// `<setup>` and `<update>`; crates/logos-nlogox, widgets.rs).

import { invoke } from "@tauri-apps/api/core";
import type { Pen, Widget } from "../ipc";
import { editWidget, type Op } from "./editor";
import { model } from "../state";

/** NetLogo's 14 base colors (color 5, 15, ... 135), as ARGB integers as the file stores them, plus black and white. */
export const PEN_COLORS: { name: string; argb: number }[] = [
  { name: "black", argb: -16777216 }, { name: "gray", argb: -7500403 }, { name: "red", argb: -2674135 },
  { name: "orange", argb: -955883 }, { name: "brown", argb: -6459832 }, { name: "yellow", argb: -1184463 },
  { name: "green", argb: -10899396 }, { name: "lime", argb: -13840069 }, { name: "turquoise", argb: -14835848 },
  { name: "cyan", argb: -11221820 }, { name: "sky", argb: -13791810 }, { name: "blue", argb: -13345367 },
  { name: "violet", argb: -8630108 }, { name: "magenta", argb: -5825686 }, { name: "pink", argb: -2064490 },
  { name: "white", argb: -1 },
];

/** The pen modes of NetLogo's dialog, by the number the file holds. */
export const PEN_MODES: { value: number; key: "line" | "bar" | "point" }[] = [
  { value: 0, key: "line" }, { value: 1, key: "bar" }, { value: 2, key: "point" },
];

/** "#rrggbb" for a stored color (alpha dropped). */
export function argbToHex(argb: number): string {
  return `#${((argb >>> 0) & 0xffffff).toString(16).padStart(6, "0")}`;
}

/** The stored (signed 32-bit, opaque) color for "#rrggbb", or null for anything else. */
export function hexToArgb(hex: string): number | null {
  const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  return m ? (0xff000000 | parseInt(m[1], 16)) | 0 : null;
}

/** The base color name of a stored color, or null for a color of the author's own. */
export function colorName(argb: number): string | null {
  return PEN_COLORS.find((c) => c.argb === argb)?.name ?? null;
}

/** A pen name no other pen has (NetLogo looks pens up by name, ignoring case): `pen-2`, `pen-3`, ... */
export function nextPenName(existing: string[]): string {
  const used = new Set(existing.map((n) => n.toLowerCase()));
  let i = existing.length + 1;
  while (used.has(`pen-${i}`)) i++;
  return `pen-${i}`;
}

/** The color a new pen gets: the next of NetLogo's hues after the ones the plot's pens use. */
export function nextPenColor(used: number[]): number {
  const hues = PEN_COLORS.filter((c) => !["black", "white", "gray"].includes(c.name));
  return (hues.find((c) => !used.includes(c.argb)) ?? hues[used.length % hues.length]).argb;
}

/** Why a pen name can't be used, as a message key, or null. */
export function penNameProblem(name: string, others: string[]): "empty" | "taken" | null {
  if (!name.trim()) return "empty";
  return others.some((o) => o.toLowerCase() === name.toLowerCase()) ? "taken" : null;
}

/** A number typed in a field, or null. */
export function parseNumber(text: string): number | null {
  const t = text.trim();
  if (!t || !Number.isFinite(Number(t))) return null;
  return Number(t);
}

/** How a number is written in the file: whole numbers get `.0`, as NetLogo writes doubles. */
export function asDouble(n: number): string {
  return Number.isInteger(n) ? `${n}.0` : String(n);
}

/** Why axis ranges can't be used, as a message key, or null. */
export function rangeProblem(min: string, max: string): "number" | "order" | null {
  const a = parseNumber(min), b = parseNumber(max);
  if (a === null || b === null) return "number";
  return a < b ? null : "order";
}

/** Why a pen interval can't be used, or null. */
export function intervalProblem(text: string): "number" | "positive" | null {
  const n = parseNumber(text);
  if (n === null) return "number";
  return n > 0 ? null : "positive";
}

/** The plot widget at `index`, if it is one. */
export function plotAt(index: number | null): (Widget & { data: Extract<Widget["data"], { kind: "plot" }> }) | null {
  if (index === null) return null;
  const w = model.value?.widgets[index];
  return w && w.data.kind === "plot" ? (w as Widget & { data: Extract<Widget["data"], { kind: "plot" }> }) : null;
}

// ---- the edits -------------------------------------------------------------------------------

/** Adds a pen after the plot's others; returns its index, or null when the edit failed. */
export async function addPen(index: number): Promise<number | null> {
  const w = plotAt(index);
  if (!w) return null;
  const pens = w.data.pens;
  const ok = await editWidget({
    op: "penAdd", index, name: nextPenName(pens.map((p) => p.display)), color: nextPenColor(pens.map((p) => p.color)),
  }, "Added a pen to a plot");
  return ok ? pens.length : null;
}

export function removePen(index: number, pen: number) {
  return editWidget({ op: "penDelete", index, pen }, "Removed a pen from a plot");
}

/** Sets a pen's `display`, `interval`, `mode`, `color` or `legend`. */
export function setPenAttr(index: number, pen: number, name: "display" | "interval" | "mode" | "color" | "legend", value: string) {
  return editWidget({ op: "penAttr", index, pen, name, value }, `Changed the ${name === "display" ? "name" : name} of a pen`);
}

/** Sets commands: the plot's `setup` or `update`, or a pen's (`pen.N/setup`, `pen.N/update`). */
export function setCommands(index: number, part: string, text: string) {
  return editWidget({ op: "part", index, part, text }, "Changed plot commands");
}

/** Sets an attribute of the plot (`display`, `xAxis`, `xMin`, `autoPlotX`, `legend`, ...). */
export function setPlotAttr(index: number, name: string, value: string) {
  return editWidget({ op: "attr", index, name, value }, `Changed ${name} of a plot`);
}

// ---- testing commands -------------------------------------------------------------------------

/** What compiling a field's commands found (the host's `SnippetCheck`). */
export interface SnippetCheck { ok: boolean; message: string | null; start: number; end: number; inModel: boolean }

/** Compiles commands against the model's code; the error says where in the text it is (UTF-16 units). */
export async function checkCommands(source: string): Promise<SnippetCheck> {
  const m = model.value;
  if (!m) return { ok: true, message: null, start: 0, end: 0, inModel: false };
  if (!source.trim()) return { ok: true, message: null, start: 0, end: 0, inModel: false };
  return invoke<SnippetCheck>("model_check_snippet", { id: m.id, source });
}

export type { Op, Pen };
