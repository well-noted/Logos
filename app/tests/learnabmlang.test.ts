// The Learn ABM units in other languages (src/tours/learn-abm/<code>/unit-N.lgw, tourengine.tsx
// picks one by the app's language): each is the English unit with only its words changed. The
// same steps, chapters and questions in the same order (a saved place and a completion record hold
// whatever the language), the same opens, anchors and checks, the same code, and the interface
// labels it names in bold as the app shows them in that language. A new check or step in an English
// unit fails here until every language has it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import en from "../src/i18n/en.json";
import { LANGUAGES } from "../src/i18n";
import { STARTERS } from "../src/walkthrough/learnabm";
import { parseTour, type Block, type Inline, type Tour } from "../src/walkthrough/tours";

const DIR = "src/tours/learn-abm";
const UNITS = [0, 1, 2, 3, 4, 5, 6];
const LANGS = readdirSync(DIR).filter((f) => statSync(join(DIR, f)).isDirectory());

const english = (n: number) => readFileSync(join(DIR, `unit-${n}.lgw`), "utf8");
const tourOf = (text: string): Tour => { const { tour, problems } = parseTour(text); assert.deepEqual(problems, []); return tour!; };

const inl = (bs: Block[]): Inline[] => bs.flatMap((b) => (b.kind === "p" ? b.inlines : b.kind === "ul" ? b.items.flat() : []));
const shape = (bs: Block[]) => bs.map((b) => (b.kind === "ul" ? `ul${b.items.length}` : b.kind === "pre" ? `pre:${b.text}` : "p"));
const codes = (bs: Block[]) => inl(bs).filter((i) => i.kind === "code").map((i) => i.text).sort();
const bolds = (bs: Block[]) => inl(bs).filter((i) => i.kind === "b").map((i) => i.text);

const byValue = new Map<string, string[]>();
for (const [k, v] of Object.entries(en as Record<string, string>)) byValue.set(v, [...(byValue.get(v) ?? []), k]);

/** The names a unit's model gives (widgets, plots, code), which stay English in every language. */
function modelNames(text: string): string {
  const starter = /^open: starter (\S+)/m.exec(text)?.[1];
  return starter ? STARTERS[starter].text.replace(/<info>[\s\S]*?<\/info>/, "") : "";
}
const NETLOGO = /^(turtles?|patch(es)?|links?|ticks?|breeds?|observer)$/;

test("every language the app offers has the seven Learn ABM units, and its chunk bundles them", () => {
  const wanted = LANGUAGES.map((l) => l.code).filter((c) => c !== "en").sort();
  assert.deepEqual(LANGS.slice().sort(), wanted);
  const engine = readFileSync("src/walkthrough/engine.tsx", "utf8");
  for (const lang of LANGS) {
    assert.match(engine, new RegExp(`import\\("\\.\./tours/learn-abm/${lang}/index"\\)`), `tourengine.tsx loads ${lang}`);
    const index = readFileSync(join(DIR, lang, "index.ts"), "utf8");
    for (const n of UNITS) {
      assert.ok(existsSync(join(DIR, lang, `unit-${n}.lgw`)), `${lang}: unit ${n}`);
      assert.match(index, new RegExp(`import u${n} from "\\./unit-${n}\\.lgw";`));
      assert.match(index, new RegExp(`"learn-abm-${n}": u${n}\\b`));
    }
  }
});

test("a translated unit has the English unit's steps, chapters, checks, anchors and code, in order", () => {
  for (const n of UNITS) {
    const e = tourOf(english(n));
    for (const lang of LANGS) {
      const where = `${lang} unit ${n}`;
      const t = tourOf(readFileSync(join(DIR, lang, `unit-${n}.lgw`), "utf8"));
      assert.ok(t.title && t.summary && t.time, `${where}: header`);
      assert.equal(!!t.needs, !!e.needs, `${where}: needs`);
      assert.deepEqual(t.for, e.for, where);
      assert.equal(t.steps.length, e.steps.length, `${where}: steps`);
      assert.deepEqual(t.chapters.map((c) => c.first), e.chapters.map((c) => c.first), `${where}: chapters`);
      assert.deepEqual(shape(t.goal), shape(e.goal), `${where}: the goal card`);
      e.steps.forEach((es, i) => {
        const ts = t.steps[i], at = `${where}, step ${i + 1} (${es.title})`;
        assert.ok(ts.title, at);
        assert.deepEqual(ts.open, es.open, `${at}: open`);
        assert.deepEqual([ts.point, ts.also, ts.near, ts.focus], [es.point, es.also, es.near, es.focus], `${at}: anchors`);
        assert.deepEqual(ts.checks.map((c) => [c.subject, c.op, c.value]), es.checks.map((c) => [c.subject, c.op, c.value]), `${at}: checks`);
        ts.checks.forEach((c, k) => {
          assert.ok(c.label, `${at}: check ${k + 1} has a label`);
          assert.equal(c.hint.includes("{value}"), es.checks[k].hint.includes("{value}"), `${at}: check ${k + 1} {value}`);
          assert.equal(!!c.hint, !!es.checks[k].hint, `${at}: check ${k + 1} hint`);
        });
        assert.deepEqual(ts.images.map((m) => m.src), es.images.map((m) => m.src), `${at}: images`);
        assert.equal(!!ts.write, !!es.write, `${at}: write`);
        if (es.write) assert.equal(!!ts.write!.model, !!es.write.model, `${at}: model answer`);
        assert.deepEqual(shape(ts.text), shape(es.text), `${at}: text blocks and code`);
        assert.deepEqual(shape(ts.more), shape(es.more), `${at}: more`);
        assert.deepEqual([...codes(ts.text), ...codes(ts.more)], [...codes(es.text), ...codes(es.more)], `${at}: inline code`);
      });
      assert.deepEqual(t.finish.questions.map((q) => q.wrong.length), e.finish.questions.map((q) => q.wrong.length), `${where}: questions`);
      assert.deepEqual(shape(t.finish.text), shape(e.finish.text), `${where}: finish text`);
      t.finish.questions.forEach((q, k) => assert.ok(q.text && q.right && q.why, `${where}: question ${k + 1}`));
    }
  }
});

test("a translated unit names the interface's labels as the app shows them in that language, and the model's own names in English", () => {
  for (const n of UNITS) {
    const text = english(n);
    const names = modelNames(text);
    const e = tourOf(text);
    for (const lang of LANGS) {
      const cat = JSON.parse(readFileSync(`src/i18n/${lang}.json`, "utf8")) as Record<string, string>;
      const t = tourOf(readFileSync(join(DIR, lang, `unit-${n}.lgw`), "utf8"));
      e.steps.forEach((es, i) => {
        const have = new Set(bolds([...t.steps[i].text, ...t.steps[i].more]));
        for (const b of bolds([...es.text, ...es.more])) {
          const isName = NETLOGO.test(b) || new RegExp(`(^|[^A-Za-z0-9?_-])${b.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}($|[^A-Za-z0-9?_-])`).test(names);
          const parts = b.split(/\s*›\s*/).map((p) => byValue.get(p));
          if (isName || !parts.every(Boolean)) continue;
          let ok = [""];
          parts.forEach((ks, j) => { ok = ok.flatMap((pre) => [...new Set(ks!.map((k) => cat[k]))].map((x) => (j ? `${pre} › ${x}` : x))); });
          assert.ok(ok.some((x) => have.has(x)), `${lang} unit ${n}, step ${i + 1}: **${b}** should read ${ok.map((x) => `**${x}**`).join(" or ")}`);
        }
      });
    }
  }
});
