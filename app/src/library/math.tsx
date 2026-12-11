// Math in the Module Library: KaTeX with the options the app uses for the Info tab (infokatex.ts), so a
// formula looks the same here. If KaTeX cannot read a formula, the LaTeX source shows in code, and the
// catalog's plain text stays beside it (nothing is lost). The LaTeX itself is in tex.ts.

import katex from "katex";
import "katex/dist/katex.min.css";
import type { TexEntry } from "./tex";

/** A formula as KaTeX HTML, or null when KaTeX cannot read it. */
export function typeset(src: string, display: boolean): string | null {
  try {
    return katex.renderToString(src, { displayMode: display, throwOnError: true, trust: false, strict: "ignore", maxSize: 30, maxExpand: 1000, output: "htmlAndMathml" });
  } catch { return null; }
}

/** One formula: typeset, or its source in code when it cannot be. */
export function Tex({ src, display = false }: { src: string; display?: boolean }) {
  const html = typeset(src, display);
  return html === null
    ? <code class="texfb" title="LaTeX source (KaTeX could not typeset it)">{src}</code>
    : <span dangerouslySetInnerHTML={{ __html: html }} />;
}

/** Splits text with $inline$ math into plain and math parts. */
export function splitMath(text: string): { math: boolean; text: string }[] {
  return text.split(/(\$[^$]+\$)/).filter((p) => p !== "").map((p) => (p.length > 2 && p[0] === "$" && p[p.length - 1] === "$" ? { math: true, text: p.slice(1, -1) } : { math: false, text: p }));
}

/** Text with $inline$ math typeset; `plain` (the catalog's own words) shows when there is no LaTeX version. */
export function Inline({ tex, plain }: { tex?: string; plain: string }) {
  if (!tex) return <>{plain}</>;
  return <>{splitMath(tex).map((p) => (p.math ? <Tex src={p.text} /> : <>{p.text}</>))}</>;
}

/** A module's formulas, each with its caption, and the catalog line they are written from. */
export function Formulas({ entry }: { entry: TexEntry | undefined }) {
  if (!entry) return null;
  return (
    <div class="ml-formulas">
      {entry.f.map(([src, cap]) => (
        <div class="fx">
          <Tex src={src} display />
          {cap && <div class="cap"><Inline tex={cap} plain={cap.replace(/\$/g, "")} /></div>}
        </div>
      ))}
      <p class="small muted">Formula as the catalog states it: <code>{entry.src}</code></p>
    </div>
  );
}
