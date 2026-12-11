// Reading a whole assignment written in Word, so importing the original .docx fills out the
// assignment automatically. The Word import gives Markdown
// (`assignment_import`); these rules read from it the title, the instructions, the parts, and
// each part's settings, runs, records and questions, and say of each what they found, guessed or
// missed. No language model reads it. Kept apart from the components so the tests can run them.

import { Marked, type Token, type Tokens } from "marked";
import { type FormItem, type Global, type LockedValue, type MonitorChoice, type Pick, type PictureSpec, type Preset, parsePicture, pictureText, startingValues } from "./logic";

export type Status = "found" | "guessed" | "missing";
export interface Finding { what: string; status: Status; note: string }
/** Text that doesn't fit how Logos runs the assignment: a step Logos does itself, or a
 * chart that isn't where the text says. The review offers `note` to add under it; the
 * instructor's words are never changed silently. `anchor` finds the block the note goes after. */
export interface Flag { what: string; quote: string; note: string; anchor: string }
export interface ReadPreset {
  preset: Preset;
  findings: Finding[];
  /** False when it can't be saved as it is: it has no slider to vary. */
  complete: boolean;
  flags: Flag[];
}
export interface ReadAssignment {
  title: string; instructions: string; presets: ReadPreset[]; findings: Finding[]; flags: Flag[];
  /** The document says students may not use AI: the words, as a guess to turn the assistant off. */
  assistantOff?: string;
}
/** What the rules need to know of the model. */
export interface ModelFacts { globals: Global[]; monitors: MonitorChoice[]; breeds: string[] }

/** A part's heading: "A) Undirected Experiments", "Part 2: ...", "Part B", "Experiment 1". */
const PART_HEAD = /^(?:part\s+)?([A-Z]|\d{1,2})\s*[).:–-]\s*\S|^(part|experiment|exercise|activity|task)\s+([A-Z]|\d{1,2})\b/i;

/** The preset's name for a part's heading: "Part A", "Experiment 1". */
function partLabel(heading: string): string {
  const m = heading.match(PART_HEAD)!;
  if (m[1]) return `Part ${m[1].toUpperCase()}`;
  return `${m[2][0].toUpperCase()}${m[2].slice(1).toLowerCase()} ${m[3].toUpperCase()}`;
}
/** A sentence that asks for a picture of the view: what to do, and what of. */
const PICTURE_ASK = /\b(?:take|capture|save|keep|include|paste|insert|add|grab|make)\b/i;
const PICTURE_WORD = /\b(?:screen ?shots?|screen captures?|snapshots?|pictures?|images?)\b/i;
const WORDS: Record<string, number> = { once: 1, twice: 2, one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, seven: 7, eight: 8, nine: 9, ten: 10 };
const NUMBER = /-?\d+(?:\.\d+)?/;
/** A global holding a number, which a preset can lock. */
const numeric = (v: string) => /^-?\d+(?:\.\d+)?$/.test(v.trim());

/** Inline Markdown as plain text. */
export function plain(md: string): string {
  // Escaped characters are kept aside while the emphasis goes.
  const kept: string[] = [];
  return md.replace(/\\([\\`*_{}[\]()#+\-.!|])/g, (_, c: string) => `\u0000${kept.push(c) - 1}\u0000`)
    .replace(/\*\*|__|(?<!\w)[*_]|[*_](?!\w)/g, "")
    .replace(/\u0000(\d+)\u0000/g, (_, i: string) => kept[Number(i)])
    .replace(/\s+/g, " ").trim();
}

/** The words that say what a value is, plural or not, without the ones every name has. */
function keyWords(s: string): Set<string> {
  const skip = new Set(["a", "an", "the", "of", "in", "per", "for", "to", "and", "at", "on", "average", "mean", "number", "value", "values", "total", "end", "simulation"]);
  return new Set(s.toLowerCase().replace(/[“”"'‘’]/g, " ").split(/[^a-z0-9]+/)
    .filter((w) => w && !skip.has(w)).map((w) => (w.length > 3 && w.endsWith("s") && !w.endsWith("ss") ? w.slice(0, -1) : w)));
}

/** The reporter a phrase in the document names: a monitor by its words, the tick count, or a
 * breed's count. */
export function reporterFor(phrase: string, facts: ModelFacts): { reporter: string; status: Status; note: string } | null {
  const words = keyWords(phrase);
  if (words.size === 0) return null;
  if (words.size === 1 && words.has("tick")) return { reporter: "ticks", status: "found", note: `“${phrase}” is the tick count` };
  const breed = facts.breeds.find((b) => words.has(keyWords(b).values().next().value ?? b.toLowerCase()));
  if (breed && /\b(number|count|remaining|left|alive)\b/i.test(phrase)) {
    return { reporter: `count ${breed}`, status: "guessed", note: `“${phrase}” read as how many ${breed} there are` };
  }
  let best: { m: MonitorChoice; score: number; same: boolean } | null = null;
  let tie = false;
  for (const m of facts.monitors) {
    const theirs = keyWords(`${m.label} ${m.reporter.replace(/-/g, " ")}`);
    const label = keyWords(m.label);
    const score = [...words].filter((w) => theirs.has(w)).length;
    if (score === 0) continue;
    const same = label.size === words.size && [...words].every((w) => label.has(w));
    if (!best || same && !best.same || score > best.score && !best.same) { best = { m, score, same }; tie = false; }
    else if (score === best.score && same === best.same) tie = true;
  }
  if (!best || tie && !best.same) return null;
  return best.same
    ? { reporter: best.m.reporter, status: "found", note: `“${phrase}” is the monitor ${best.m.label}` }
    : { reporter: best.m.reporter, status: "guessed", note: `“${phrase}” matched to the monitor ${best.m.label} by its words` };
}

/** The slider (or switch) a table's first cell names: "Move-dist (number of cells ...)". */
function globalNamed(cell: string, globals: Global[]): Global | undefined {
  // Loosely: any case, spaces or underscores for hyphens, without what follows in brackets or
  // after a colon ("Init foragers (number of foragers)").
  const loose = (s: string) => s.toLowerCase().replace(/[\s_]+/g, "-").replace(/-+/g, "-");
  const bare = (s: string) => loose(s).replace(/-/g, "");
  const text = plain(cell);
  const name = loose(text.split(/[(:]/)[0].trim());
  const lead = loose(text).match(/^[a-z][\w?.-]*/)?.[0] ?? "";
  return globals.find((g) => loose(g.name) === name)
    ?? globals.find((g) => bare(g.name) === bare(name) && name !== "")
    ?? globals.find((g) => loose(g.name) === lead);
}

interface Row { global: Global; value: string; doNotChange: boolean }

/** A table of settings: the rows that name the model's sliders, switches and choosers, and
 * their values ("50%" is 50; "do not change" is kept). */
function settingsTable(t: Tokens.Table, globals: Global[]): Row[] | null {
  const rows: Row[] = [];
  for (const r of t.rows) {
    const g = r[0] ? globalNamed(r[0].text, globals) : undefined;
    if (!g || g.kind === "input" && !numeric(g.value)) continue;
    const cell = plain(r[1]?.text ?? "");
    const value = g.kind === "switch" ? (/\b(on|true|yes)\b/i.test(cell) ? "true" : /\b(off|false|no)\b/i.test(cell) ? "false" : g.value)
      : g.kind === "chooser" ? (cell.split("(")[0].trim() ? JSON.stringify(cell.split("(")[0].trim()) : g.value)
      : cell.match(NUMBER)?.[0] ?? g.value;
    rows.push({ global: g, value, doNotChange: /do\s+not\s+change|don[’']t\s+change/i.test(`${r[0].text} ${cell}`) });
  }
  return rows.length ? rows : null;
}

const isEmptyTable = (t: Tokens.Table) => t.rows.length > 0 && t.rows.every((r) => r.slice(1).every((c) => plain(c.text) === ""));
const isQuestionList = (t: Token): t is Tokens.List => t.type === "list" && (t as Tokens.List).items.every((i) => plain(i.text).endsWith("?"));
/** A field the student fills in: a short line, all of it bold or italic, ending with a colon. */
const promptOf = (t: Token): string | null => {
  if (t.type !== "paragraph") return null;
  const raw = t.raw.trim();
  const text = plain(raw);
  if (!text.endsWith(":") || text.length >= 80 || !/^(\*\*|__|_|\*)[^*_]+\1$/.test(raw)) return null;
  // "Step 2:" heads what follows; it isn't a field.
  return /^step\s*\d+\s*:$/i.test(text) ? null : text.slice(0, -1).trim();
};
const isNameDate = (t: Token) => t.type === "paragraph" && /^(name|date|name,? date|date,? name)$/i.test(plain(t.raw));

/** The Markdown of `tokens` again, headings without their bold. */
function markdownOf(tokens: Token[]): string {
  return tokens.map((t) => (t.type === "heading" ? `${"#".repeat((t as Tokens.Heading).depth)} ${plain((t as Tokens.Heading).text)}` : t.raw.trim()))
    .filter(Boolean).join("\n\n");
}

/** Every sentence's plain text in `tokens`, tables left out. */
function textOf(tokens: Token[]): string {
  return tokens.filter((t) => t.type !== "table").map((t) => (t.type === "list" ? (t as Tokens.List).items.map((i) => plain(i.text)).join(". ") : plain(t.raw))).join(" ");
}

/** What a part is, for the notes its flags suggest. */
interface FlagContext {
  /** Each run's stop tick, 0 when the model stops itself. */
  stopTick: number;
  /** The setting the part varies, or the student chooses ("the setting you chose"). */
  varied: string | null;
  /** The part has a settings table of its own; where the one it refers to is, if not. */
  ownTable: boolean;
  tableIn: string | null;
  /** In a part (not the assignment's instructions). */
  part: boolean;
}

/** The rules: what text says, and the note that says how Logos does it. */
function flagRules(c: FlagContext): { what: string; test: RegExp; note: string | null }[] {
  // The assignment's own instructions speak for every part, whose stops differ.
  const stop = !c.part ? "Each part's runs stop at the tick the part sets."
    : c.stopTick > 0 ? `Each run stops at tick ${c.stopTick} by itself.` : "Each run stops when the model stops itself.";
  return [
    { what: "A step Logos does", test: /\bset (?:the |all )?(?:model )?(?:sliders?|other parameters)\b|\bset all other parameters\b/i,
      note: c.part ? "Logos sets the sliders to the part's values for every run." : "Each part's Run sets the sliders to the part's values." },
    { what: "A step Logos does", test: /\bpress (?:the )?[“"]?(?:setup|run|go)\b|\bset ?up and run\b|\bmust use these start procedures\b/i,
      note: "Run on the part's experiment page presses setup and go for every run; nothing needs pressing on the Interface tab." },
    { what: "A step Logos does", test: /\bmax-?ticks?\b/i, note: stop },
    { what: "A step Logos does", test: /\bmake sure (?:that )?.*\bis at\b|\bperform this experiment again\b/i,
      note: c.varied ? `One Run runs every value of ${c.varied}.` : "One Run runs every value." },
    { what: "A step Logos does", test: /\brecord (?:answers|the values?|it|them)\b|\bmeasure the variable\b/i,
      note: "Logos records these values at the end of every run: they're on the results page, and fill in the table of the exported document." },
    { what: "A step Logos does", test: /\bfill (?:out|in) the (?:outline|template|fields)\b|\bfilling out the fields\b/i,
      note: "Answers are written on each part's experiment page; the exported document lays them out in this outline, with the results filled in." },
    { what: "A chart elsewhere", test: /\b(?:chart|table) above\b|\blisted in chart above\b/i,
      note: c.part && !c.ownTable ? `The chart is in ${c.tableIn ?? "an earlier part"}; Logos holds this part's settings at its values.` : null },
  ];
}

/** The text of `tokens` that doesn't fit how Logos runs it, a flag per block with the notes it
 * suggests. */
function flagsOf(tokens: Token[], c: FlagContext): Flag[] {
  const out: Flag[] = [];
  const rules = flagRules(c);
  for (const t of tokens) {
    if (t.type !== "paragraph" && t.type !== "list") continue;
    const texts = t.type === "list" ? (t as Tokens.List).items.flatMap((i) => [plain(i.text)]) : [plain(t.raw)];
    const notes: string[] = [];
    let quote = "", what = "";
    for (const text of texts) {
      for (const sentence of text.split(/(?<=[.!?])\s+/)) {
        for (const r of rules) {
          if (!r.note || !r.test.test(sentence)) continue;
          if (!quote) { quote = sentence.length > 160 ? `${sentence.slice(0, 157)}…` : sentence; what = r.what; }
          if (!notes.includes(r.note)) notes.push(r.note);
        }
      }
    }
    if (notes.length) out.push({ what, quote, note: notes.join(" "), anchor: plain(t.raw).slice(0, 60) });
  }
  return out;
}

/** `md` with `note` as a quoted "In Logos" line after the block that `anchor` starts. */
export function addNote(md: string, anchor: string, note: string): string {
  const tokens = new Marked({ gfm: true }).lexer(md);
  let at = 0;
  for (const t of tokens) {
    at += t.raw.length;
    if (t.type !== "space" && plain(t.raw).startsWith(anchor)) {
      const before = md.slice(0, at).replace(/\s+$/, "");
      const after = md.slice(at).replace(/^\s+/, "");
      return `${before}\n\n> **In Logos:** ${note}${after ? `\n\n${after}` : "\n"}`;
    }
  }
  return `${md.replace(/\s+$/, "")}\n\n> **In Logos:** ${note}\n`;
}

const questionsFound = (qs: string[]): Finding => (qs.length
  ? { what: "Questions", status: "found", note: `${qs.length}: ${qs.join(" / ")}` }
  : { what: "Questions", status: "missing", note: "none found" });

/** Words that say students may not use AI: "Do not use AI", "without ChatGPT", "no generative AI". */
const NO_AI = /\b(?:do not|don't|may not|must not|cannot|can't|without|no)\s+(?:use\s+(?:of\s+)?|using\s+)?(?:any\s+)?(?:generative\s+)?(?:AI|A\.I\.|artificial intelligence|ChatGPT|chatbots?|AI tools?|AI assistants?|large language models?|LLMs?)\b[^.!?\n]*[.!?]?/i;

/** The words in `md` that say students may not use AI, if any. */
export function noAiWords(md: string): string | undefined {
  const m = plain(md).match(NO_AI);
  return m ? `“${m[0].trim().slice(0, 90)}”, from the document` : undefined;
}

export function readAssignment(md: string, facts: ModelFacts): ReadAssignment {
  const tokens = new Marked({ gfm: true }).lexer(md).filter((t) => t.type !== "space");
  const findings: Finding[] = [];
  const titleAt = tokens.findIndex((t) => t.type === "heading");
  const titleToken = titleAt >= 0 ? tokens[titleAt] as Tokens.Heading : null;
  const title = titleToken ? plain(titleToken.text) : "";
  findings.push(title
    ? { what: "Title", status: titleToken!.depth === 1 ? "found" : "guessed", note: titleToken!.depth === 1 ? "the document's title" : "its first heading" }
    : { what: "Title", status: "missing", note: "the document has no heading" });

  // What comes before the title (a page header's logo) belongs to the instructions too.
  const before = tokens.slice(0, Math.max(titleAt, 0));
  const heads = tokens.map((t, i) => ({ t, i })).filter(({ t, i }) => i !== titleAt && t.type === "heading" && PART_HEAD.test(plain((t as Tokens.Heading).text)));
  if (heads.length === 0) {
    findings.push({ what: "Parts", status: "missing", note: "no heading starts a part (A), B), Part 1, Experiment 1, ...), so the whole document is the instructions" });
    return { title, instructions: markdownOf([...before, ...tokens.slice(titleAt + 1)]), presets: [], findings, flags: [], assistantOff: noAiWords(md) };
  }
  const depth = (heads[0].t as Tokens.Heading).depth;
  let instructions = markdownOf([...before, ...tokens.slice(titleAt + 1, heads[0].i)]);
  findings.push({ what: "Instructions", status: "found", note: "the text before the first part" });
  const flags = flagsOf(tokens.slice(titleAt + 1, heads[0].i), { stopTick: 0, varied: null, ownTable: true, tableIn: null, part: false });

  // Each part runs to the next part, or to a heading above the parts' level.
  const parts = heads.map(({ t, i }, k) => {
    const next = k + 1 < heads.length ? heads[k + 1].i : tokens.length;
    let end = next;
    for (let j = i + 1; j < next; j++) if (tokens[j].type === "heading" && (tokens[j] as Tokens.Heading).depth < depth) { end = j; break; }
    return { heading: t as Tokens.Heading, label: partLabel(plain((t as Tokens.Heading).text)), body: tokens.slice(i + 1, end), after: tokens.slice(end, next) };
  });
  // What follows the last part: its questions go to it; the rest to the instructions.
  const after = parts[parts.length - 1].after;
  let lateQuestions: string[] = [], lateText = "";
  if (after.length) {
    // Under a heading about questions every list item is one; elsewhere only lists of questions.
    const asked = after.some((t) => t.type === "heading" && /question/i.test(plain((t as Tokens.Heading).text)));
    const lists = after.filter((t): t is Tokens.List => t.type === "list" && (asked || isQuestionList(t)));
    lateQuestions = lists.flatMap((l) => l.items.map((i) => plain(i.text)));
    lateText = markdownOf(after.filter((t) => !lists.includes(t as Tokens.List) && t.type !== "heading"));
  }
  for (const p of parts.slice(0, -1)) if (p.after.length) instructions += `\n\n${markdownOf(p.after)}`;

  const presets: ReadPreset[] = [];
  let lastTable: Row[] | null = null;
  let lastTableIn: string | null = null;
  parts.forEach((part, k) => {
    const last = k === parts.length - 1;
    const body = part.body;
    const text = textOf(body);
    const common: Finding[] = [];

    // The settings table, its own or "the chart above".
    let rows: Row[] | null = null;
    for (const t of body) if (t.type === "table" && !rows) rows = settingsTable(t as Tokens.Table, facts.globals);
    const ownTable = rows !== null;
    const tableIn = lastTableIn;
    if (rows) lastTableIn = part.label;
    if (rows) {
      common.push({ what: "Settings", status: "found", note: `the table names ${rows.length} of the model's settings: ${rows.map((r) => `${r.global.name} ${r.value}${r.doNotChange ? " (do not change)" : ""}`).join(", ")}` });
      lastTable = rows;
    } else if (lastTable && /chart above|table above|values listed|listed (?:in|above)/i.test(text)) {
      rows = lastTable;
      common.push({ what: "Settings", status: "guessed", note: "from the table of an earlier part, which this part refers to" });
    } else common.push({ what: "Settings", status: "missing", note: "no table names the model's sliders; they're held at the model's values" });

    // Runs per value and the stop.
    const reps = text.match(/\brun (?:the (?:simulation|model|experiment)s? |it |each (?:value |one )?)?(\d+|once|twice|one|two|three|four|five|six|seven|eight|nine|ten)(?: times?)?\b/i)
      ?? text.match(/\b(\d+|two|three|four|five|six|seven|eight|nine|ten) (?:times|runs) (?:each|per value|for each)\b/i);
    const repetitions = reps ? Number(reps[1]) || WORDS[reps[1].toLowerCase()] || 1 : 1;
    common.push(reps ? { what: "Runs per value", status: "guessed", note: `${repetitions}, read from “${reps[0]}”` } : { what: "Runs per value", status: "missing", note: "not stated: each value runs once" });
    const maxTicks = text.match(/max-?ticks?\D{0,20}?(\d+)/i);
    const ticks = maxTicks ?? text.match(/\b(\d+)\s+(?:time steps|ticks)\b/i);
    const stopTick = ticks ? Number(ticks[1]) : 0;
    common.push(ticks ? { what: "Each run stops", status: "guessed", note: `at tick ${stopTick}, read from “${ticks[0]}”` }
      : /until (?:the )?model stops|stops? by itself/i.test(text) ? { what: "Each run stops", status: "guessed", note: "when the model stops itself, as the text says" }
      : { what: "Each run stops", status: "missing", note: "not stated: when the model stops itself" });

    // What each run records: the quoted names, and a table of values to record.
    const phrases: string[] = [...text.matchAll(/[“"]([^”"]{3,60})[”"]/g)].map((m) => m[1].replace(/[.,]$/, ""));
    const recordTable = body.find((t) => t.type === "table" && /record|measure/i.test(plain((t as Tokens.Table).header[0]?.text ?? ""))) as Tokens.Table | undefined;
    const fromTable = recordTable ? recordTable.rows.map((r) => plain(r[0]?.text ?? "").replace(/[“”"]/g, "")).filter(Boolean) : [];
    const metrics: string[] = [];
    for (const phrase of [...fromTable, ...phrases]) {
      const r = reporterFor(phrase, facts);
      if (r && !metrics.includes(r.reporter)) { metrics.push(r.reporter); common.push({ what: "Records", status: r.status, note: r.note }); }
      else if (!r && fromTable.includes(phrase)) common.push({ what: "Records", status: "missing", note: `“${phrase}” matches no monitor; add its reporter in the preset` });
    }
    if (metrics.length === 0) common.push({ what: "Records", status: "missing", note: "no monitor is named; choose what to record in the preset" });

    // Questions, and the fields students fill in.
    const prompts = body.map(promptOf).filter((p): p is string => p !== null);
    const listed = body.filter(isQuestionList).flatMap((l) => l.items.map((i) => plain(i.text)));
    const own = prompts.filter((p) => /^(hypothesis|reasoning)$/i.test(p));
    if (own.length) common.push({ what: "Fields", status: "found", note: `${own.join(" and ")}: the experiment's own fields` });
    if (body.some(isNameDate)) common.push({ what: "Fields", status: "found", note: "Name, Date: Submit asks for the name and dates the submission" });
    if (body.some((t) => t.type === "table" && isEmptyTable(t as Tokens.Table) && t !== recordTable)) {
      common.push({ what: "Results table", status: "found", note: "left out: the summary on the Results tab gives each run's value and the average" });
    }
    let questions = [...prompts.filter((p) => !own.includes(p)), ...listed, ...(last ? lateQuestions : [])];
    if (last && lateQuestions.length) common.push({ what: "Questions", status: "guessed", note: `${lateQuestions.length} after the last part, given to it` });

    // What the student chooses from a list: the variable to record ("Choose one of the
    // variables below"), the hypothesis to support ("Choose which one of the following
    // hypotheses").
    const picks: Pick[] = [];
    const pickAt = new Map<number, string>();
    for (let j = 0; j + 1 < body.length; j++) {
      const t = body[j], next = body[j + 1];
      if (t.type !== "paragraph" || next.type !== "list" || isQuestionList(next)) continue;
      const said = plain(t.raw);
      const options = (next as Tokens.List).items.map((i) => plain(i.text));
      const step = said.match(/^step\s*(\d+)/i)?.[1];
      if (/\bchoose\b.*\bvariables?\b/i.test(said)) {
        const found = options.map((o) => reporterFor(o, facts));
        if (!found.every((f) => f !== null)) continue;
        const question = prompts.find((q) => /^variable/i.test(q)) ?? `The variable you record${step ? ` (Step ${step})` : ""}`;
        picks.push({ question, options, reporters: found.map((f) => f!.reporter) });
        for (const f of found) if (!metrics.includes(f!.reporter)) metrics.push(f!.reporter);
        if (!questions.includes(question)) questions = [question, ...questions];
        common.push({ what: "Choices", status: "found", note: `the student chooses the variable to record from ${options.length}: ${options.map((o, k) => `${o} (${found[k]!.reporter})`).join(", ")}; the results and the export lead with it` });
      } else if (/\bchoose\b.*\bhypothes[ie]s\b/i.test(said)) {
        const question = `Hypothesis chosen${step ? ` (in Step ${step})` : ""}`;
        picks.push({ question, options });
        pickAt.set(j, question);
        if (!questions.includes(question)) questions = [question, ...questions];
        common.push({ what: "Choices", status: "found", note: `the student chooses one of ${options.length} hypotheses to support` });
      }
    }

    // The pictures of the view the part asks for: "Take a screenshot at tick 500 of the
    // first run of each value". A sentence that says to take one, at a tick or the end.
    const pictures: PictureSpec[] = [];
    const pictureAt = new Map<number, string>();
    body.forEach((t, j) => {
      if (t.type !== "paragraph" && t.type !== "list") return;
      const texts = t.type === "list" ? (t as Tokens.List).items.map((i) => plain(i.text)) : [plain(t.raw)];
      for (const sentence of texts.flatMap((x) => x.split(/(?<=[.!?])\s+/))) {
        if (!PICTURE_ASK.test(sentence) || !PICTURE_WORD.test(sentence)) continue;
        const pic = parsePicture(sentence);
        if (!pic) continue;
        if (!pictures.some((x) => x.tick === pic.tick && x.runs === pic.runs)) {
          pictures.push(pic);
          const named = /\brun\b/i.test(sentence) || /\bvalue\b/i.test(sentence);
          common.push({ what: "Pictures", status: "guessed", note: `${pictureText(pic)}, read from “${sentence.length > 90 ? `${sentence.slice(0, 87)}…` : sentence}”${named ? "" : " (no run named: the first of each value)"}; Logos takes them by running those runs again` });
        }
        if (!pictureAt.has(j)) pictureAt.set(j, sentence.replace(/[.:]$/, ""));
      }
    });

    // The form the document has the student fill in, in its order: the export follows it.
    const form: FormItem[] = [];
    body.forEach((t, j) => {
      const prompt = promptOf(t);
      if (isNameDate(t)) form.push({ kind: "field", label: plain(t.raw), fills: "name" });
      else if (prompt !== null) {
        if (/^parameter/i.test(prompt)) form.push({ kind: "field", label: prompt, fills: "parameter" });
        else if (/^hypothesis$/i.test(prompt)) form.push({ kind: "field", label: prompt, fills: "hypothesis" });
        else if (/^reasoning$/i.test(prompt)) form.push({ kind: "field", label: prompt, fills: "reasoning" });
        else form.push({ kind: "field", label: prompt, fills: "answer", question: prompt });
      } else if (t.type === "table" && t === recordTable) {
        const tt = t as Tokens.Table;
        const labels = tt.rows.map((r) => plain(r[0]?.text ?? ""));
        form.push({
          kind: "grid", corner: plain(tt.header[0]?.text ?? ""), columns: tt.header.slice(1).map((h) => plain(h.text)),
          rows: labels, reporters: labels.map((l) => reporterFor(l.replace(/[“”"]/g, ""), facts)?.reporter ?? ""),
        });
      } else if (t.type === "table" && isEmptyTable(t as Tokens.Table)) {
        const tt = t as Tokens.Table;
        const labels = tt.rows.map((r) => plain(r[0]?.text ?? ""));
        if (labels.some((l) => /result|average|mean|run/i.test(l))) {
          form.push({ kind: "runs", columns: tt.header.slice(1).map((h) => plain(h.text)), rows: labels });
        }
      } else if (isQuestionList(t)) {
        for (const i of (t as Tokens.List).items) form.push({ kind: "question", question: plain(i.text) });
      }
      if (pickAt.has(j)) form.push({ kind: "field", label: pickAt.get(j)!, fills: "answer", question: pickAt.get(j)! });
      if (pictureAt.has(j)) form.push({ kind: "pictures", label: pictureAt.get(j)! });
    });
    if (last) for (const q of lateQuestions) form.push({ kind: "question", question: q });
    // A place for the pictures alone isn't a form: they go under the results then.
    const hasForm = form.some((f) => f.kind !== "question" && f.kind !== "pictures");
    if (hasForm) common.push({ what: "Form", status: "found", note: `the outline students fill in (${form.filter((f) => f.kind !== "question").map((f) => (f.kind === "field" ? f.label : f.kind === "runs" ? "the table of runs" : f.kind === "pictures" ? "the pictures of the view" : "the grid of measures")).join(", ")}): the exported document follows it` });
    const extra = { picks: picks.length ? picks : undefined, form: hasForm ? form : undefined, pictures: pictures.length ? pictures : undefined };
    const partFlags = (varied: string | null) => flagsOf([...body, ...(last ? after : [])], { stopTick, varied, ownTable, tableIn, part: true });

    // Its instructions: the part's text without the questions, the fields and empty tables.
    let partMd = markdownOf([part.heading, ...body.filter((t) => !isQuestionList(t) && promptOf(t) === null && !isNameDate(t)
      && !(t.type === "table" && isEmptyTable(t as Tokens.Table)))]);
    if (last && lateText) partMd += `\n\n${lateText}`;

    // What it varies: the slider the student chooses (a preset for each), or the one named.
    const sliders = facts.globals.filter((g) => g.kind === "slider");
    const choose = /choose (?:a|one|the)?\s*(?:parameter|slider|setting|variable)s? to (?:change|vary)/i.test(text);
    // Locked: the table's settings but those varied (or the student's to choose), and the
    // model's others at their values.
    const lockedFrom = (varied: string[]): { locked: LockedValue[]; notes: Finding[] } => {
      const locked: LockedValue[] = [];
      for (const r of rows ?? []) if (!varied.includes(r.global.name)) locked.push({ name: r.global.name, value: r.value });
      const held: string[] = [];
      for (const g of facts.globals) {
        if (varied.includes(g.name) || locked.some((l) => l.name === g.name) || g.kind === "input" && !numeric(g.value)) continue;
        const value = stopTick > 0 && /^max-?ticks?$/i.test(g.name) ? String(stopTick) : g.value;
        locked.push({ name: g.name, value });
        held.push(`${g.name} ${value}`);
      }
      return { locked, notes: held.length ? [{ what: "Locked", status: "guessed", note: `not in the document, so held at the model's values: ${held.join(", ")}` }] : [] };
    };
    const make = (name: string, g: Global | undefined, values: string[], why: Finding[], extraQuestions: string[] = questions): ReadPreset => {
      const { locked, notes } = lockedFrom(g ? [g.name] : []);
      return {
        preset: {
          name, instructions: partMd, locked, metrics, repetitions, stopTick, questions: extraQuestions,
          parameters: g ? [{ name: g.name, values, min: g.min ?? null, max: g.max ?? null }] : [], ...extra,
        },
        findings: [...why, ...common, ...notes, questionsFound(extraQuestions)],
        complete: g !== undefined && (values.length > 0 || g.min != null && g.max != null),
        flags: partFlags(g?.name ?? null),
      };
    };
    // Students choose the parameter: one part where they choose among the table's settings not
    // marked "do not change", each starting at its lowest, the chart's and its highest value.
    if (choose && rows) {
      const free = rows.filter((r) => !r.doNotChange && r.global.kind === "slider");
      const names = free.map((r) => r.global.name);
      // "Parameter Chosen" is the choice made at Start.
      const asked = questions.filter((q) => !/^parameter/i.test(q));
      const { locked, notes } = lockedFrom(names);
      const choices = free.map((r) => ({ name: r.global.name, values: startingValues({ ...r.global, value: r.value }), min: r.global.min ?? null, max: r.global.max ?? null, value: r.value }));
      // "3 different values": a choice that starts with fewer says so.
      const wanted = text.match(/\b(\d+|two|three|four|five|six) different values\b/i);
      const want = wanted ? Number(wanted[1]) || WORDS[wanted[1].toLowerCase()] || 0 : Math.max(...choices.map((c) => c.values.length));
      const short = choices.filter((c) => c.values.length < want);
      presets.push({
        preset: {
          name: part.label, instructions: partMd, parameters: [], locked, metrics, repetitions, stopTick, questions: asked, choices, ...extra,
        },
        findings: [
          { what: "Varies", status: "guessed", note: `the student chooses one of the ${free.length} settings not marked “do not change” (${names.join(", ")}) at Start; the others stay at the chart's values` },
          { what: "Values", status: "guessed", note: "each starts with its lowest, the chart's and its highest value (the middle of its range where the chart's is at an end); students may choose others within its range" },
          ...short.map((c) => ({ what: "Values", status: "missing" as Status, note: `${c.name} starts with ${c.values.length} value${c.values.length === 1 ? "" : "s"} (${c.values.join(", ")}) where the document asks for ${want}: add one under More` })),
          ...(asked.length < questions.length ? [{ what: "Fields", status: "found" as Status, note: "“Parameter Chosen”: the choice the student makes at Start" }] : []),
          ...common, ...notes, questionsFound(asked)],
        complete: free.length > 0,
        flags: partFlags("the setting you chose"),
      });
      return;
    }
    const tableText = (rows ?? []).map((r) => r.global.name);
    const named = sliders.filter((g) => new RegExp(`(^|[^\\w-])${g.name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}([^\\w-]|$)`, "i").test(text));
    // A number that counts runs or ticks ("200, 4 times each") isn't one of the values.
    const seq = text.match(/from\s+(-?\d+(?:\.\d+)?(?:\s*(?:,|to|and|then)\s*-?\d+(?:\.\d+)?(?!\.?\d|\s*(?:times?|runs?|ticks?)\b))+)/i);
    const values = seq ? seq[1].match(/-?\d+(?:\.\d+)?/g)! : [];
    const g = named.length ? named[0] : undefined;
    const why: Finding[] = g
      ? [{ what: "Varies", status: named.length === 1 ? "found" : "guessed", note: named.length === 1 ? `the part names ${g.name}` : `the part names ${named.map((n) => n.name).join(", ")}; the first is taken` }]
      : [{ what: "Varies", status: "missing", note: `no slider is named${tableText.length ? "" : " and no table lists them"}; choose it in the preset` }];
    if (g) why.push(values.length
      ? { what: "Values", status: "guessed", note: `${values.join(", ")}, read from “${seq![0]}”` }
      : { what: "Values", status: "guessed", note: `not stated: to start with ${startingValues(g).join(", ")}` });
    // A part that asks students to observe or watch, with no slider or values: an observation
    // part, where they run the model themselves and take snapshots.
    if (!g && !values.length && /\b(observe|watch|notice|look at|snapshot|screenshot)/i.test(text)) {
      const moments = [...new Set([...text.matchAll(/\bat tick (\d+)/gi)].map((m) => `At tick ${m[1]}`))];
      const { locked, notes } = lockedFrom([]);
      presets.push({
        preset: {
          name: part.label, instructions: partMd, parameters: [], locked, metrics: [], repetitions: 1, stopTick: 0, questions,
          kind: "observe", snapshots: moments.map((n) => ({ name: n, questions: [] })), ...extra, pictures: undefined,
        },
        findings: [
          { what: "Kind", status: "guessed", note: "the part asks students to observe or watch, with no runs or values: they run the model on the Interface tab and take snapshots" },
          moments.length
            ? { what: "Snapshots", status: "guessed", note: `${moments.join(", ")}, from the text` }
            : { what: "Snapshots", status: "missing", note: "none named: students take them as they like" },
          ...notes, questionsFound(questions)],
        complete: true,
        flags: [],
      });
      return;
    }
    presets.push(make(part.label, g, g ? (values.length ? values : startingValues(g)) : [], why));
  });
  if (lateText && !parts.length) instructions += `\n\n${lateText}`;
  return { title, instructions, presets, findings, flags, assistantOff: noAiWords(md) };
}

/** How many of each the review shows. */
export function countFindings(r: ReadAssignment): Record<Status, number> {
  const out: Record<Status, number> = { found: 0, guessed: 0, missing: 0 };
  for (const f of [...r.findings, ...r.presets.flatMap((p) => p.findings)]) out[f.status]++;
  return out;
}
