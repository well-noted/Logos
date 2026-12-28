// The Interface tab's background: a color for the area behind a model's widgets and view. The
// default is in Settings (`interfaceBackground`, in the app's settings file); a model's own
// choice is a comment line in its code, `; @interface-background #rrggbb` (the older `; @logos:background` is still read), which the `.nlogox`
// carries and NetLogo keeps (`logos_project::background` reads and writes it). The model's
// choice wins; with neither, the theme's own background shows.

import { type Tokens, contrast, parseColor } from "../themes";

const TAG = "@interface-background";
/** A legacy background tag: still read, never written. */
const LEGACY_TAG = "@logos:background";

/** `#rrggbb` in lower case, or null if the text isn't a six-digit hex color. */
export function normalizeColor(text: string | null | undefined): string | null {
  const t = (text ?? "").trim();
  return /^#[0-9a-f]{6}$/i.test(t) ? t.toLowerCase() : null;
}

function declared(line: string): { color: string | null } | null {
  const t = line.trimStart();
  if (!t.startsWith(";")) return null;
  const rest = t.replace(/^;+\s*/, "");
  for (const tag of [TAG, LEGACY_TAG]) {
    if (!rest.startsWith(tag)) continue;
    const after = rest.slice(tag.length);
    if (after && !/^\s/.test(after)) return null;
    return { color: normalizeColor(after) };
  }
  return null;
}

/** The background a model's code declares: the first line with a valid color. */
export function parseBackground(code: string): string | null {
  for (const line of code.split("\n")) {
    const d = declared(line);
    if (d?.color) return d.color;
  }
  return null;
}

/** The code without its background lines, for telling whether the compiled code changed. */
export function stripBackground(code: string): string {
  if (!code.includes(TAG) && !code.includes(LEGACY_TAG)) return code;
  return code.split(/(?<=\n)/).filter((l) => !declared(l)).join("");
}

export type BackgroundSource = "model" | "default" | "theme";

/** What draws behind the widgets: the model's own color, else the Settings default, else none
 * (the theme's background). */
export function effectiveBackground(code: string, settingsDefault: unknown): { color: string | null; source: BackgroundSource } {
  const own = parseBackground(code);
  if (own) return { color: own, source: "model" };
  const fallback = normalizeColor(typeof settingsDefault === "string" ? settingsDefault : null);
  if (fallback) return { color: fallback, source: "default" };
  return { color: null, source: "theme" };
}

/** The style that draws the background; none for the theme's own. */
export function backgroundStyle(color: string | null): { backgroundColor: string } | undefined {
  return color ? { backgroundColor: color } : undefined;
}

/** A note widget's own background for the theme, from NetLogo's ARGB integers; nothing when it
 * has none or it is fully transparent. */
export function noteBackground(d: { backgroundLight?: number | null; backgroundDark?: number | null }, dark: boolean): string | undefined {
  const c = dark ? d.backgroundDark : d.backgroundLight;
  if (c == null || c >>> 24 === 0) return undefined;
  return `rgba(${(c >>> 16) & 255},${(c >>> 8) & 255},${c & 255},${(c >>> 24) / 255})`;
}

/** Near-black or near-white, whichever reads better on `color`: the text color for plain text
 * set directly on the background (the phone's Interface). */
export function textOn(color: string): string {
  const dark = "#111111", light = "#f5f5f5";
  return contrast(dark, color) >= contrast(light, color) ? dark : light;
}

export interface BackgroundProblem {
  /** What can't be read against the color. */
  what: string;
  ratio: number;
  needed: number;
}

/** What sits directly on the background and must stay readable: a note's text, the borders of
 * widgets and the focus marks of Edit mode. Widgets with their own fill (buttons, sliders,
 * monitors, plots and the rest) keep it, so only these touch the color. Each ratio below
 * WCAG 2.2's minimum (4.5:1 for text, 3:1 for borders and focus marks) is a problem; the
 * choice is never changed for the user. */
export function backgroundProblems(color: string | null, tokens: Tokens): BackgroundProblem[] {
  if (!color || !parseColor(color)) return [];
  const pairs: [string, string, number][] = [
    ["Note text", tokens.widgetText, 4.5],
    ["Widget borders", tokens.controlBorder, 3],
    ["Selection marks in Edit mode", tokens.focus, 3],
  ];
  const out: BackgroundProblem[] = [];
  for (const [what, fg, needed] of pairs) {
    const ratio = Math.round(contrast(fg, color) * 100) / 100;
    if (ratio < needed) out.push({ what, ratio, needed });
  }
  return out;
}

/** The sentence that warns about a color, or null when it reads well. */
export function backgroundWarning(problems: BackgroundProblem[]): string | null {
  if (!problems.length) return null;
  const list = problems.map((p) => `${p.what.toLowerCase()} (${p.ratio}:1, needs ${p.needed}:1)`).join("; ");
  return `Hard to read on this color with the current theme: ${list}. Choose a lighter or darker color, or a theme that matches it.`;
}
