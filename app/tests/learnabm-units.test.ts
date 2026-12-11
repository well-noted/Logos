// Learn ABM units 2 to 6: every unit loads, opens the starter it names, and every check a step makes can be
// met by the unit's own models: widget checks against the starter's widgets (the slider has that value, the
// chooser has that choice), code checks against the finished model's code and not already met by the starter's.
// The models themselves are run in NetLogo 7.0.4 by examples/learn-abm/tests/test_models.py.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { STARTERS, UNITS } from "../src/walkthrough/learnabm";
import { LEARN_ABM_TOURS } from "../src/walkthrough/engine";
import { checkMet, parseTour } from "../src/walkthrough/tours";
import type { TourCheck } from "../src/walkthrough/tours";

const DIR = "../examples/learn-abm";
/** unit: [starter name, the finished model's file]. Unit 4 is one program: its finished model is its starter. */
const UNIT_MODELS: Record<number, { starter: string; finished: string }> = {
  2: { starter: "neighbors", finished: "unit-2/neighbors.nlogox" },
  3: { starter: "footpaths", finished: "unit-3/footpaths.nlogox" },
  4: { starter: "give-and-take", finished: "unit-4/give-and-take-starter.nlogox" },
  5: { starter: "shifting-fields", finished: "unit-5/shifting-fields.nlogox" },
  6: { starter: "rewire-and-spread", finished: "unit-6/rewire-and-spread.nlogox" },
};
const read = (rel: string) => readFileSync(`${DIR}/${rel}`, "utf8");
const codeOfXml = (xml: string) => /<code><!\[CDATA\[([\s\S]*?)\]\]><\/code>/.exec(xml)![1];
/** The code as a check reads it (tourfacts.ts codeOf): comments left out, brackets spaced. */
const readCode = (code: string) => code.split(/\r?\n/).map((l) => l.replace(/;.*$/, "")).join("\n").replace(/\[/g, " [ ").replace(/\]/g, " ] ");
const fact = (subject: string, code: string): string => {
  switch (subject) {
    case "code": return readCode(code);
    case "breeds": return String((readCode(code).match(/(?<![a-z-])breed \s*\[/g) ?? []).length);
    case "procedures": return String((readCode(code).match(/(^|\s)(to|to-report)\s+[^\s\[]/g) ?? []).length);
    case "comments": return String((code.match(/;/g) ?? []).length);
    case "changed": return String((code.match(/;\s*CHANGED/gi) ?? []).length);
  }
  throw new Error(subject);
};

interface Widget { kind: "slider" | "switch" | "chooser" | "monitor" | "button" | "plot"; name: string; min?: number; max?: number; step?: number; choices?: string[] }
function widgetsOf(xml: string): Widget[] {
  const out: Widget[] = [];
  const attr = (tag: string, a: string) => new RegExp(`\\b${a}="([^"]*)"`).exec(tag)?.[1];
  for (const m of xml.matchAll(/<slider\b[^>]*>/g)) out.push({ kind: "slider", name: attr(m[0], "display")!, min: Number(attr(m[0], "min")), max: Number(attr(m[0], "max")), step: Number(attr(m[0], "step")) });
  for (const m of xml.matchAll(/<switch\b[^>]*>/g)) out.push({ kind: "switch", name: attr(m[0], "display")! });
  for (const m of xml.matchAll(/<chooser\b[^>]*>([\s\S]*?)<\/chooser>/g)) out.push({ kind: "chooser", name: attr(m[0].split(">")[0], "display")!, choices: [...m[1].matchAll(/value="([^"]*)"/g)].map((c) => c[1]) });
  for (const m of xml.matchAll(/<monitor\b[^>]*>/g)) out.push({ kind: "monitor", name: attr(m[0], "display")! });
  for (const m of xml.matchAll(/<button\b[^>]*>/g)) out.push({ kind: "button", name: attr(m[0], "display")! });
  for (const m of xml.matchAll(/<plot\b[^>]*>/g)) out.push({ kind: "plot", name: attr(m[0], "display")! });
  return out;
}

function tourOf(unit: number) {
  const e = LEARN_ABM_TOURS.find((t) => t.id === `learn-abm-${unit}`);
  assert.ok(e, `unit ${unit} is registered in LEARN_ABM_TOURS`);
  return e!.tour;
}

test("units 2 to 6 are registered, each opens its own starter first, and the starters are the files in examples/learn-abm", () => {
  assert.equal(LEARN_ABM_TOURS.length, 7);
  for (const [n, m] of Object.entries(UNIT_MODELS)) {
    const tour = tourOf(Number(n));
    const first = tour.steps.flatMap((s) => s.open).find((o) => o.kind === "starter");
    assert.ok(first && first.kind === "starter" && first.name === m.starter, `unit ${n} opens starter ${m.starter}`);
    const st = STARTERS[m.starter];
    assert.equal(st.text, read(`unit-${n}/${st.file}`), `${m.starter} is the bundled file`);
    assert.equal(st.folder, `Learn ABM/Unit ${n}`);
    assert.ok(UNITS[Number(n)].tour === `learn-abm-${n}`);
  }
});

test("a starter's code is a model that runs: it has setup and go with something in them (unit 1's is empty on purpose)", () => {
  for (const [n, m] of Object.entries(UNIT_MODELS)) {
    const code = codeOfXml(STARTERS[m.starter].text);
    assert.match(code, /to setup\s+\S/, `${m.starter}: setup`);
    assert.match(code, /to go\s+\S/, `${m.starter}: go`);
    assert.ok(!/to setup\s+end/.test(code), `unit ${n}: setup is not empty`);
  }
});

test("every check a unit makes can be met: widgets exist with that value, code checks hold in the finished model and not in the starter", () => {
  for (const [n, m] of Object.entries(UNIT_MODELS)) {
    const starterXml = STARTERS[m.starter].text, finishedXml = read(m.finished);
    const starterCode = codeOfXml(starterXml), finishedCode = codeOfXml(finishedXml);
    const widgets = widgetsOf(starterXml);
    const finishedWidgets = widgetsOf(finishedXml);
    const find = (name: string, ws = widgets) => ws.find((w) => w.name === name);
    const tour = tourOf(Number(n));
    for (const s of tour.steps) {
      for (const c of s.checks as TourCheck[]) {
        const where = `unit ${n}, step "${s.title}", check "${c.subject} ${c.op} ${c.value}"`;
        if (["code", "breeds", "procedures", "comments", "changed"].includes(c.subject)) {
          assert.ok(checkMet(c, fact(c.subject, finishedCode)), `${where}: the finished model does not meet it`);
          assert.ok(!checkMet(c, fact(c.subject, starterCode)), `${where}: the starter already meets it`);
        } else if (c.subject.startsWith("widget:")) {
          const name = c.subject.slice(7);
          const w = find(name, finishedWidgets);
          assert.ok(w, `${where}: no widget ${name}`);
          assert.ok(find(name), `${where}: the starter has no widget ${name} (the learner would have to build it)`);
          // A monitor's text is its label and number; the card compares those as numbers for > >= < <= only (readNumeric).
          if (w!.kind === "monitor") assert.ok(!["=", "!="].includes(c.op) || c.value === "", `${where}: a monitor is compared with >= and <=, not =`);
          if (c.value.startsWith("@")) assert.ok(find(c.value.slice(8)), `${where}: no widget ${c.value}`);
          else if (w!.kind === "slider" && c.op === "=") {
            const v = Number(c.value);
            assert.ok(v >= w!.min! && v <= w!.max!, `${where}: outside ${w!.min}..${w!.max}`);
            const k = (v - w!.min!) / w!.step!;
            assert.ok(Math.abs(k - Math.round(k)) < 1e-9, `${where}: not a multiple of the step ${w!.step} from ${w!.min}`);
          } else if (w!.kind === "switch") assert.ok(["on", "off"].includes(c.value), where);
          else if (w!.kind === "chooser") assert.ok(w!.choices!.includes(c.value), `${where}: choices are ${w!.choices}`);
        } else if (c.subject === "sweep.vary") {
          const w = find(c.value);
          assert.ok(w && w.kind === "slider", `${where}: not a slider`);
        } else if (c.subject === "sweep.values") {
          const sub = tour.steps.find((x) => x.checks.includes(c))!;
          const vary = sub.checks.find((x) => x.subject === "sweep.vary");
          const w = vary && find(vary.value);
          assert.ok(w, `${where}: no sweep.vary beside it`);
          for (const v of c.value.split(",").map((x) => Number(x.trim()))) assert.ok(v >= w!.min! && v <= w!.max!, `${where}: ${v} outside ${w!.min}..${w!.max}`);
        }
      }
    }
  }
});

test("a unit's step can be done by the starter: every widget a step points at is in it", () => {
  for (const [n, m] of Object.entries(UNIT_MODELS)) {
    const names = new Set(widgetsOf(STARTERS[m.starter].text).map((w) => w.name));
    for (const s of tourOf(Number(n)).steps) for (const a of [...s.point, ...s.also, ...s.near]) {
      if (a.startsWith("widget:") && a !== "widget:view") assert.ok(names.has(a.slice(7)), `unit ${n}, ${s.title}: no widget ${a.slice(7)}`);
    }
  }
});

test("every unit has the standard length, a finish with questions, and says in its Info how to cite and who holds the copyright", () => {
  for (const [n, m] of Object.entries(UNIT_MODELS)) {
    const { tour, problems } = parseTour(readFileSync(`src/tours/learn-abm/unit-${n}.lgw`, "utf8"));
    assert.deepEqual(problems, []);
    assert.ok(tour!.steps.length >= 12, `unit ${n} has ${tour!.steps.length} steps`);
    assert.ok(tour!.finish.questions.length >= 3);
    const info = /<info><!\[CDATA\[([\s\S]*?)\]\]><\/info>/.exec(STARTERS[m.starter].text)![1];
    for (const h of ["## What is it?", "## How it works", "## Assumptions", "## How to use it", "## How to cite", "## Credits and references", "## Copyright and license"]) assert.ok(info.includes(h), `${m.starter}: Info lacks ${h}`);
    assert.ok(info.includes("Copyright 2026 Thomas Tuoti."));
  }
});

import { showsLearnAbm } from "../src/roles/roles";

test("the Learn ABM course shows to a student and to someone who skipped the role question, not to other roles alone", () => {
  assert.equal(showsLearnAbm(["student"]), true);
  assert.equal(showsLearnAbm([]), true);
  assert.equal(showsLearnAbm(["student", "researcher"]), true);
  assert.equal(showsLearnAbm(["researcher"]), false);
  assert.equal(showsLearnAbm(["instructor"]), false);
});

test("a step that tells the learner what to tick under Record names the monitor labels the sweep form shows, and each is a monitor of the starter", () => {
  const forms: Record<number, string[]> = { 4: ["% helpers", "agents"], 6: ["% ever sick", "path length"] };
  for (const [n, labels] of Object.entries(forms)) {
    const text = readFileSync(`src/tours/learn-abm/unit-${n}.lgw`, "utf8");
    const record = text.split(/\r?\n/).filter((l) => /Record at the end|Record \*\*/.test(l)).join(" ");
    const xml = STARTERS[UNIT_MODELS[Number(n)].starter].text;
    for (const l of labels) {
      assert.ok(record.includes(`**${l}**`), `unit ${n}: the Record line names **${l}**`);
      assert.ok(xml.includes(`display="${l}"`), `unit ${n}: the starter has a monitor ${l}`);
    }
  }
});

import { applyLatch, isLatched } from "../src/walkthrough/tours";

test("a check on a form, a tab or a document stays ticked once met in the step; a value the learner sets does not", () => {
  assert.ok(isLatched("sweep.runs") && isLatched("sweep.form") && isLatched("run.progress") && isLatched("doc") && isLatched("experiments.metrics"));
  assert.ok(!isLatched("widget:cost") && !isLatched("ticks") && !isLatched("code") && !isLatched("applied") && !isLatched("changed"));
  const checks = [{ subject: "sweep.form" }, { subject: "widget:cost" }];
  const held: boolean[] = [];
  assert.deepEqual(applyLatch(checks, [{ met: true }, { met: true }], held).map((c) => c.met), [true, true]);
  // the form closes and the slider is moved: the form's tick stays, the slider's goes
  assert.deepEqual(applyLatch(checks, [{ met: false }, { met: false }], held).map((c) => c.met), [true, false]);
  assert.deepEqual(applyLatch(checks, [{ met: false }, { met: false }], []).map((c) => c.met), [false, false], "a new step starts with nothing held");
});

test("the steps that write code mark them with CHANGED, never with a bare comment count, and 'applied' is not the only check of a step that starts ticked", () => {
  for (const n of [2, 3, 4, 5, 6]) {
    const tour = tourOf(n);
    for (const s of tour.steps) {
      assert.ok(!s.checks.some((c) => c.subject === "comments"), `unit ${n}, ${s.title}: a comment count depends on what the starter held`);
      const applied = s.checks.some((c) => c.subject === "applied");
      if (applied) assert.ok(s.checks.length > 1, `unit ${n}, ${s.title}: applied alone is met by the untouched starter`);
    }
  }
});

test("Esc pauses a walkthrough with a chip to go on, and the chips sit at the left so a dialog's own buttons stay free", () => {
  const card = readFileSync("src/walkthrough/card.tsx", "utf8");
  assert.match(card, /if \(!activeTour\.value\?\.paused\) pauseTour\(true\)/);
  assert.ok(!/Leave the walkthrough; Logos keeps your place \(Esc\)/.test(card));
  assert.match(card, /<div class="wt-chip open" role="dialog" aria-label=\{\$t\("tourcard\.walkthrough_paused"\)\} style=\{\{ left:/);
  assert.match(card, /slot: "dock:bottom-left"/);
});

test("a check on a drop-down shows its choice in the hint, not the number the drop-down holds", () => {
  const facts = readFileSync("src/walkthrough/facts.ts", "utf8");
  assert.match(facts, /now: label \?\? now/);
});
