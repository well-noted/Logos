// Widget colors (`; @widget-color`, docs/widget-colors.md): the lines the front end reads, NetLogo's
// color vocabulary, and that every named shade and every theme's control color stays readable.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { BUILT_IN, contrast } from "../src/themes";
import { NAMES, colorCss, colorFamily, colorsOf, normalizeColor, stripColors } from "../src/interface/widgetcolors";

test("a color is a NetLogo name, a NetLogo color number or #rrggbb, as colors.rs reads it", () => {
  assert.equal(normalizeColor(" Violet "), "violet");
  for (const n of NAMES) assert.equal(normalizeColor(n), n);
  assert.equal(normalizeColor("grey"), "gray");
  assert.equal(normalizeColor("Purple"), "violet");
  assert.equal(normalizeColor("teal"), "turquoise");
  assert.equal(normalizeColor("105"), "105");
  assert.equal(normalizeColor("15.5"), "15.5");
  assert.equal(normalizeColor("-3"), "-3");
  assert.equal(normalizeColor("#A1B2C3"), "#a1b2c3");
  for (const bad of ["#abc", "chartreuse", "1e3", "5.", ".5", "black", "white", ""]) assert.equal(normalizeColor(bad), null, bad);
  const fam: [string, string][] = [["105", "blue"], ["15.5", "red"], ["0", "gray"], ["9.9", "gray"], ["140", "gray"], ["-3", "pink"],
    ["139.9", "pink"], ["55", "green"], ["65", "lime"], ["75", "turquoise"], ["85", "cyan"], ["95", "sky"], ["115", "violet"], ["125", "magenta"]];
  for (const [c, f] of fam) assert.equal(colorFamily(c), f, c);
  assert.equal(colorCss("turquoise"), "var(--wc-turquoise)");
  assert.equal(colorCss("teal"), "var(--wc-turquoise)");
  assert.equal(colorCss("105"), "var(--wc-blue)");
  assert.equal(colorCss("#00FF00"), "#00ff00");
  assert.equal(colorCss("nope"), null);
  assert.equal(colorCss(null), null);
});

test("color lines are found, compared and stripped, and nothing else is", () => {
  const code = "; @widget-color b red\nto go end\n;; @widget-color a #00FF00\n; @widget-color c chartreuse\n; @widget-colors d red\n; @widget-color B blue\n; @widget-color e 105\n; @logos:color f red\n";
  assert.deepEqual(colorsOf(code), ["a #00ff00", "b red", "e 105"]);
  assert.equal(stripColors(code), "to go end\n; @widget-colors d red\n; @logos:color f red\n");
  assert.equal(stripColors("to go end\n"), "to go end\n");
});

// The shades as styles.css gives them, light (`:root {`) and dark (`:root[data-dark="1"] {`).
function shades(dark: boolean): Record<string, string> {
  const css = readFileSync(new URL("../src/styles.css", import.meta.url), "utf8");
  const out: Record<string, string> = {};
  const head = dark ? ':root[data-dark="1"] {' : ":root {";
  for (let at = css.indexOf(head); at >= 0; at = css.indexOf(head, at + 1)) {
    const block = css.slice(at, css.indexOf("}", at));
    for (const m of block.matchAll(/--wc-([a-z]+):\s*(#[0-9a-f]{6})/g)) if (m[1] !== "track" && m[1] !== "thumb") out[m[1]] = m[2];
  }
  return out;
}

/** `color` mixed into `bg` at `share` (0 to 1), as CSS color-mix in sRGB. */
function mix(color: string, share: number, bg: string): string {
  const p = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
  const a = p(color), b = p(bg);
  return "#" + a.map((v, i) => Math.round(v * share + b[i] * (1 - share)).toString(16).padStart(2, "0")).join("");
}

for (const theme of BUILT_IN.filter((t) => !t.highContrast)) {
  test(`every named color reads on the ${theme.id} theme's widgets`, () => {
    const named = shades(theme.dark);
    assert.deepEqual(Object.keys(named).sort(), [...NAMES].sort());
    const share = theme.dark ? 0.16 : 0.09;
    for (const [name, c] of [...Object.entries(named), ["control", theme.tokens.control]]) {
      const tint = mix(c, share, theme.tokens.widgetBg);
      // The bar, the thumb's ring and a switch that is on, against the widget: 3:1 (WCAG 2.2 non-text).
      assert.ok(contrast(c, tint) >= 3, `${name} ${c} on ${tint}: ${contrast(c, tint).toFixed(2)}`);
      // The widget's name and value on its tint: 4.5:1.
      assert.ok(contrast(theme.tokens.widgetText, tint) >= 4.5, `text on ${name}'s tint ${tint}`);
    }
  });
}
