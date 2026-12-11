// Math in a notebook's Markdown cells, as Jupyter and GitHub write it: `$x$` inline and
// `$$x = y$$` on its own. The typesetting is the Info tab's (info/latex.ts, KaTeX, offline); this
// finds the math, keeps it out of the Markdown (a `_` or `*` inside it is not emphasis), and puts
// the typeset equation back. Code (fenced blocks and `code spans`) is left alone, and a dollar
// sign in prose is not math: an opening `$` needs a non-space right after it, a closing one a
// non-space right before it and no digit after it (pandoc's rule), so "costs $5 and $6" stays
// text. `\$` is a dollar sign.

import { render } from "../info/markdown";
import { typesetLatex } from "../info/latex";

export interface MathSpan { latex: string; display: boolean; raw: string }

const TOKEN = (n: number) => `LOGOSMATH${n}Q`;

/** `src` with each math span replaced by a token, and the spans found. */
export function takeMath(src: string): { text: string; spans: MathSpan[] } {
  const spans: MathSpan[] = [];
  let out = "";
  let i = 0;
  const n = src.length;
  const take = (latex: string, display: boolean, raw: string) => {
    spans.push({ latex, display, raw });
    out += TOKEN(spans.length - 1);
  };
  while (i < n) {
    const atLineStart = i === 0 || src[i - 1] === "\n";
    // A fenced code block: copied through to its closing fence.
    if (atLineStart) {
      const f = /^ {0,3}(```+|~~~+)/.exec(src.slice(i, i + 200));
      if (f) {
        const fence = f[1]!;
        const close = new RegExp(`\\n {0,3}${fence[0] === "`" ? "`" : "~"}{${fence.length},}[ \\t]*(\\n|$)`);
        const m = close.exec(src.slice(i + f[0].length));
        const end = m ? i + f[0].length + m.index + m[0].length : n;
        out += src.slice(i, end);
        i = end;
        continue;
      }
    }
    const c = src[i]!;
    if (c === "\\" && i + 1 < n) { out += c + src[i + 1]; i += 2; continue; }
    if (c === "`") {
      const run = /^`+/.exec(src.slice(i))![0];
      const close = src.indexOf(run, i + run.length);
      if (close >= 0) { out += src.slice(i, close + run.length); i = close + run.length; continue; }
      out += run; i += run.length; continue;
    }
    if (c === "$") {
      if (src[i + 1] === "$") {
        // $$ ... $$ (may span lines).
        let j = i + 2;
        let end = -1;
        while (j < n) {
          if (src[j] === "\\") { j += 2; continue; }
          if (src[j] === "$" && src[j + 1] === "$") { end = j; break; }
          j++;
        }
        if (end > i + 2 && src.slice(i + 2, end).trim() !== "") {
          take(src.slice(i + 2, end).trim(), true, src.slice(i, end + 2));
          i = end + 2;
          continue;
        }
        out += "$$"; i += 2; continue;
      }
      // $ ... $ on one paragraph.
      const next = src[i + 1];
      if (next !== undefined && !/\s/.test(next)) {
        let j = i + 1;
        let end = -1;
        while (j < n) {
          const d = src[j]!;
          if (d === "\\") { j += 2; continue; }
          if (d === "\n" && src[j + 1] === "\n") break;
          if (d === "$" && !/\s/.test(src[j - 1] ?? " ") && !/[0-9]/.test(src[j + 1] ?? "")) { end = j; break; }
          j++;
        }
        if (end > i + 1) {
          take(src.slice(i + 1, end), false, src.slice(i, end + 1));
          i = end + 1;
          continue;
        }
      }
    }
    out += c;
    i++;
  }
  return { text: out, spans };
}

const escapeHtml = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** The cell's Markdown as HTML with its math typeset. LaTeX KaTeX cannot read is shown as written. */
export function renderNotebookMarkdown(md: string, markdown: (s: string) => string = render): string {
  const { text, spans } = takeMath(md);
  let html = markdown(text);
  if (spans.length === 0) return html;
  const put = (k: number, inBlock: boolean): string => {
    const s = spans[k]!;
    const typeset = typesetLatex(s.latex, s.display);
    if (typeset === null) return `<code class="nb-math-raw">${escapeHtml(s.raw)}</code>`;
    return s.display && inBlock ? `<div class="info-latex-block">${typeset}</div>` : typeset;
  };
  // A display equation alone in its paragraph is a block; anywhere else it stays in the line.
  html = html.replace(/<p>\s*LOGOSMATH(\d+)Q\s*<\/p>/g, (all, k: string) => (spans[+k]!.display ? put(+k, true) : all));
  return html.replace(/LOGOSMATH(\d+)Q/g, (_all, k: string) => put(+k, false));
}
