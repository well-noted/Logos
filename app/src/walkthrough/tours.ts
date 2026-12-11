// Walkthroughs: guided tours that open the real tabs and panels and point at the real
// controls. A walkthrough is a small text file (*.lgw) anyone can write, edit and share, and an
// assignment (*.lga) can carry one for its students. docs/walkthroughs.md describes the format;
// this reads it. Kept apart from the components so the tests can run it.
//
//   ---
//   title: Run your first model
//   for: student, researcher
//   summary: Open a model from the Models Library and run it.
//   ---
//
//   ## Open the Models Library
//   open: library Sample Models/Biology/Wolf Sheep Predation.nlogox
//   point: tab.interface
//
//   The text of the step, in **plain** Markdown.
//
//   # Guide
//
// Steps point at anchors, `data-tour="…"` on the app's controls, never at CSS paths, so a
// walkthrough survives layout changes; tests/tours.test.ts fails the build when a built-in
// walkthrough names an anchor the app doesn't have. The Guide section is reserved for an AI guide:
// it is read and not used.

import { ROLES, type Role } from "../roles/roles";

/** The format version this Logos reads. */
export const TOUR_FORMAT = 1;

export type ModelTabName = "interface" | "info" | "code" | "flowchart";
export type PanelName = "model" | "files" | "search" | "experiments" | "results" | "git";

/** What a step opens before it points, in order. */
export type TourAction =
  | { kind: "tab"; tab: ModelTabName }
  | { kind: "panel"; panel: PanelName }
  /** A model from NetLogo's Models Library, by its path in the library's folder. */
  | { kind: "library"; path: string }
  | { kind: "settings"; page: string }
  | { kind: "command"; id: string }
  /** The Modern interface's mode; nothing in the Classic interface. */
  | { kind: "mode"; mode: ModeName }
  /** A starter model bundled with the app (Learn ABM): a copy of it in the learner's own folder,
   * made once and then opened, never the bundled original. */
  | { kind: "starter"; name: string };

export type Inline = { kind: "text" | "b" | "i" | "code"; text: string };
/** A "pre" block is code the learner types or copies: a line holding only three backticks opens it and another closes it. */
export type Block = { kind: "p"; inlines: Inline[] } | { kind: "ul"; items: Inline[][] } | { kind: "pre"; text: string };

export interface TourStep {
  title: string;
  open: TourAction[];
  /** The anchors the step points at, the first on screen winning (`point: panel.experiments or
   * mode.experiment`: Classic's activity bar, else Modern's mode row); empty for a card in the middle. */
  point: string[];
  text: Block[];
  /** Detail after a `...` line in the step's text: behind the card's More, so the card stays short. */
  more: Block[];
  /** The line of the step's heading, for messages about it. */
  line: number;
  /** The other controls the step tells the user to use, in the order the text names them (`also:
   * widget:initial-number-sheep, widget:setup`): each is ringed and numbered after the `point:`
   * control, which is 1, and the card never covers any of them. */
  also: string[];
  /** The part of the target the step is about (`focus: run.results`), which the card never covers. */
  focus: string | null;
  /** More anchors the card keeps off while it can (`near: widget:setup, widget:go`), beside the
   * neighbors the player finds by itself. */
  near: string[];
  /** A question the learner answers in a box on the card (`write:`), with the model answer shown
   * after (`model:`): written answers are self-checked, nobody marks them. */
  write: TourWrite | null;
  /** What the user has to have done (`check:` lines), ticked live; empty for a step to read. */
  checks: TourCheck[];
  /** Pictures shown on the card (`image:` lines). */
  images: TourImage[];
  /** The chapter the step is in, an index into Tour.chapters; -1 when the walkthrough has none. */
  chapter: number;
}

/** A `write:` line and the `model:` line after it. */
export interface TourWrite { prompt: string; model: string; line: number }

/** A `check:` line: `check: sweep.runs >= 5 | 5 runs per value | You have {value}; make it 5.` */
export interface TourCheck {
  /** An app fact (CHECK_FACTS) or an anchor, whose control's value or text is read. */
  subject: string;
  op: CheckOp;
  value: string;
  /** What the checklist says. */
  label: string;
  /** What the card says while it isn't met; `{value}` is what the app has now. */
  hint: string;
  line: number;
}
export type CheckOp = "=" | "!=" | ">=" | "<=" | ">" | "<" | "has" | "shown" | "gone";
export const CHECK_OPS: CheckOp[] = ["!=", ">=", "<=", "=", ">", "<", "has", "shown", "gone"];
/** Facts about the app a check can read; anything else is an anchor (it has a dot or a colon). */
export const CHECK_FACTS = ["engine", "tab", "panel", "mode", "ticks", "running", "model", "doc", "theme", "style", "code", "breeds", "procedures", "comments", "answer", "inspecting", "applied", "ticks-since-setup", "changed"];

/** Checks that name a place the learner moves on from (a form that closes when it is used, a tab, a document) stay ticked once met
 * in a step, so doing the natural next thing does not take the tick away. A value a learner sets (a slider, a monitor) is live. */
export function isLatched(subject: string): boolean {
  return ["doc", "tab", "panel", "mode"].includes(subject) || /^(sweep|run|experiments|preset)\./.test(subject);
}

/** `now` with the latched checks held: `held[i]` remembers that check i was met in this step. */
export function applyLatch<T extends { met: boolean }>(checks: Pick<TourCheck, "subject">[], now: T[], held: boolean[]): T[] {
  return now.map((c, i) => {
    if (!isLatched(checks[i].subject)) return c;
    if (c.met) { held[i] = true; return c; }
    return held[i] ? { ...c, met: true } : c;
  });
}

/** An `image:` line: a picture beside the walkthrough, or bundled with a built-in one. */
export interface TourImage { src: string; alt: string; line: number }

export interface TourChapter { title: string; first: number }

/** A question on the finish card: one right answer and wrong ones, shown shuffled, and why. */
export interface TourQuestion { text: string; right: string; wrong: string[]; why: string; line: number }

export interface Tour {
  title: string;
  /** Who it is for; empty for everyone. */
  for: Role[];
  summary: string;
  steps: TourStep[];
  /** The reserved Guide section's text, or null when the file has none. Reserved; nothing uses it. */
  guide: string | null;
  /** The text before the first step, shown on the goal card ("what you'll be able to do"). */
  goal: Block[];
  /** `time:` and `needs:` in the header, for the goal card and the picker; empty when not given. */
  time: string;
  needs: string;
  /** `# ` headings over groups of steps. Empty when the walkthrough has none. */
  chapters: TourChapter[];
  /** The `# Finish` section: its text and its questions. */
  finish: { text: Block[]; questions: TourQuestion[] };
}

export interface TourProblem { line: number; text: string }

export const TABS: ModelTabName[] = ["interface", "info", "code", "flowchart"];
export const PANELS: PanelName[] = ["model", "files", "search", "experiments", "results", "git"];
export type ModeName = "explore" | "build" | "experiment" | "analyze";
export const MODES: ModeName[] = ["explore", "build", "experiment", "analyze"];
export const SETTINGS_PAGES = ["appearance", "running", "flowchart", "teaching", "ai", "providers", "programs", "companion"];

/** Commands a walkthrough may run: those that only show or open something. A walkthrough file
 * can come from anyone, so none that saves, closes or changes a model. */
export function tourCommandAllowed(id: string): boolean {
  return /^(view|help)\./.test(id) && !/^view\.(zoom|layout)/.test(id)
    || ["file.open", "file.openExample", "file.makeAssignment", "file.checkSubmission", "file.settings", "model.behavior", "tools.extensions"].includes(id);
}

/** An anchor's form: words of lowercase letters, digits and hyphens joined by dots, with an
 * optional `:name` for a family of controls (an Interface widget by its label). */
const ANCHOR = /^[a-z][a-z0-9-]*(\.[a-z0-9-]+)*(:[^\s].*)?$/;

export function validAnchor(a: string): boolean {
  return ANCHOR.test(a);
}

/** A Models Library path that stays inside the library: relative, no `..`, a model file. */
export function libraryPathOk(p: string): boolean {
  if (!p || /^[\\/]|^[a-z]:/i.test(p)) return false;
  if (p.split(/[\\/]/).some((part) => part === ".." || part === "")) return false;
  return /\.nlogox?$/i.test(p);
}

function parseAction(v: string): TourAction | string {
  const m = /^(\S+)\s*(.*)$/.exec(v.trim());
  if (!m) return "open: needs what to open, such as \"tab interface\".";
  const [, kind, rest] = m;
  const arg = rest.trim();
  switch (kind) {
    case "tab":
      return TABS.includes(arg as ModelTabName) ? { kind: "tab", tab: arg as ModelTabName } : `open: tab takes one of ${TABS.join(", ")}.`;
    case "panel":
      return PANELS.includes(arg as PanelName) ? { kind: "panel", panel: arg as PanelName } : `open: panel takes one of ${PANELS.join(", ")}.`;
    case "library":
      return libraryPathOk(arg) ? { kind: "library", path: arg.replace(/\\/g, "/") }
        : "open: library takes a model's path inside the Models Library, such as Sample Models/Biology/Wolf Sheep Predation.nlogox.";
    case "settings":
      return SETTINGS_PAGES.includes(arg) ? { kind: "settings", page: arg } : `open: settings takes one of ${SETTINGS_PAGES.join(", ")}.`;
    case "starter":
      return /^[a-z0-9][a-z0-9-]*$/.test(arg) ? { kind: "starter", name: arg } : "open: starter takes the name of a bundled starter model, such as three-little-pigs.";
    case "mode":
      return MODES.includes(arg as ModeName) ? { kind: "mode", mode: arg as ModeName } : `open: mode takes one of ${MODES.join(", ")}.`;
    case "command":
      return tourCommandAllowed(arg) ? { kind: "command", id: arg }
        : `open: command ${arg || "(none)"} isn't one a walkthrough can run: only commands that show or open something (View, Help, Open model…).`;
    default:
      return `open: ${kind} isn't something a walkthrough opens: use tab, panel, library, settings, command, mode or starter.`;
  }
}

function parseRoles(v: string, line: number, problems: TourProblem[]): Role[] {
  const words = v.split(/[,\s]+/).map((w) => w.trim().toLowerCase()).filter(Boolean);
  if (words.length === 0 || words.includes("everyone")) return [];
  const out: Role[] = [];
  for (const w of words) {
    const r = ROLES.find((x) => x.id === w || `${x.id}s` === w);
    if (r) { if (!out.includes(r.id)) out.push(r.id); }
    else problems.push({ line, text: `for: ${w} isn't a role: use student, instructor, researcher or everyone.` });
  }
  return out;
}

/** The inline Markdown a step's text may use: **bold**, *italic* and `code`. */
export function inlines(s: string): Inline[] {
  const out: Inline[] = [];
  const re = /\*\*(.+?)\*\*|`([^`]+)`|\*(.+?)\*/g;
  let at = 0;
  for (let m = re.exec(s); m; m = re.exec(s)) {
    if (m.index > at) out.push({ kind: "text", text: s.slice(at, m.index) });
    if (m[1] !== undefined) out.push({ kind: "b", text: m[1] });
    else if (m[2] !== undefined) out.push({ kind: "code", text: m[2] });
    else out.push({ kind: "i", text: m[3] });
    at = m.index + m[0].length;
  }
  if (at < s.length) out.push({ kind: "text", text: s.slice(at) });
  return out;
}

/** Paragraphs and bulleted lists ("- " or "* "); lines of a paragraph join with a space. */
export function blocks(text: string): Block[] {
  const out: Block[] = [];
  let para: string[] = [];
  let list: string[] | null = null;
  const flush = () => {
    if (para.length) out.push({ kind: "p", inlines: inlines(para.join(" ")) });
    if (list) out.push({ kind: "ul", items: list.map(inlines) });
    para = []; list = null;
  };
  let code: string[] | null = null;
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (line.startsWith("```")) {
      if (code) { out.push({ kind: "pre", text: code.join("\n") }); code = null; } else { flush(); code = []; }
      continue;
    }
    if (code) { code.push(raw.replace(/\s+$/, "")); continue; }
    const item = /^[-*]\s+(.*)$/.exec(line);
    if (!line) flush();
    else if (item) {
      if (para.length) { out.push({ kind: "p", inlines: inlines(para.join(" ")) }); para = []; }
      (list ??= []).push(item[1]);
    } else if (list && /^\s{2,}/.test(raw)) list[list.length - 1] += ` ${line}`;
    else { if (list) { out.push({ kind: "ul", items: list.map(inlines) }); list = null; } para.push(line); }
  }
  if (code) out.push({ kind: "pre", text: code.join("\n") });
  flush();
  return out;
}

/** Reads a walkthrough file. `tour` is null when it can't be used; `problems` says why, by line,
 * and also lists what was skipped in one that can. */
export function parseTour(text: string): { tour: Tour | null; problems: TourProblem[] } {
  const problems: TourProblem[] = [];
  const lines = text.replace(/^﻿/, "").split(/\r?\n/);
  let i = 0;
  while (i < lines.length && !lines[i].trim()) i++;
  const head: Record<string, { value: string; line: number }> = {};
  if (lines[i]?.trim() === "---") {
    i++;
    for (; i < lines.length && lines[i].trim() !== "---"; i++) {
      const l = lines[i];
      if (!l.trim() || l.trim().startsWith("#")) continue;
      const m = /^([A-Za-z-]+):\s*(.*)$/.exec(l.trim());
      if (!m) { problems.push({ line: i + 1, text: `Expected "name: value" in the header: ${l.trim()}` }); continue; }
      head[m[1].toLowerCase()] = { value: m[2].trim(), line: i + 1 };
    }
    if (i >= lines.length) problems.push({ line: lines.length, text: "The header that starts with --- has no closing ---." });
    i++;
  } else {
    problems.push({ line: i + 1, text: "A walkthrough starts with a header between two --- lines, with its title." });
  }
  for (const k of Object.keys(head)) {
    if (!HEADER_FIELDS.includes(k)) problems.push({ line: head[k].line, text: `${k}: isn't a header field; use ${HEADER_FIELDS.slice(0, -1).join(", ")} or ${HEADER_FIELDS[HEADER_FIELDS.length - 1]}.` });
  }
  const title = head.title?.value ?? "";
  if (!title) problems.push({ line: 1, text: "The header needs a title: line." });
  const format = head.format ? Number(head.format.value) : TOUR_FORMAT;
  if (format !== TOUR_FORMAT) problems.push({ line: head.format!.line, text: `This walkthrough is format ${head.format!.value}; this Logos reads format ${TOUR_FORMAT}.` });
  const forRoles = head.for ? parseRoles(head.for.value, head.for.line, problems) : [];

  const steps: TourStep[] = [];
  const chapters: (TourChapter & { line: number })[] = [];
  const finishCard: Tour["finish"] = { text: [], questions: [] };
  let guide: string | null = null;
  const intro: string[] = [];
  let cur: { title: string; line: number; body: { text: string; line: number }[] } | null = null;
  let inFinish: { text: string; line: number }[] | null = null;
  const anchors = (v: string, line: number, field: string, sep: RegExp): string[] | null => {
    const names = v.split(sep).map((a) => a.trim()).filter(Boolean);
    const bad = names.find((a) => !validAnchor(a));
    if (bad !== undefined || !names.length) { problems.push({ line, text: `${field}: ${bad ?? ""} isn't an anchor's name (such as tab.interface or widget:setup).` }); return null; }
    return names;
  };
  const endStep = () => {
    if (!cur) return;
    const open: TourAction[] = [];
    let point: string[] = [];
    let focus: string | null = null;
    const also: string[] = [];
    let write: TourWrite | null = null;
    const near: string[] = [], checks: TourCheck[] = [], images: TourImage[] = [];
    let k = 0;
    while (k < cur.body.length && !cur.body[k].text.trim()) k++;
    for (; k < cur.body.length; k++) {
      const { text: l, line } = cur.body[k];
      const m = /^([a-z]+):\s*(.*)$/.exec(l.trim());
      if (!m) break;
      const [, field, v] = m;
      if (field === "open") {
        const a = parseAction(v);
        if (typeof a === "string") problems.push({ line, text: a }); else open.push(a);
      } else if (field === "point") {
        if (point.length) { problems.push({ line, text: "A step has one point: line; name other anchors on it with \"or\"." }); continue; }
        point = anchors(v, line, "point", /\s+or\s+/) ?? [];
      } else if (field === "focus") {
        const a = anchors(v, line, "focus", /\s+or\s+/);
        if (a) focus = a[0];
      } else if (field === "write") {
        if (write) problems.push({ line, text: "A step has one write: line." }); else write = { prompt: v.trim(), model: "", line };
      } else if (field === "model") {
        if (!write) problems.push({ line, text: "model: is the model answer to the write: line before it." }); else write.model = v.trim();
      } else if (field === "also") {
        also.push(...(anchors(v, line, "also", /\s*,\s*/) ?? []));
      } else if (field === "near") {
        near.push(...(anchors(v, line, "near", /\s*,\s*/) ?? []));
      } else if (field === "check") {
        const c = parseCheck(v, line);
        if (typeof c === "string") problems.push({ line, text: c }); else checks.push(c);
      } else if (field === "image") {
        const [src, alt = ""] = v.split("|").map((x) => x.trim());
        if (!imagePathOk(src)) problems.push({ line, text: `image: ${src || "(none)"} isn't a picture beside the walkthrough: a relative path to a .svg, .png, .jpg, .gif or .webm file.` });
        else if (!alt) problems.push({ line, text: `image: ${src} needs a short description after a | (image: ${src} | what it shows), for readers who can't see it.` });
        else images.push({ src: src.replace(/\\/g, "/"), alt, line });
      } else {
        problems.push({ line, text: `${field}: isn't a step field; use ${STEP_FIELDS.join(", ")} (a step's text can't start with a lowercase word and a colon).` });
      }
    }
    const body = cur.body.slice(k).map((b) => b.text).join("\n");
    const fold = body.split(/^\.\.\.[ \t]*$/m);
    steps.push({ title: cur.title, open, point, also, text: blocks(fold[0]), more: blocks(fold.slice(1).join("\n")), line: cur.line, focus, near, write, checks, images, chapter: chapters.length - 1 });
    cur = null;
  };
  const endFinish = () => {
    if (!inFinish) return;
    const text: string[] = [];
    let q: TourQuestion | null = null;
    const endQ = () => {
      if (!q) return;
      if (!q.right || !q.wrong.length) problems.push({ line: q.line, text: "A question needs an answer: line and at least one wrong: line." });
      else finishCard.questions.push(q);
      q = null;
    };
    for (const { text: l, line } of inFinish) {
      const m = /^(question|answer|wrong|why):\s*(.*)$/.exec(l.trim());
      if (!m) {
        if (!q) text.push(l);
        else if (l.trim()) problems.push({ line, text: "Text after a question goes on its why: line." });
        continue;
      }
      const [, field, v] = m;
      if (field === "question") { endQ(); q = { text: v.trim(), right: "", wrong: [], why: "", line }; }
      else if (!q) problems.push({ line, text: `${field}: comes after a question: line.` });
      else if (field === "answer") q.right = v.trim();
      else if (field === "wrong") q.wrong.push(v.trim());
      else q.why = v.trim();
    }
    endQ();
    finishCard.text = blocks(text.join("\n"));
    inFinish = null;
  };
  for (; i < lines.length; i++) {
    const l = lines[i];
    const h1 = /^#\s+(.*)$/.exec(l);
    const h2 = /^##\s+(.*)$/.exec(l);
    if (h1) {
      endStep();
      endFinish();
      const name = h1[1].trim();
      if (name.toLowerCase() === "guide") { guide = lines.slice(i + 1).join("\n").trim(); break; }
      if (name.toLowerCase() === "finish") { inFinish = []; continue; }
      // Any other "# " heading starts a chapter: the steps under it, up to the next.
      chapters.push({ title: name, first: steps.length, line: i + 1 });
    } else if (h2) {
      endStep();
      if (inFinish) { problems.push({ line: i + 1, text: "# Finish comes after the last step; a step after it is skipped." }); inFinish = null; }
      cur = { title: h2[1].trim(), line: i + 1, body: [] };
    } else if (cur) cur.body.push({ text: l, line: i + 1 });
    else if (inFinish) inFinish.push({ text: l, line: i + 1 });
    else if (!chapters.length) intro.push(l);
    else if (l.trim()) problems.push({ line: i + 1, text: "Text under a chapter's # heading, before its first step, is skipped." });
  }
  endStep();
  endFinish();
  // The text before the first step is the goal card's. A walkthrough of that text alone is one card.
  const goal = blocks(intro.join("\n"));
  const alone = steps.length === 0 && goal.length > 0;
  if (alone) steps.push({ title, open: [], point: [], also: [], text: goal, more: [], line: 1, focus: null, near: [], write: null, checks: [], images: [], chapter: -1 });
  if (steps.length === 0) problems.push({ line: lines.length, text: "A walkthrough needs at least one step, a \"## \" heading." });
  steps.forEach((s) => { if (!s.title) problems.push({ line: s.line, text: "A step's heading needs words after ##." }); });
  const lastOf = (n: number) => chapters[n + 1]?.first ?? steps.length;
  chapters.forEach((c, n) => { if (lastOf(n) === c.first) problems.push({ line: c.line, text: `The chapter "# ${c.title}" has no steps: a chapter is a "# " heading over "## " steps.` }); });
  const fatal = !title || steps.length === 0 || format !== TOUR_FORMAT;
  return {
    tour: fatal ? null : {
      title, for: forRoles, summary: head.summary?.value ?? "", steps, guide, goal: alone ? [] : goal,
      time: head.time?.value ?? "", needs: head.needs?.value ?? "",
      chapters: chapters.filter((c, n) => lastOf(n) > c.first).map(({ title: t, first }) => ({ title: t, first })),
      finish: finishCard,
    },
    problems,
  };
}

const HEADER_FIELDS = ["title", "for", "summary", "time", "needs", "format"];
const STEP_FIELDS = ["open:", "point:", "also:", "write:", "model:", "focus:", "near:", "check:", "image:"];

/** A `check:` line's condition, label and hint, or why it can't be read. */
export function parseCheck(v: string, line: number): TourCheck | string {
  const [cond, label = "", hint = ""] = v.split("|").map((x) => x.trim());
  const m = /^(.+?)\s+(!=|>=|<=|=|>|<|has|shown|gone)(?:\s+(.*))?$/.exec(cond);
  if (!m) return `check: ${cond || "(none)"} isn't a check: write what to read, a comparison and a value, such as "sweep.runs >= 5" or "run.results shown".`;
  const [, subject, op, value = ""] = m;
  const fact = CHECK_FACTS.includes(subject);
  if (!fact && !(validAnchor(subject) && /[.:]/.test(subject))) return `check: ${subject} is neither something Logos can read (${CHECK_FACTS.join(", ")}) nor an anchor.`;
  const unary = op === "shown" || op === "gone";
  if (unary !== !value.trim()) return unary ? `check: ${op} takes no value.` : `check: ${op} needs a value to compare with.`;
  if (unary && fact) return `check: ${op} is for an anchor, not ${subject}.`;
  return { subject, op: op as CheckOp, value: value.trim(), label: label || cond, hint, line };
}

/** Whether a check is met. `now` is what the app has: a string, or null when the subject isn't
 * there. Numbers compare as numbers; lists ("50, 150, 300") ignore spaces; words ignore case. */
export function checkMet(c: Pick<TourCheck, "op" | "value">, now: string | null, label?: string | null): boolean {
  // A drop-down holds its choice's number, and a walkthrough may name the choice by its words
  // (`= satisficing`): the words it shows (`label`) count for = and != as well.
  if (label != null && now !== null && (c.op === "=" || c.op === "!=")) {
    const same = (x: string) => x.trim().toLowerCase() === c.value.trim().toLowerCase();
    if (same(label)) return c.op === "=";
  }
  if (c.op === "shown") return now !== null;
  if (c.op === "gone") return now === null;
  if (now === null) return false;
  const norm = (s: string) => s.trim().toLowerCase().replace(/\s*,\s*/g, ",").replace(/\s+/g, " ");
  const a = norm(now), b = norm(c.value);
  const na = Number(a), nb = Number(b);
  const nums = a !== "" && b !== "" && Number.isFinite(na) && Number.isFinite(nb);
  switch (c.op) {
    case "=": return nums ? na === nb : a === b;
    case "!=": return nums ? na !== nb : a !== b;
    case "has": return a.includes(b);
    case ">=": return nums && na >= nb;
    case "<=": return nums && na <= nb;
    case ">": return nums && na > nb;
    case "<": return nums && na < nb;
  }
  return false;
}

/** A picture's path beside the walkthrough: relative, inside its folder, a picture or a short video. */
export function imagePathOk(p: string): boolean {
  if (!p || /^[\\/]|^[a-z]+:/i.test(p)) return false;
  if (p.split(/[\\/]/).some((part) => part === ".." || part === "")) return false;
  return /\.(svg|png|jpe?g|gif|webm)$/i.test(p);
}

/** Whether a file name is a walkthrough's (*.lgw). */
export function isTourFile(name: string): boolean {
  return /\.lgw$/i.test(name.trim());
}

/** `path` relative to `folder`, with forward slashes, or null when it isn't inside it (case
 * ignored, as on Windows). An assignment takes its files from the model's folder. */
export function relativeTo(folder: string, path: string): string | null {
  const f = folder.replace(/\\/g, "/").replace(/\/+$/, "");
  const p = path.replace(/\\/g, "/");
  if (!p.toLowerCase().startsWith(`${f.toLowerCase()}/`)) return null;
  const rel = p.slice(f.length + 1);
  return rel && !rel.split("/").includes("..") ? rel : null;
}

/** The anchors a walkthrough points at. */
export function anchorsOf(t: Tour): string[] {
  return [...new Set(t.steps.flatMap((s) => [
    ...s.point, ...s.also, ...(s.focus ? [s.focus] : []), ...s.near, ...s.checks.map((c) => c.subject).filter((x) => !CHECK_FACTS.includes(x)),
  ]))];
}

/** How long a step's target may be missing before the card says it appears once the step
 *  before is done: a target that comes a moment after the step opens (a page still opening, a
 *  run page after Run) gets no note. */
export const MISSING_GRACE_MS = 1500;

/** Whether a target missing since `since` (null: it is there) has been missing long enough
 *  to say so, at `now`. */
export function missingLongEnough(since: number | null, now: number): boolean {
  return since !== null && now - since >= MISSING_GRACE_MS;
}
