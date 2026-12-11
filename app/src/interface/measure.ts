// Measuring widget text where it is drawn: how wide a name or
// value is in the font it shows in, and how wide a widget would have to be to show its whole
// name. The decisions themselves are in widgetlabel.ts.

import { signal } from "@preact/signals";
import type { Widget } from "../ipc";
import { widthToFit } from "./widgetlabel";

/** Bumped when the web fonts have loaded, so widgets measure their names again. */
export const fontsVersion = signal(0);
if (typeof document !== "undefined" && document.fonts) {
  void document.fonts.ready.then(() => { fontsVersion.value++; });
  document.fonts.addEventListener?.("loadingdone", () => { fontsVersion.value++; });
}

let canvas: HTMLCanvasElement | null = null;

/** The width of `text` in `el`'s font, in pixels. */
export function textWidth(text: string, el: Element): number {
  canvas ??= document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  if (!ctx) return 0;
  const cs = getComputedStyle(el);
  ctx.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
  return ctx.measureText(text).width;
}

/** The height of a line of `el`'s text, in pixels. */
export function lineHeight(el: Element): number {
  const cs = getComputedStyle(el);
  const lh = parseFloat(cs.lineHeight);
  return Number.isFinite(lh) ? lh : parseFloat(cs.fontSize) * 1.2;
}

/** The widget's drawn element on the Interface tab. */
export function widgetElement(index: number): HTMLElement | null {
  return document.querySelector<HTMLElement>(`.interface [data-widget="${index}"]`);
}

/** Whether a widget's name is cut where it is drawn. */
export function nameCut(el: HTMLElement): boolean {
  const l = el.querySelector<HTMLElement>(".label");
  return !!l && (l.scrollWidth > l.clientWidth + 1 || l.scrollHeight > l.clientHeight + 1);
}

/**
 * The width (as NetLogo stores it) at which a slider, switch, chooser, input or monitor shows
 * its whole name on one line, or null when it can't be told (not drawn, or a vertical slider).
 */
export function fitWidthOf(w: Widget): number | null {
  const el = widgetElement(w.index);
  const label = el?.querySelector<HTMLElement>(".label");
  if (!el || !label) return null;
  const d = w.data;
  const name = textWidth(label.textContent ?? "", label);
  switch (d.kind) {
    case "slider": {
      if (d.vertical) return null;
      const val = el.querySelector<HTMLElement>(".val");
      const value = val ? Math.max(...(val.dataset.widest ?? val.textContent ?? "").split("\n").map((t) => textWidth(t, val))) : 0;
      return widthToFit(w.width, name + 6 + value, 14);
    }
    case "switch": return widthToFit(w.width, name + 28 + 8, 16);
    case "chooser": case "input": case "monitor": return widthToFit(w.width, name, 12);
    default: return null;
  }
}
