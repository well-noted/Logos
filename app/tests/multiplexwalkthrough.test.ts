import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { anchorsOf, parseTour } from "../src/walkthrough/tours";

// The multiplex walkthrough: four linked parts in the multiplex walkthrough example, not built-in tours. A student adds each
// one (Help › Walkthroughs › Open a walkthrough file…). Parts 1 to 3 open NetLogo library models (their widgets are not in the
// repository, so the widgets they point at are listed here); part 4 opens models of this repository, which are checked.
const DIR = "../examples/multiplex-walkthrough";
const PARTS = [
  { file: "multiplex-1-layers.lgw", title: "Multiplex networks 1/4: Layers in a few lines", library: ["setup"], models: [] as string[] },
  { file: "multiplex-2-team-assembly.lgw", title: "Multiplex networks 2/4: Layers for a model you know", library: ["setup", "layout?"], models: [] },
  { file: "multiplex-3-payoff.lgw", title: "Multiplex networks 3/4: Who is a target, and what removing them costs", library: ["setup", "layout?"], models: [] },
  {
    file: "multiplex-4-real-data.lgw",
    title: "Multiplex networks 4/4: Real data, and layers built in",
    library: [],
    models: ["../examples/alaska-mixed-economies/alaska-mixed-economies.nlogox", "../examples/hohokam-irrigation/hohokam-villages.nlogox"],
  },
];

function sources(dir: string): string {
  return readdirSync(dir, { withFileTypes: true })
    .map((e) => (e.isDirectory() ? sources(join(dir, e.name)) : /\.tsx?$/.test(e.name) ? readFileSync(join(dir, e.name), "utf8") : ""))
    .join("\n");
}

/** Anchors the app makes from a name (`data-tour={`tab.${…}`}`), by family. */
const FAMILIES: Record<string, string[]> = {
  "tab.": ["interface", "info", "code", "flowchart"],
  "menu.": ["file", "edit", "view", "model", "run", "tools", "help"],
};

for (const part of PARTS) {
  const path = join(DIR, part.file);
  test(`${part.title} reads without a problem and has its steps`, { skip: !existsSync(path) }, () => {
    const { tour, problems } = parseTour(readFileSync(path, "utf8"));
    assert.deepEqual(problems, []);
    assert.ok(tour);
    assert.equal(tour!.title, part.title);
    assert.ok(tour!.steps.length >= 10);
    assert.ok(tour!.finish.questions.length >= 3);
    for (const s of tour!.steps) for (const im of s.images) assert.ok(existsSync(join(DIR, im.src)), `${im.src} is beside the walkthrough`);
  });

  test(`${part.title} points only at controls the app has, and at widgets the models have`, { skip: !existsSync(path) }, () => {
    const { tour } = parseTour(readFileSync(path, "utf8"));
    const code = sources("src");
    const widgetText = part.models.map((m) => {
      const model = readFileSync(m, "utf8");
      return model.slice(model.indexOf("<widgets>"), model.indexOf("</widgets>"));
    });
    for (const a of anchorsOf(tour!)) {
      if (a.startsWith("widget:")) {
        const name = a.slice("widget:".length);
        const ok =
          name === "view" ||
          part.library.includes(name) ||
          widgetText.some((w) => w.includes(`display="${name}"`) || w.includes(`variable="${name}"`));
        assert.ok(ok, `${a} is a widget of the model`);
      } else {
        const family = Object.keys(FAMILIES).find((f) => a.startsWith(f) && FAMILIES[f].includes(a.slice(f.length)));
        assert.ok(code.includes(`data-tour="${a}"`) || (family !== undefined && code.includes(`data-tour={\`${family}\${`)), `${a} is a data-tour anchor in the app`);
      }
    }
  });

  // Each part names the next one by its file name, and that file exists.
  test(`${part.title} names the next part's file`, { skip: !existsSync(path) }, () => {
    const i = PARTS.indexOf(part);
    if (i === PARTS.length - 1) return;
    assert.ok(readFileSync(path, "utf8").includes(PARTS[i + 1].file), `${part.file} names ${PARTS[i + 1].file}`);
  });
}

// Every number a part quotes from a check is in numbers.json, so a number can't drift from what NetLogo gave.
test("the numbers the text quotes are the ones numbers.json holds", { skip: !existsSync(join(DIR, "numbers.json")) }, () => {
  const numbers = JSON.parse(readFileSync(join(DIR, "numbers.json"), "utf8")) as Record<string, unknown>;
  const text = (f: string) => readFileSync(join(DIR, f), "utf8");
  const has = (f: string, s: string) => assert.ok(text(f).includes(s), `${f} quotes ${s}`);
  has("multiplex-1-layers.lgw", `**${numbers["p1.interconnectedness"]}**`);
  has("multiplex-1-layers.lgw", `**${numbers["p1.interconnectedness-after"]}**`);
  has("multiplex-1-layers.lgw", `**${numbers["p1.relative-after"]}**`);
  has("multiplex-2-team-assembly.lgw", `**[${(numbers["p2.newcomer-mixed-incumbent-repeat-ties"] as string[]).join(" ")}]**`);
  has("multiplex-2-team-assembly.lgw", `**${numbers["p2.largest-component-share"]}**`);
  has("multiplex-2-team-assembly.lgw", `**${numbers["p2.turtles-in-0-1-2-3-4-layers"]}**`);
  has("multiplex-3-payoff.lgw", `**${numbers["p3.top-5-turtles-by-layer-count"]}**`);
  const t = numbers["p3.targeted-relative-links-largest"] as string[];
  has("multiplex-3-payoff.lgw", `**${t[0]}**`);
  has("multiplex-3-payoff.lgw", `**${t[1]}**`);
  const r = numbers["p3.random-relative-links-largest"] as string[];
  has("multiplex-3-payoff.lgw", `**${r[0]}**`);
  has("multiplex-3-payoff.lgw", `**${r[1]}**`);
  // Part 4 and the rest of part 3: monitors show up to three decimals without trailing zeros.
  const short = (v: string) => String(Math.round(Number(v) * 1000) / 1000);
  const p4 = (k: string) => (numbers[k] as string[]);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.alaska.households-targeted-44.relative-left")[0])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.alaska.households-random-44.relative-left")[0])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.alaska.relations-targeted-2.relative-left")[0])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.alaska.species-targeted-2.relative-left")[0])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.alaska.relations-targeted-2-flow.relative-left")[0])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.alaska.interconnectedness-households-kaktovik")[0])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.alaska.interconnectedness-households-venetie")[0])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.hohokam.none.after-2-cycles")[1])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.hohokam.flow.after-break")[1])}**`);
  has("multiplex-4-real-data.lgw", `**${short(p4("p4.hohokam.flow.after-2-cycles")[1])}**`);
  has("multiplex-3-payoff.lgw", `**${numbers["p3.remove-layer.repeat-ties.relative-links"] ? (numbers["p3.remove-layer.repeat-ties.relative-links"] as string[])[0] : ""}**`);
  has("multiplex-3-payoff.lgw", `**${(numbers["p3.remove-layer.mixed-ties.relative-links"] as string[])[0]}**`);
  has("multiplex-3-payoff.lgw", `**${numbers["p2.interconnectedness"]}**`.replace("p2.", "")) ;
});
