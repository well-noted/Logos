import { model, outline } from "../../state";
import { type LinkWorld } from "../links";

/** What the tint and haze hints gave: a grid for each tint, and the haze's number (null when it could not be read). */
export interface AirGrids { tints: Float32Array[]; lines: Float32Array[]; haze: number | null }

/** The model's own patch variables, from its code's outline. */
export function ownPatchVariables(): string[] {
  const out: string[] = [];
  for (const e of outline.value) if (e.kind === "variables" && e.group === "patches-own" && e.name) out.push(e.name);
  return [...new Set(out)];
}

/** The model's reporters by name: a hint may use one in place of a patch variable (a number for the kind of land, say). */
export function reporterNames(): string[] {
  return [...new Set(outline.value.filter((e) => e.kind === "reporter" && e.name).map((e) => e.name))];
}

/** The world's size in patches and the edges that wrap, from the model's View widget. */
export function worldSize(): LinkWorld | null {
  const v = model.value?.widgets.find((x) => x.data.kind === "view")?.data;
  if (!v || v.kind !== "view") return null;
  return { w: v.maxPxcor - v.minPxcor + 1, h: v.maxPycor - v.minPycor + 1, minPxcor: v.minPxcor, maxPycor: v.maxPycor, wrapX: v.wrapX, wrapY: v.wrapY };
}

/** The grids the public look reads each tick, besides the colors: the river, and the canal's number, place and water. */
export interface WaterGrids { river: Float32Array | null; canal: Float32Array | null; order: Float32Array | null; flow: Float32Array | null }

/** Canal names show on the picture itself only when zoomed in this far (patches to a pixel); at other times a name shows on hover or tap. */
export const CANAL_NAMES_BELOW = 0.085;

/** A setting the title shows, as it is at one tick. */
export interface ShownLine { name: string; label: string; text: string; note: string | null }

export function hexRgb(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(hex);
  return m ? [parseInt(m[1], 16), parseInt(m[2], 16), parseInt(m[3], 16)] : [200, 200, 200];
}

export function baseName(p: string): string {
  return p.split(/[\\/]/).pop() || p;
}
