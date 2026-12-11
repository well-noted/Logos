// Learn ABM (learnabm.ts, src/tours/learn-abm): the units' walkthroughs read without a problem, point
// at controls that exist in the model each opens, and open only starters the app bundles.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { STARTERS, UNITS, starterPath } from "../src/walkthrough/learnabm";
import { anchorsOf, blocks, parseTour } from "../src/walkthrough/tours";
import { SETTINGS_PAGES, TABS, PANELS, MODES } from "../src/walkthrough/tours";

const DIR = "src/tours/learn-abm";
const files = readdirSync(DIR).filter((f) => f.endsWith(".lgw"));
const tours = files.map((f) => ({ file: f, text: readFileSync(join(DIR, f), "utf8") }));

function sources(dir: string, out: string[] = []): string[] {
  for (const f of readdirSync(dir)) {
    const p = join(dir, f);
    if (statSync(p).isDirectory()) sources(p, out);
    else if (/\.tsx?$/.test(f)) out.push(readFileSync(p, "utf8"));
  }
  return out;
}
const SRC = sources("src").join("\n");
const LITERAL = new Set([...SRC.matchAll(/data-tour="([^"]+)"/g)].map((m) => m[1]));
const FAMILIES: Record<string, string[] | null> = {
  "tab.": TABS, "panel.": PANELS, "mode.": MODES, "settings.": SETTINGS_PAGES, "menu.": ["file", "edit", "view", "model", "run", "tools", "help"], "widget:": null,
};
const LIBRARY = [process.env.LOGOS_TEST_NETLOGO_MODELS, "C:/Program Files/NetLogo 7.0.4/models", "/opt/netlogo-7.0.4/models"].find((d) => d && existsSync(d));

test("every unit that has a walkthrough file is listed, and every file is imported by tourengine", () => {
  for (const { file } of tours) {
    const id = `learn-abm-${file.replace(/^unit-|\.lgw$/g, "")}`;
    assert.ok(UNITS.some((u) => u.tour === id), `${file}: no unit ${id} in learnabm.ts`);
    assert.match(SRC, new RegExp(`from "\\.\./tours/learn-abm/${file.replace(".", "\\.")}"`), `${file} isn't bundled by tourengine.tsx`);
  }
  assert.equal(UNITS.length, 7);
  assert.deepEqual(UNITS.map((u) => u.tour), [0, 1, 2, 3, 4, 5, 6].map((n) => `learn-abm-${n}`));
});

test("the units' walkthroughs are for students and read without a problem", () => {
  for (const { file, text } of tours) {
    const { tour, problems } = parseTour(text);
    assert.deepEqual(problems, [], file);
    assert.ok(tour && tour.summary && tour.time && tour.steps.length >= 5, file);
    assert.deepEqual(tour!.for, ["student"], `${file} is for students`);
    assert.ok(tour!.chapters.some((c) => /^assignment$/i.test(c.title)), `${file}: its last chapter is the assignment`);
    assert.ok(tour!.finish.questions.length >= 2, `${file}: finish questions`);
  }
});

test("a written answer has a model answer, and every assignment step checks something or asks for words", () => {
  for (const { file, text } of tours) {
    const tour = parseTour(text).tour!;
    for (const s of tour.steps) if (s.write) assert.ok(s.write.model.length > 40 || s.checks.some((c) => c.subject === "answer"), `${file}: ${s.title} has a write: with no model answer`);
    const first = tour.chapters.find((c) => /^assignment$/i.test(c.title))!.first;
    for (const s of tour.steps.slice(first)) assert.ok(s.checks.length > 0 || s.write || s.point.length > 0, `${file}: assignment step ${s.title} asks for nothing`);
  }
});

test("a unit opens only starters the app bundles, and each starter is a real model", () => {
  for (const { file, text } of tours) {
    for (const s of parseTour(text).tour!.steps) for (const a of s.open) if (a.kind === "starter") assert.ok(STARTERS[a.name], `${file}: no starter ${a.name}`);
  }
  for (const [name, st] of Object.entries(STARTERS)) {
    assert.match(st.text, /^<\?xml/, name);
    assert.match(st.text, /<model version="NetLogo 7/, name);
    assert.ok(!/logos/i.test(st.text), `${name}: a model carries no Logos branding`);
    // Unit 1's starter is empty (the learner writes the model); the later units' starters run, and the unit changes them.
    if (name === "three-little-pigs") assert.ok(/to setup\s+end/.test(st.text), `${name}: the starter's code is empty`);
    else assert.ok(/to setup\s+\S/.test(st.text) && !/to setup\s+end/.test(st.text), `${name}: the starter's code runs`);
  }
  assert.equal(starterPath("C:\\Users\\a\\Documents\\", STARTERS["three-little-pigs"]), "C:\\Users\\a\\Documents/Learn ABM/Unit 1/three-little-pigs-starter.nlogox");
});

test("every anchor a unit points at is in the app, and the widgets are in the model it opens", () => {
  for (const { file, text } of tours) {
    const tour = parseTour(text).tour!;
    for (const a of anchorsOf(tour)) {
      if (LITERAL.has(a)) continue;
      const fam = Object.keys(FAMILIES).find((f) => a.startsWith(f));
      assert.ok(fam, `${file}: no control has data-tour="${a}"`);
      const names = FAMILIES[fam!];
      if (names) assert.ok(names.includes(a.slice(fam!.length)), `${file}: ${a}`);
    }
    // Widgets: in the starter (the unit opens it) or in the library model.
    let model: string | null = null;
    for (const s of tour.steps) {
      for (const o of s.open) {
        if (o.kind === "starter") model = STARTERS[o.name].text;
        if (o.kind === "library" && LIBRARY) model = readFileSync(join(LIBRARY, o.path), "utf8");
      }
      for (const a of [...s.point, ...s.also, ...s.near]) {
        if (!a.startsWith("widget:") || !model || a === "widget:view") continue;
        const w = a.slice(7);
        assert.ok(model.includes(`display="${w}"`) || model.includes(`variable="${w}"`) || model.includes(`>${w}</button>`) || model.includes(`display="${w}">`), `${file}: ${s.title}: the model has no widget ${w}`);
      }
    }
  }
});

test("a fenced block in a step is code, kept as it is", () => {
  const b = blocks(["Type this:", "", "```", "to setup", "  clear-all", "", "end", "```", "", "Then press **Apply**."].join("\n"));
  assert.deepEqual(b.map((x) => x.kind), ["p", "pre", "p"]);
  assert.equal((b[1] as { text: string }).text, "to setup\n  clear-all\n\nend");
});

test("write: and model: belong together", () => {
  const { tour, problems } = parseTour(["---", "title: T", "---", "## Ask", "write: Say it.", "model: Like this.", "Text."].join("\n"));
  assert.deepEqual(problems, []);
  assert.deepEqual([tour!.steps[0].write?.prompt, tour!.steps[0].write?.model], ["Say it.", "Like this."]);
  const bad = parseTour(["---", "title: T", "---", "## Ask", "model: Orphan.", "Text."].join("\n"));
  assert.equal(bad.problems.length, 1);
});

test("a step's write: and model: lines are header fields, not text after the body", () => {
  for (const { file, text } of tours) {
    for (const s of parseTour(text).tour!.steps) {
      const words = [...s.text, ...s.more].map((b) => (b.kind === "p" ? b.inlines.map((i) => i.text).join("") : b.kind === "ul" ? b.items.map((it) => it.map((i) => i.text).join("")).join(" ") : b.text)).join(" ");
      assert.ok(!/(^|\s)(write|model): /.test(words), `${file}, step "${s.title}": write:/model: sits after the text and shows as plain words; put it under the step's other fields`);
    }
  }
});

// ---- facts and anchors for the walkthrough wording (applied, ticks-since-setup, monitor numbers) ----
import { armFreshRun, noteTicks, readNumeric, ticksSinceSetup } from "../src/walkthrough/fresh";
import { CHECK_FACTS, checkMet, parseCheck } from "../src/walkthrough/tours";

test("`applied` and `ticks-since-setup` are facts a check can read, and the Apply button is an anchor", () => {
  for (const f of ["applied", "ticks-since-setup"]) assert.ok(CHECK_FACTS.includes(f), f);
  const c = parseCheck("applied = yes | The code is applied | Press Apply.", 1);
  assert.equal(typeof c, "object");
  assert.equal(checkMet({ op: "=", value: "yes" }, "yes"), true);
  assert.equal(checkMet({ op: "=", value: "yes" }, "no"), false);
  assert.ok(LITERAL.has("code.apply"), "the Apply button carries data-tour=code.apply");
  assert.match(SRC, /case "applied": return model\.value \? \(notApplied\.value \? "no" : "yes"\) : null/);
});

test("a ticks check cannot be met by an earlier run", () => {
  noteTicks(null); armFreshRun(312);                 // the step opens with the counter at 312
  assert.equal(ticksSinceSetup(312), "0");
  assert.equal(checkMet({ op: ">=", value: "300" }, ticksSinceSetup(312)), false);
  noteTicks(0);                                       // the learner presses setup
  assert.equal(ticksSinceSetup(0), "0");
  noteTicks(5); assert.equal(ticksSinceSetup(5), "5");
  noteTicks(301);
  assert.equal(checkMet({ op: ">=", value: "300" }, ticksSinceSetup(301)), true);
  armFreshRun(0);                                     // a step that opens right after a setup
  noteTicks(40); assert.equal(ticksSinceSetup(40), "40");
  armFreshRun(40); noteTicks(3);                      // a setup that left the counter lower
  assert.equal(ticksSinceSetup(3), "3");
  assert.equal(ticksSinceSetup(null), null);
});

test("a monitor's label and number compare as a number for > >= < <=", () => {
  assert.equal(readNumeric(">", "agents0"), "0");
  assert.equal(checkMet({ op: ">", value: "10" }, readNumeric(">", "agents0")), false);
  assert.equal(checkMet({ op: ">", value: "10" }, readNumeric(">", "agents 38")), true);
  assert.equal(readNumeric(">=", "12"), "12");
  assert.equal(readNumeric("=", "agents0"), "agents0");
  assert.equal(readNumeric(">", null), null);
});

test("a drop-down check can name the choice by its words as well as its number", () => {
  assert.equal(checkMet({ op: "=", value: "satisficing" }, "2", "satisficing"), true);
  assert.equal(checkMet({ op: "=", value: "satisficing" }, "1", "random-utility"), false);
  assert.equal(checkMet({ op: "!=", value: "satisficing" }, "2", "satisficing"), false);
  assert.equal(checkMet({ op: "=", value: "2" }, "2", "satisficing"), true);
  assert.equal(checkMet({ op: "=", value: "1" }, "1"), true);
});
