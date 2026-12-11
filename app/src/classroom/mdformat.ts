// Markdown for an assignment's instructions: the safe renderer every view, report and
// handout uses, the toolbar's edits, and the handout's page. Kept apart from the screens so the
// tests can run them.

import { Marked } from "marked";

const escapeHtml = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const attr = (s: string) => escapeHtml(s).replace(/"/g, "&quot;");

/** Whether an address is on another computer. */
const isRemote = (href: string) => /^(https?:)?\/\//i.test(href.trim());
/** Links that may be followed: the web (opened in the system browser), mail, and a place in the
 * page. Anything else (`javascript:`, `data:`, a file) is left as text. */
const safeLink = (href: string) => /^(https?:\/\/|mailto:|#)/i.test(href.trim());

/** An assignment's Markdown: raw HTML is shown as text, links only to the web, mail or the page
 * itself, and pictures only from files beside the model (`file:` paths, as the Info tab writes
 * them), which the host fills in; a picture on the web is a link, so nothing is fetched. */
const assignmentMarkdown = new Marked({
  gfm: true,
  renderer: {
    html: (token: { text: string }) => escapeHtml(token.text),
    link(token: { href: string; title?: string | null; tokens: unknown[] }) {
      const text = (this as unknown as { parser: { parseInline(t: unknown[]): string } }).parser.parseInline(token.tokens);
      if (!safeLink(token.href)) return text;
      const title = token.title ? ` title="${attr(token.title)}"` : "";
      return `<a href="${attr(token.href)}"${title}>${text}</a>`;
    },
    image: (token: { href: string; title?: string | null; text: string }) => {
      if (isRemote(token.href)) return `<a href="${attr(token.href)}">${escapeHtml(token.text || token.href)}</a>`;
      if (!/^file:/i.test(token.href.trim())) return escapeHtml(token.text);
      const title = token.title ? ` title="${attr(token.title)}"` : "";
      return `<img data-info-src="${attr(token.href.trim())}" alt="${attr(token.text)}"${title}>`;
    },
  },
});

/** An assignment's instructions as HTML. Bold or italic around punctuation alone ("times**.**",
 * which Word imports made earlier hold) isn't emphasis in Markdown and would show its marks,
 * so the marks go. */
export function renderMarkdown(md: string): string {
  const clean = (md ?? "").replace(/(\*\*|__|\*|_)([.,;:!?)]+)\1/g, "$2");
  return assignmentMarkdown.parse(clean, { async: false }) as string;
}

/** The `file:` pictures `html` names, each once, in order. */
export function picturesIn(html: string): string[] {
  const out: string[] = [];
  for (const m of html.matchAll(/data-info-src="([^"]*)"/g)) {
    const src = m[1].replace(/&quot;/g, '"').replace(/&gt;/g, ">").replace(/&lt;/g, "<").replace(/&amp;/g, "&");
    if (!out.includes(src)) out.push(src);
  }
  return out;
}

/** `html` with each `file:` picture given its address (a `data:` one, for a page that travels). */
export function withPictures(html: string, addresses: Record<string, string>): string {
  return html.replace(/<img data-info-src="([^"]*)"/g, (whole, raw: string) => {
    const src = raw.replace(/&quot;/g, '"').replace(/&gt;/g, ">").replace(/&lt;/g, "<").replace(/&amp;/g, "&");
    const address = addresses[src];
    return address && /^data:image\//.test(address) ? `<img src="${attr(address)}"` : whole;
  });
}

// ---- the toolbar -----------------------------------------------------------------------------

/** Text with a selection, as the editor has it. */
export interface Edit { text: string; from: number; to: number }

/** Wraps the selection in `mark` (`**` bold, `_` italic), or the word `placeholder` selected. */
export function wrap(e: Edit, mark: string, placeholder: string): Edit {
  const sel = e.text.slice(e.from, e.to);
  const inner = sel || placeholder;
  const text = e.text.slice(0, e.from) + mark + inner + mark + e.text.slice(e.to);
  return { text, from: e.from + mark.length, to: e.from + mark.length + inner.length };
}

/** The start and end of the lines the selection touches. */
function lines(e: Edit): [number, number] {
  const start = e.text.lastIndexOf("\n", e.from - 1) + 1;
  const nl = e.text.indexOf("\n", e.to);
  return [start, nl < 0 ? e.text.length : nl];
}

/** Gives the selected lines `prefix`, or takes it off when every line has it. `numbered` counts
 * the lines (1., 2., ...). */
export function prefixLines(e: Edit, prefix: string, numbered = false): Edit {
  const [start, end] = lines(e);
  const block = e.text.slice(start, end).split("\n");
  const has = (l: string) => (numbered ? /^\d+\. /.test(l) : l.startsWith(prefix));
  const all = block.every((l) => has(l) || !l.trim());
  const next = block.map((l, i) => {
    if (!l.trim()) return l;
    if (all) return numbered ? l.replace(/^\d+\. /, "") : l.slice(prefix.length);
    return (numbered ? `${i + 1}. ` : prefix) + l.replace(/^(#{1,6} |- |\d+\. )/, "");
  }).join("\n");
  const text = e.text.slice(0, start) + next + e.text.slice(end);
  return { text, from: start, to: start + next.length };
}

/** Makes the selected line a heading (`## `), or plain text again. */
export function heading(e: Edit): Edit {
  const [start, end] = lines(e);
  const line = e.text.slice(start, end);
  const next = /^#{1,6} /.test(line) ? line.replace(/^#{1,6} /, "") : `## ${line}`;
  const text = e.text.slice(0, start) + next + e.text.slice(end);
  return { text, from: start, to: start + next.length };
}

/** Makes the selection a link to an address the person types, with the address selected. */
export function link(e: Edit): Edit {
  const label = e.text.slice(e.from, e.to) || "link text";
  const url = "https://";
  const inserted = `[${label}](${url})`;
  const text = e.text.slice(0, e.from) + inserted + e.text.slice(e.to);
  const at = e.from + label.length + 3;
  return { text, from: at, to: at + url.length };
}

/** Puts `markdown` (a picture) on a line of its own at the selection. */
export function insertBlock(e: Edit, markdown: string): Edit {
  const before = e.text.slice(0, e.from);
  const after = e.text.slice(e.to);
  const lead = before && !before.endsWith("\n\n") ? (before.endsWith("\n") ? "\n" : "\n\n") : "";
  const trail = after && !after.startsWith("\n\n") ? (after.startsWith("\n") ? "\n" : "\n\n") : "";
  const text = before + lead + markdown + trail + after;
  const at = before.length + lead.length + markdown.length;
  return { text, from: at, to: at };
}

// ---- the handout ----------------------------------------------------------------------------

/** One part of a handout, its instructions already rendered. */
export interface HandoutPart {
  name: string;
  instructionsHtml: string;
  varies: string;
  values: string[];
  range: string | null;
  repetitions: number;
  stop: string;
  locked: { name: string; value: string }[];
  /** The pictures of the view the part asks for, in words. */
  pictures?: string[];
  questions: string[];
  /** A part where the student chooses: each setting they may choose, in words. */
  choices?: string[];
  /** An observation part: the moments it names, in words (empty: as the student likes). */
  observe?: string[];
}

/** The handout as one page to print: the title and instructions, each part with what it varies,
 * the runs per value, how runs stop, the locked settings with their values and the numbered
 * questions, and at the end who made the assignment and the model's credit, a line each. */
export function handoutHtml(title: string, instructionsHtml: string, parts: HandoutPart[], credit: string, author = ""): string {
  const part = (p: HandoutPart, i: number) => `
<section class="part">
<h2>${i + 1}. ${escapeHtml(p.name)}</h2>
${p.instructionsHtml}
<table class="facts"><tbody>
${p.observe
    ? `<tr><th>Observe</th><td>run the model on the Interface tab and take a snapshot ${p.observe.length ? `at each of these:<ul>${p.observe.map((o) => `<li>${escapeHtml(o)}</li>`).join("")}</ul>` : "at each moment you want to keep"}</td></tr>`
    : p.choices?.length
    ? `<tr><th>Varies</th><td>one setting the student chooses, the others held at their values:<ul>${p.choices.map((c) => `<li>${escapeHtml(c)}</li>`).join("")}</ul></td></tr>`
    : `<tr><th>Varies</th><td><code>${escapeHtml(p.varies)}</code>: ${escapeHtml(p.values.join(", ") || "values you choose")}${p.range ? ` (${escapeHtml(p.range)})` : ""}</td></tr>`}
${p.observe ? "" : `<tr><th>Runs per value</th><td>${p.repetitions}</td></tr>
<tr><th>Each run stops</th><td>${escapeHtml(p.stop)}</td></tr>`}
${p.pictures?.length ? `<tr><th>Pictures of the view</th><td>${p.pictures.map(escapeHtml).join("; ")}; Logos takes them when the runs have finished</td></tr>` : ""}
${p.locked.length ? `<tr><th>Locked ("do not change")</th><td>${p.locked.map((l) => `<code>${escapeHtml(l.name)}</code> = ${escapeHtml(l.value)}`).join(", ")}</td></tr>` : ""}
</tbody></table>
${p.questions.length ? `<h3>Questions</h3>\n<ol>${p.questions.map((q) => `<li>${escapeHtml(unnumbered(q))}</li>`).join("")}</ol>` : ""}
</section>`;
  return `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>${escapeHtml(title)}</title>
<style>${HANDOUT_STYLE}</style></head>
<body><main>
<h1>${escapeHtml(title)}</h1>
${instructionsHtml}
${parts.map(part).join("\n")}
${author.trim() || credit.trim() ? `<footer class="credit">${author.trim() ? `<p>Assignment by ${escapeHtml(author.trim())}</p>` : ""}${credit.trim() ? `<p>${escapeHtml(credit.trim())}</p>` : ""}</footer>` : ""}
</main></body></html>
`;
}

/** A question without the number it was written with ("1. What..."), since the list numbers it. */
function unnumbered(question: string): string {
  return question.replace(/^\s*\d+[.)]\s+/, "");
}

const HANDOUT_STYLE = "body{font-family:'Segoe UI',system-ui,sans-serif;color:#1f2328;background:#fff;margin:0;line-height:1.45}"
  + "main{max-width:760px;margin:0 auto;padding:24px}h1{font-size:1.6em;margin:0 0 8px}"
  + "h2{font-size:1.25em;margin:24px 0 6px;border-bottom:1px solid #d1d9e0;padding-bottom:3px}h3{font-size:1.05em;margin:14px 0 4px}"
  + "table{border-collapse:collapse;margin:8px 0}th,td{border:1px solid #d1d9e0;padding:3px 8px;text-align:left;vertical-align:top}"
  + "thead th{background:#dbe9f5}table.facts th{background:#f6f8fa;width:170px}img{max-width:100%}code{font-family:Consolas,monospace;font-size:.95em}"
  + "ol,ul{padding-left:1.6em}ol ol{list-style-type:lower-alpha;padding-left:2.2em}ol ol>li::marker{content:'(' counter(list-item,lower-alpha) ') '}"
  + ".credit{margin-top:28px;padding-top:8px;border-top:1px solid #d1d9e0;color:#59636e;font-size:.9em}"
  + "@page{margin:18mm}@media print{main{padding:0}section.part{break-inside:auto}h2{break-after:avoid}}";
