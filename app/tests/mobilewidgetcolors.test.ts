// The phone companion colors its sliders as the desktop does (docs/mobile-widget-colors.md): a
// slider's color is `colorCss(color)`, a `var(--wc-<name>)` the phone's stylesheet must define, and
// a slider without one uses the theme's `control`. The phone keeps its own copy of the palette, so
// this test keeps it equal to the desktop's (styles.css) and its control colors to the default
// themes' (themes.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { BUILT_IN } from "../src/themes";
import { NAMES, colorCss } from "../src/interface/widgetcolors";

/** The `--wc-<name>: #rrggbb` declarations in order of appearance. */
function shades(css: string): [string, string][] {
  return [...css.matchAll(/--wc-([a-z]+):\s*(#[0-9a-f]{6})/g)].map((m) => [m[1], m[2]]);
}

const mobile = readFileSync("src/mobile/mobile.css", "utf8");
const desktop = readFileSync("src/styles.css", "utf8");

test("a slider's color is a variable or a hex the phone can use", () => {
  assert.equal(colorCss("violet"), "var(--wc-violet)");
  assert.equal(colorCss("Purple"), "var(--wc-violet)");
  assert.equal(colorCss("15"), "var(--wc-red)");
  assert.equal(colorCss("#A1B2C3"), "#a1b2c3");
  assert.equal(colorCss(null), null);
  assert.equal(colorCss("chartreuse"), null);
});

test("the phone's palette is the desktop's: 14 names, a light shade and a dark one each", () => {
  const from = desktop.indexOf("NetLogo's 14 base colors");
  const to = desktop.indexOf(".w-switch {", from);
  assert.ok(from > 0 && to > from, "the desktop palette block moved");
  const desktopShades = shades(desktop.slice(from, to));
  const dark = mobile.indexOf("prefers-color-scheme: dark");
  assert.ok(dark > 0, "the phone has no dark scheme");
  const light = shades(mobile.slice(0, dark));
  const night = shades(mobile.slice(dark));
  assert.deepEqual(desktopShades.slice(0, NAMES.length).map(([n]) => n), [...NAMES]);
  assert.deepEqual(light, desktopShades.slice(0, NAMES.length), "light shades");
  assert.deepEqual(night, desktopShades.slice(NAMES.length), "dark shades");
});

test("the phone's slider color is the default themes' control color", () => {
  const dark = mobile.indexOf("prefers-color-scheme: dark");
  const control = (css: string) => /--control:\s*(#[0-9a-f]{6})/.exec(css)?.[1];
  const light = BUILT_IN.find((t) => !t.highContrast && !t.dark);
  const night = BUILT_IN.find((t) => !t.highContrast && t.dark);
  assert.ok(light && night);
  assert.equal(control(mobile.slice(0, dark)), light.tokens.control);
  assert.equal(control(mobile.slice(dark)), night.tokens.control);
});

test("every range input on the phone follows the slider color, else the control color", () => {
  assert.match(mobile, /input\[type="range"\]\s*\{[^}]*accent-color:\s*var\(--wc,\s*var\(--control\)\)/);
});
