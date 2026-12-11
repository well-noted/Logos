// Widget labels on the Interface tab: a widget's full name and
// what the model says about it, for the hover and focus tip, and how a slider, chooser, switch,
// input or monitor lays out its name so that the name is cut as little as its size allows.
// Pure, so the tests can run it; tab.tsx measures the text and draws.

import type { Widget } from "../ipc";

/** The name a widget shows: its Logos-only label, else its display name, or what NetLogo shows without one. */
export function widgetName(w: Widget): string {
  if (w.label && w.label.length) return w.label;
  if (w.display && w.display.length) return w.display;
  const d = w.data;
  switch (d.kind) {
    case "slider": case "switch": case "chooser": case "input": return d.variable;
    case "monitor": return d.source.trim();
    case "button": return d.source.trim().split("\n")[0] || "button";
    case "plot": return "plot";
    default: return w.element;
  }
}

/** The global variable behind a widget, upper case as the Flowchart keeps it, or null. */
export function widgetVariable(w: Widget): string | null {
  const d = w.data;
  return d.kind === "slider" || d.kind === "switch" || d.kind === "chooser" || d.kind === "input"
    ? d.variable.toUpperCase() : null;
}

/** A block of the Flowchart, as far as descriptions go. */
export interface DescribedBlock { id: string; code?: string | null; description?: string | null }

/**
 * What the model's Flowchart says about its interface variables: a concept block built into a
 * slider's variable keeps `code: "param:NAME"` and its description, and a planned parameter is
 * the block `param:NAME` itself. Keyed by the variable in upper case.
 */
export function descriptionsFrom(blocks: DescribedBlock[]): Map<string, string> {
  const out = new Map<string, string>();
  for (const b of blocks) {
    const text = b.description?.trim();
    if (!text) continue;
    for (const ref of [b.code, b.id]) {
      if (ref && ref.startsWith("param:") && !out.has(ref.slice(6))) out.set(ref.slice(6), text);
    }
  }
  return out;
}

/** What the tip over a widget says. */
export interface WidgetTip {
  name: string;
  /** The range, units or reporter, on one line. */
  detail?: string;
  description?: string;
}

const short = (s: string, n: number) => (s.length > n ? s.slice(0, n - 1) + "…" : s);

/** The tip for a widget that has a name worth showing in full, or null for the others. */
export function widgetTip(w: Widget, descriptions: Map<string, string>): WidgetTip | null {
  const d = w.data;
  const name = widgetName(w);
  const v = widgetVariable(w);
  const description = v ? descriptions.get(v) : undefined;
  const named = (display: string, variable: string) => display !== variable ? `variable ${variable}` : undefined;
  switch (d.kind) {
    case "slider": {
      const range = `${d.min} to ${d.max}, in steps of ${d.step}`;
      const parts = [range, d.units ? `units: ${d.units}` : "", named(name, d.variable) ?? ""].filter(Boolean);
      return { name, detail: parts.join("; "), description };
    }
    case "switch": case "chooser": case "input":
      return { name, detail: named(name, d.variable), description };
    case "monitor": {
      const source = d.source.trim();
      const parts = [source !== name ? `reports ${short(source.replace(/\s+/g, " "), 160)}` : "", d.units ? `units: ${d.units}` : ""];
      return { name, detail: parts.filter(Boolean).join("; ") || undefined };
    }
    default: return null;
  }
}

/** The tip as one line of text, for a screen reader's description. */
export function tipText(t: WidgetTip): string {
  return [t.name, t.detail, t.description].filter(Boolean).join(". ");
}

/** Sizes of a slider's parts, in pixels, measured where it is drawn. */
export interface SliderMetrics {
  /** The space inside the padding: across and down (swapped for a vertical slider). */
  inner: number; height: number;
  /** The name and the widest value (with units) in one line, the height of a line of the name. */
  name: number; value: number; line: number;
  /** The range input's height, the gap beside the value and the gap between the lines. */
  track: number; gap: number; lineGap: number;
}

/**
 * How a slider lays out: `row` is NetLogo's own (the name and the value on one line over the
 * track), used when they fit; `split` puts the value beside the track so that the name has the
 * whole line, wrapping onto as many lines as the height leaves (`nameLines`). A track narrower
 * than `MIN_TRACK` isn't worth it, so then the row stays and the name is cut.
 */
export const MIN_TRACK = 40;
export function sliderLayout(m: SliderMetrics): { layout: "row" | "split"; nameLines: number } {
  if (m.name + m.gap + m.value <= m.inner) return { layout: "row", nameLines: 1 };
  if (m.inner - m.value - m.gap < MIN_TRACK) return { layout: "row", nameLines: 1 };
  return { layout: "split", nameLines: nameLines(m.height - m.track - m.lineGap, m.line, m.name, m.inner) };
}

/** How many lines a name gets: as many as it needs, as many as fit, at least one. */
export function nameLines(room: number, line: number, name: number, inner: number): number {
  if (line <= 0 || inner <= 0) return 1;
  const fit = Math.floor((room + 0.5) / line);
  const need = Math.ceil(name / inner);
  return Math.max(1, Math.min(fit, need));
}

/**
 * The width a widget needs to show its whole name on one line (with the value, for a slider),
 * as NetLogo stores it: the content plus the widget's padding and border, rounded up to a
 * multiple of 5 like NetLogo's own sizes. Never narrower than the widget is.
 */
export function widthToFit(current: number, content: number, padding: number): number {
  const w = Math.ceil((content + padding + 2) / 5) * 5;
  return Math.max(current, w);
}
