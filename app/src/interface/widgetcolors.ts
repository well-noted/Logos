// Widget colors (docs/widget-colors.md, a format any NetLogo-compatible tool can read). An author
// can color-coordinate a model's controls with a comment line in the code per widget,
//
//   ; @widget-color wolf-gain-from-food violet
//
// naming a slider, switch, chooser or input box by its variable and a color in NetLogo's own
// vocabulary: one of its 14 base color names, a NetLogo color number (its hue family is the base
// name it belongs to), or `#rrggbb`, used as given. Each name has a shade for light themes and one
// for dark (styles.css, `--wc-<name>`). NetLogo 7.0.4 keeps the line and ignores it; the host reads
// it into `Widget.color` (logos-nlogox, colors.rs) and writes it for the property sheet's Color
// field (the `logosColor` attribute). It is no change to Apply and no part of the model's stamp.

/** The tag of a color line, as in colors.rs. */
export const COLOR_TAG = "@widget-color";

/** The pseudo-attribute the property sheet sets; the host writes a color line, never an attribute. */
export const COLOR_ATTRIBUTE = "logosColor";

/** The widget kinds that can have a color (the ones with a variable). */
export const COLORED = ["slider", "switch", "chooser", "input"];

/** NetLogo's 14 base color names in the order of their numbers (gray 5, red 15, ... pink 135), as in colors.rs. */
export const NAMES = ["gray", "red", "orange", "brown", "yellow", "green", "lime", "turquoise", "cyan", "sky", "blue", "violet", "magenta", "pink"] as const;

/** Other spellings a reader accepts, and the base name each stands for (colors.rs, ALIASES). */
export const ALIASES: Record<string, string> = { grey: "gray", teal: "turquoise", purple: "violet" };

const NUMBER = /^-?\d+(\.\d+)?$/;

/** A color as the code carries it (a base name, an alias as its base name, a NetLogo color number as
 * written, or `#rrggbb` in lower case), or null for one a reader ignores. The rule of colors.rs, `normalize`. */
export function normalizeColor(color: string): string | null {
  let c = color.trim().toLowerCase();
  c = ALIASES[c] ?? c;
  if ((NAMES as readonly string[]).includes(c)) return c;
  if (NUMBER.test(c) && Number.isFinite(Number(c))) return c;
  return /^#[0-9a-f]{6}$/.test(c) ? c : null;
}

/** The base name of a color: itself for a name, its hue family for a NetLogo number (wrapped into 0
 * to 140 as NetLogo wraps colors, then tens: 105 is blue), null for a hex or a color a reader ignores. */
export function colorFamily(color: string): string | null {
  const c = normalizeColor(color);
  if (!c || c.startsWith("#")) return null;
  if ((NAMES as readonly string[]).includes(c)) return c;
  const v = ((Number(c) % 140) + 140) % 140;
  return NAMES[Math.floor(v / 10)] ?? null;
}

/** The CSS value of a widget's color: the theme's shade of its base name, or the hex as given; null for none. */
export function colorCss(color: string | null | undefined): string | null {
  const c = color ? normalizeColor(color) : null;
  if (!c) return null;
  if (c.startsWith("#")) return c;
  const f = colorFamily(c);
  return f ? `var(--wc-${f})` : null;
}

function colorLine(line: string): boolean {
  const t = line.trimStart();
  if (!t.startsWith(";")) return false;
  const rest = t.replace(/^;+\s*/, "");
  if (!rest.startsWith(COLOR_TAG)) return false;
  const after = rest.slice(COLOR_TAG.length);
  return after === "" || /^\s/.test(after);
}

/** The code without its color lines, for telling whether the code NetLogo compiles changed. */
export function stripColors(code: string): string {
  if (!code.includes(COLOR_TAG)) return code;
  return code.split(/(?<=\n)/).filter((l) => !colorLine(l)).join("");
}

/** The colors the code declares, one string per variable (lower case), for comparing two versions of the code. */
export function colorsOf(code: string): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const line of code.split("\n")) {
    if (!colorLine(line)) continue;
    const parts = line.trim().replace(/^;+\s*/, "").slice(COLOR_TAG.length).trim().split(/\s+/);
    if (parts.length < 2) continue;
    const variable = parts[0].toLowerCase();
    if (seen.has(variable)) continue;
    seen.add(variable);
    const c = normalizeColor(parts.slice(1).join(" "));
    if (c) out.push(`${variable} ${c}`);
  }
  return out.sort();
}

/** What the property sheet says about the Color field. */
export const COLOR_NOTE = "A NetLogo color name or number has a shade for light and dark themes; NetLogo itself draws the widget in its own colors.";
