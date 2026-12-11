// The pure arithmetic behind the shared parts (bar, ribbon): positions, gradients and steps. No DOM, so it is tested.

import { layerAtEra, recordedScore } from "./logic";
import type { Axis, LayerInfoWide } from "./types";

export interface BarBandSpec { from: number; to: number; label: string; tone: "low" | "mid" | "high" }

/** A value as a fraction of the bar, 0 to 1, by a linear or custom scale (the patch gauge is logarithmic). */
export function fractionOf(value: number, min: number, max: number, scale?: (v: number) => number): number {
  const f = scale ? scale(value) : (value - min) / (max - min);
  return Math.max(0, Math.min(1, Number.isFinite(f) ? f : 0));
}

/** Where each band starts and ends along the bar, as fractions, in the order given. */
export function bandEdges(bands: BarBandSpec[], min: number, max: number, scale?: (v: number) => number): { from: number; to: number; tone: BarBandSpec["tone"]; label: string }[] {
  return bands.map((b) => ({ from: fractionOf(b.from, min, max, scale), to: fractionOf(b.to, min, max, scale), tone: b.tone, label: b.label }));
}

/** The CSS gradient of the bar: hard-edged stops, the tone colors being the theme's error, warning and ok. */
export function bandGradient(bands: BarBandSpec[], min: number, max: number, scale?: (v: number) => number): string {
  const e = bandEdges(bands, min, max, scale);
  return `linear-gradient(90deg, ${e.map((b) => `var(--ds-${b.tone}) ${(b.from * 100).toFixed(2)}% ${(b.to * 100).toFixed(2)}%`).join(", ")})`;
}

/** The words under the bar, each over its band's share of the width. */
export function bandLabelColumns(bands: BarBandSpec[], min: number, max: number, scale?: (v: number) => number): string {
  return bandEdges(bands, min, max, scale).map((b) => `${((b.to - b.from) * 100).toFixed(2)}fr`).join(" ");
}

/** What a screen reader hears for a bar: "0.69, partly supported" unless the caller gives its own words. */
export function barSpeech(value: number | null, bands: BarBandSpec[], format: (v: number) => string = (v) => String(v)): string {
  if (value === null) return "not available";
  const b = bands.find((x) => value < x.to) ?? bands[bands.length - 1];
  return `${format(value)}, ${b.label.toLowerCase()}`;
}

export interface RibbonStep { from: number; to: number; value: number | null; era: number }
/**
 * An existing world's ribbon: steps between the layer's recorded variants (each held era keeps the stretch nearest it), with
 * a notch at each recorded era and the best era marked. Only recorded scores are used; a layer with none has no steps.
 */
export function ribbonStepsFor(layer: LayerInfoWide, baseEra: number | null, axis: Axis): { steps: RibbonStep[]; notches: number[]; best: number | null } {
  const held: { era: number; value: number | null }[] = [];
  const own = layer.era ?? baseEra;
  if (own !== null) held.push({ era: own, value: recordedScore(layer.confidence) });
  for (const v of layer.variants) if (v.present && v.era !== null) held.push({ era: v.era, value: recordedScore(v.confidence) });
  held.sort((a, b) => a.era - b.era);
  if (!held.length || held.every((h) => h.value === null)) return { steps: [], notches: held.map((h) => h.era), best: null };
  const steps: RibbonStep[] = [];
  for (let i = 0; i < held.length; i++) {
    const from = i === 0 ? axis.start : (held[i - 1].era + held[i].era) / 2;
    const to = i === held.length - 1 ? axis.end : (held[i].era + held[i + 1].era) / 2;
    steps.push({ from, to, value: held[i].value, era: held[i].era });
  }
  let best: { era: number; value: number } | null = null;
  for (const h of held) if (h.value !== null && (!best || h.value > best.value)) best = { era: h.era, value: h.value };
  return { steps, notches: held.map((h) => h.era), best: best?.era ?? null };
}

/** Where the model's layer is right now at an era (used by the ribbon's "now" mark): the nearest held era. */
export function nearestHeldEra(layer: LayerInfoWide, era: number, baseEra: number | null): number | null {
  return layerAtEra(layer, era, baseEra).era;
}

/** A position along the axis as a CSS percentage. */
export function pct(axis: Axis, year: number): string { return `${(axis.toF(year) * 100).toFixed(2)}%`; }

/** Segment width along the axis as a CSS percentage, never thinner than `min` percent so a single year is visible. */
export function widthPct(axis: Axis, from: number, to: number, min = 0.6): string { return `${Math.max(min, (axis.toF(to) - axis.toF(from)) * 100).toFixed(2)}%`; }
