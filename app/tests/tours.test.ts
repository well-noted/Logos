// Walkthroughs: the file format, and the built-in walkthroughs against the app. A built-in
// walkthrough that points at an anchor the app no longer has fails here, so a tour breaks the
// build instead of a newcomer's first hour.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { MISSING_GRACE_MS, MODES, PANELS, TABS, anchorsOf, blocks, checkMet, inlines, isTourFile, libraryPathOk, missingLongEnough, parseTour, relativeTo, tourCommandAllowed, validAnchor } from "../src/walkthrough/tours";
import { SETTINGS } from "../src/settings/settingspages";
import { MAX_BUILT_IN_MEDIA_BYTES, TOUR_MEDIA } from "../src/tours/media";

const TOURS = "src/tours";

function sources(dir: string, out: string[] = []): string[] {
  for (const f of readdirSync(dir)) {
    const p = join(dir, f);
    if (statSync(p).isDirectory()) sources(p, out);
    else if (/\.tsx?$/.test(f)) out.push(readFileSync(p, "utf8"));
  }
  return out;
}

const SRC = sources("src").join("\n");
/** `data-tour="name"` written out in the app's code. */
const LITERAL = new Set([...SRC.matchAll(/data-tour="([^"]+)"/g)].map((m) => m[1]));
/** `data-tour={`family.${…}`}` (or `"data-tour": `…` in props): anchors made from a name, by their family. */
const FAMILIES = new Set([...SRC.matchAll(/data-tour(?:=\{|": )`([a-z.-]+[.:])\$\{/g)].map((m) => m[1]));

/** Anchors a walkthrough may point at before the app defines them (the step shows its card in the
 * middle). Keep it empty. */
const PENDING = new Set<string>([]);

/** The names a family of anchors takes, where the app can say; null where the name comes from
 * the model (an Interface widget's label), checked against the walkthrough's model instead. */
const FAMILY_NAMES: Record<string, string[] | null> = {
  "tab.": TABS,
  "panel.": PANELS,
  "settings.": SETTINGS.map((s) => s.id),
  "menu.": ["file", "edit", "view", "model", "run", "tools", "help"],
  "mode.": MODES,
  "widget:": null,
};

/** NetLogo's Models Library on this computer, when it has one. */
const LIBRARY = [process.env.LOGOS_TEST_NETLOGO_MODELS, "C:/Program Files/NetLogo 7.0.4/models", "/opt/netlogo-7.0.4/models"]
  .find((d) => d && existsSync(d));

const builtIn = readdirSync(TOURS).filter((f) => f.endsWith(".lgw")).map((f) => ({ file: f, text: readFileSync(join(TOURS, f), "utf8") }));

test("the built-in walkthroughs are few, and read without a problem", () => {
  // Few, no more than ten: every one has to be kept current.
  assert.ok(builtIn.length >= 3 && builtIn.length <= 10, `${builtIn.length} built-in walkthroughs`);
  for (const { file, text } of builtIn) {
    const { tour, problems } = parseTour(text);
    assert.deepEqual(problems, [], file);
    assert.ok(tour && tour.summary && tour.steps.length >= 3, file);
    assert.equal(tour!.guide, null, `${file}: the Guide section is for later`);
    // Each is bundled by name (tourengine.tsx).
    assert.match(SRC, new RegExp(`from "\\.\./tours/${file.replace(".", "\\.")}"`), file);
  }
});

test("every anchor a built-in walkthrough points at is in the app", () => {
  for (const { file, text } of builtIn) {
    const tour = parseTour(text).tour!;
    for (const a of anchorsOf(tour)) {
      if (LITERAL.has(a)) { assert.ok(!PENDING.has(a), `${a} is in the app: take it off PENDING`); continue; }
      if (PENDING.has(a)) continue;
      const family = Object.keys(FAMILY_NAMES).find((f) => a.startsWith(f));
      assert.ok(family, `${file}: no control has data-tour="${a}"`);
      assert.ok(FAMILIES.has(family!), `${file}: ${a}: no control makes the ${family} anchors`);
      const names = FAMILY_NAMES[family!];
      if (names) assert.ok(names.includes(a.slice(family!.length)), `${file}: ${a}: no such ${family}`);
    }
  }
});

test("what the built-in walkthroughs open is there", () => {
  const commands = new Set([...readFileSync("src/commands.ts", "utf8").matchAll(/\bid: "([a-z]+\.[A-Za-z]+)"/g)].map((m) => m[1]));
  for (const { file, text } of builtIn) {
    const tour = parseTour(text).tour!;
    for (const s of tour.steps) {
      for (const a of s.open) {
        if (a.kind === "command") assert.ok(commands.has(a.id), `${file}: no command ${a.id}`);
        if (a.kind === "library" && LIBRARY) assert.ok(existsSync(join(LIBRARY, a.path)), `${file}: no ${a.path} in the Models Library`);
      }
      // An Interface widget it points at is in the model it opened.
      const widget = s.point.find((p) => p.startsWith("widget:"))?.slice(7) ?? null;
      const opened = tour.steps.slice(0, tour.steps.indexOf(s) + 1).flatMap((x) => x.open).filter((x) => x.kind === "library").pop();
      if (widget) assert.ok(opened, `${file}: ${s.point} before any model is opened`);
      // A widget the walkthrough itself makes (Apply in Agent behavior adds the turtles-paradigm chooser).
      if (widget && LIBRARY && opened?.kind === "library" && widget !== "turtles-paradigm") {
        const model = readFileSync(join(LIBRARY, opened.path), "utf8");
        // A button without a display shows its commands.
        assert.ok(model.includes(`display="${widget}"`) || model.includes(`variable="${widget}"`) || model.includes(`>${widget}</button>`), `${file}: ${opened.path} has no widget ${widget}`);
      }
    }
  }
});

test("a walkthrough file: header, steps, fields, text and the Guide section", () => {
  const { tour, problems } = parseTour([
    "---", "title: Look around", "for: students, Instructor", "summary: A short one.", "---", "",
    "Before the first step.", "",
    "## First", "open: panel experiments", "open: tab code", "open: mode experiment", "point: panel.experiments or mode.experiment", "",
    "Press **New sweep…**, then *wait*.", "Same paragraph.", "", "- one", "- `two`", "",
    "## Second", "Just text.", "",
    "# Guide", "kept for later",
  ].join("\n"));
  assert.deepEqual(problems, []);
  assert.equal(tour!.title, "Look around");
  assert.deepEqual(tour!.for, ["student", "instructor"]);
  assert.equal(tour!.guide, "kept for later");
  // The text before the first step is the goal card's.
  assert.deepEqual(tour!.steps.map((s) => s.title), ["First", "Second"]);
  assert.deepEqual(tour!.goal, [{ kind: "p", inlines: [{ kind: "text", text: "Before the first step." }] }]);
  const first = tour!.steps[0];
  assert.deepEqual(first.open, [{ kind: "panel", panel: "experiments" }, { kind: "tab", tab: "code" }, { kind: "mode", mode: "experiment" }]);
  assert.deepEqual(first.point, ["panel.experiments", "mode.experiment"]);
  assert.equal(first.line, 9);
  assert.equal(parseTour("---\ntitle: T\n---\n## A\nopen: mode party").problems[0].line, 5);
  assert.deepEqual(first.text, [
    { kind: "p", inlines: [{ kind: "text", text: "Press " }, { kind: "b", text: "New sweep…" }, { kind: "text", text: ", then " }, { kind: "i", text: "wait" }, { kind: "text", text: ". Same paragraph." }] },
    { kind: "ul", items: [[{ kind: "text", text: "one" }], [{ kind: "code", text: "two" }]] },
  ]);
  assert.deepEqual(tour!.steps[1].point, []);
  assert.deepEqual(parseTour("---\ntitle: T\nfor: everyone\n---\n## A\nx").tour!.for, []);
});

test("a built-in walkthrough's pictures are bundled, used, small and described", () => {
  const dir = join(TOURS, "media");
  const files = existsSync(dir) ? readdirSync(dir).filter((x) => x !== "index.ts") : [];
  const named = new Set<string>();
  for (const b of builtIn) {
    const { tour, problems } = parseTour(b.text);
    assert.deepEqual(problems, [], b.file);
    for (const st of tour!.steps) for (const im of st.images) {
      named.add(im.src);
      assert.ok(im.src.startsWith("media/"), `${b.file}: ${im.src} is in src/tours/media`);
      assert.ok(TOUR_MEDIA[im.src], `${b.file}: ${im.src} is listed in src/tours/media/index.ts`);
      assert.ok(im.alt.trim().length > 0, `${b.file}: ${im.src} says what it shows`);
    }
  }
  for (const x of files) {
    assert.match(x, /\.(svg|png|jpg)$/i, `${x} is a picture`);
    assert.ok(statSync(join(dir, x)).size <= MAX_BUILT_IN_MEDIA_BYTES, `${x} is at most ${MAX_BUILT_IN_MEDIA_BYTES / 1024} KB`);
    assert.ok(named.has(`media/${x}`), `${x} is used by a built-in walkthrough`);
  }
  for (const k of Object.keys(TOUR_MEDIA)) assert.ok(files.includes(k.replace(/^media\//, "")) && named.has(k), `${k} is a file that is used`);
});

test("a picture with no description is a problem", () => {
  const { problems } = parseTour(["---", "title: T", "---", "", "## One", "image: media/a.svg", "", "Text."].join("\n"));
  assert.ok(problems.some((p) => /needs a short description/.test(p.text)), JSON.stringify(problems));
});

test("a ... line folds the rest of a step's text behind More", () => {
  const { tour } = parseTour(["---", "title: T", "---", "", "## One", "point: tab.code", "", "Do this.", "", "...", "", "Why it works.", "", "More of why.", "", "## Two", "Only this."].join("\n"));
  assert.deepEqual(tour!.steps[0].text.map((b) => b.kind), ["p"]);
  assert.equal(tour!.steps[0].more.length, 2);
  assert.equal(tour!.steps[1].more.length, 0);
});

test("a walkthrough with mistakes says where, and one that can't run isn't used", () => {
  const { tour, problems } = parseTour([
    "---", "title: Broken", "for: wizard", "colour: blue", "---",
    "## One", "open: window big", "open: library ../../secret.nlogox", "open: command file.close", "point: .bad", "wait: 3", "Text.",
    "# Notes",
  ].join("\n"));
  assert.ok(tour, "problems in a step skip that line; the walkthrough still runs");
  const at = problems.map((p) => p.line);
  assert.deepEqual(at, [4, 3, 7, 8, 9, 10, 11, 13], JSON.stringify(problems));
  assert.match(problems[0].text, /colour: isn't a header field/);
  assert.match(problems[1].text, /wizard isn't a role/);
  assert.match(problems.find((p) => p.line === 9)!.text, /isn't one a walkthrough can run/);
  // No title, no steps, or another format: nothing to run.
  assert.equal(parseTour("## A\nx").tour, null);
  assert.equal(parseTour("---\ntitle: T\n---\nno steps").tour?.steps.length, 1);
  assert.equal(parseTour("---\ntitle: T\n---\n").tour, null);
  assert.equal(parseTour("---\ntitle: T\nformat: 2\n---\n## A").tour, null);
  assert.match(parseTour("---\ntitle: T\nformat: 2\n---\n## A").problems[0].text, /format 2/);
});

test("what a walkthrough may open and point at", () => {
  assert.ok(libraryPathOk("Sample Models/Biology/Wolf Sheep Predation.nlogox"));
  for (const p of ["../x.nlogox", "/etc/x.nlogox", "C:/x.nlogox", "a//b.nlogox", "Sample Models/x.txt", ""]) assert.ok(!libraryPathOk(p), p);
  for (const id of ["view.git", "help.guide", "file.makeAssignment", "file.settings"]) assert.ok(tourCommandAllowed(id), id);
  for (const id of ["file.close", "file.save", "model.apply", "edit.undo", "run.step", "view.zoomIn", "view.layoutNetLogo"]) assert.ok(!tourCommandAllowed(id), id);
  for (const a of ["tab.interface", "widget:initial-number-sheep", "widget:grass / 4", "status.engine"]) assert.ok(validAnchor(a), a);
  for (const a of ["Tab.interface", ".x", "a b", "#app > div", "x:"]) assert.ok(!validAnchor(a), a);
  assert.deepEqual(inlines("a **b** `c*d` *e*"), [
    { kind: "text", text: "a " }, { kind: "b", text: "b" }, { kind: "text", text: " " }, { kind: "code", text: "c*d" }, { kind: "text", text: " " }, { kind: "i", text: "e" },
  ]);
  assert.deepEqual(blocks("\n\n"), []);
});

test("an assignment's walkthrough is a file in the model's folder", () => {
  assert.ok(isTourFile("tours/Part A.LGW"));
  assert.ok(!isTourFile("data.csv"));
  assert.equal(relativeTo("C:\\Class\\Patch", "c:\\class\\patch\\tours\\a.lgw"), "tours/a.lgw");
  assert.equal(relativeTo("C:/Class/Patch/", "C:/Class/Patch/a.lgw"), "a.lgw");
  assert.equal(relativeTo("C:/Class/Patch", "C:/Class/Patchwork/a.lgw"), null);
  assert.equal(relativeTo("C:/Class/Patch", "C:/Other/a.lgw"), null);
});


test("chapters, the goal card's header lines and the finish card's questions", () => {
  const { tour, problems } = parseTour([
    "---", "title: Sweeps", "time: 40 minutes", "needs: NetLogo 7 and Python", "---", "",
    "What you will be able to do.", "",
    "# Set up", "## One", "x", "## Two", "y",
    "# Replicates", "## Three", "z",
    "# Empty",
    "# Finish", "You did it.", "",
    "question: Why several runs?", "answer: The model is random.", "wrong: The engine warms up.", "wrong: Seeds run out.", "why: One run says little.",
    "question: Half a question", "answer: yes",
  ].join("\n"));
  assert.equal(tour!.time, "40 minutes");
  assert.equal(tour!.needs, "NetLogo 7 and Python");
  assert.deepEqual(tour!.chapters, [{ title: "Set up", first: 0 }, { title: "Replicates", first: 2 }]);
  assert.deepEqual(tour!.steps.map((s) => s.chapter), [0, 0, 1]);
  assert.deepEqual(tour!.finish.text, [{ kind: "p", inlines: [{ kind: "text", text: "You did it." }] }]);
  assert.deepEqual(tour!.finish.questions, [{ text: "Why several runs?", right: "The model is random.", wrong: ["The engine warms up.", "Seeds run out."], why: "One run says little.", line: 21 }]);
  assert.deepEqual(problems.map((p) => p.line), [26, 17], JSON.stringify(problems));
});

test("a step's focus, neighbors, checks and pictures", () => {
  const { tour, problems } = parseTour([
    "---", "title: T", "---",
    "## Fill the form", "point: sweep.form", "focus: sweep.vary", "near: widget:setup, widget:go",
    "check: sweep.vary = number | Vary number | You vary {value}; choose number.",
    "check: sweep.runs >= 5 | 5 runs per value",
    "check: run.results shown",
    "check: engine = native",
    "check: banana = 3", "check: engine shown", "check: sweep.runs >=", "check: nothing here",
    "image: media/runs.svg | Runs arriving one by one", "image: ../secret.png", "image: C:/x.png",
    "Text.",
  ].join("\n"));
  const s = tour!.steps[0];
  assert.equal(s.focus, "sweep.vary");
  assert.deepEqual(s.near, ["widget:setup", "widget:go"]);
  assert.deepEqual(s.checks.map((c) => [c.subject, c.op, c.value, c.label, c.hint]), [
    ["sweep.vary", "=", "number", "Vary number", "You vary {value}; choose number."],
    ["sweep.runs", ">=", "5", "5 runs per value", ""],
    ["run.results", "shown", "", "run.results shown", ""],
    ["engine", "=", "native", "engine = native", ""],
  ]);
  assert.deepEqual(s.images, [{ src: "media/runs.svg", alt: "Runs arriving one by one", line: 16 }]);
  assert.deepEqual(problems.map((p) => p.line), [12, 13, 14, 15, 17, 18], JSON.stringify(problems));
  assert.deepEqual(anchorsOf(tour!), ["sweep.form", "sweep.vary", "widget:setup", "widget:go", "sweep.runs", "run.results"]);
});

test("what a check finds", () => {
  const c = (op: string, value: string, now: string | null) => checkMet({ op: op as never, value }, now);
  assert.ok(c("=", "50, 150, 300", "50,150 ,300"));
  assert.ok(c("=", "Number", " number "));
  assert.ok(c("=", "5", "5.0"));
  assert.ok(!c("=", "5", null));
  assert.ok(c(">=", "5", "12") && !c(">=", "5", "3") && !c(">=", "5", "many"));
  assert.ok(c("has", "native", "Logos native engine"));
  assert.ok(c("shown", "", "") && !c("shown", "", null));
  assert.ok(c("gone", "", null) && !c("gone", "", "x"));
  assert.ok(c("!=", "3", "4") && c("<", "3", "2") && c("<=", "3", "3") && c(">", "3", "4"));
});

test("a step's target that comes a moment later gets no 'isn't on screen yet' note", () => {
  // There now, or missing for less than the grace: no note.
  assert.equal(missingLongEnough(null, 10_000), false);
  assert.equal(missingLongEnough(1000, 1000), false);
  assert.equal(missingLongEnough(1000, 1000 + MISSING_GRACE_MS - 1), false);
  // Still missing after it: the note shows.
  assert.equal(missingLongEnough(1000, 1000 + MISSING_GRACE_MS), true);
  assert.ok(MISSING_GRACE_MS >= 1000 && MISSING_GRACE_MS <= 3000);
});

test("a step's also: line names the other controls to use, in order", () => {
  const { tour, problems } = parseTour(["---", "title: T", "---", "## Again", "point: widget:setup", "also: widget:go, widget:initial-number-sheep", "Press **setup**, then **go**."].join("\n"));
  assert.deepEqual(problems, []);
  assert.deepEqual(tour!.steps[0].also, ["widget:go", "widget:initial-number-sheep"]);
  assert.deepEqual(anchorsOf(tour!), ["widget:setup", "widget:go", "widget:initial-number-sheep"]);
});
