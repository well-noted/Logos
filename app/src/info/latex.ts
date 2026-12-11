// Equations in the Info tab (docs/info-html.md, "Equations"). An image whose alt text starts
// with `latex:` is an equation: `![latex: S(f) \propto 1/f^{\alpha}](file:info/eq-pink-1.png)`.
// NetLogo 7.0.4 shows the PNG; Logos typesets the LaTeX in place with KaTeX (MIT), offline, and
// keeps the PNG as the fallback for LaTeX KaTeX can't typeset. tools/latex-png makes the PNG.
// KaTeX itself is registered by katex.ts, which the desktop app and the web export import,
// so the phone's smaller program, which has no use for it, doesn't carry it.

/** Typesets LaTeX to HTML, or throws; set by katex.ts. */
let engine: ((latex: string, display: boolean) => string) | null = null;

export function setLatexEngine(e: (latex: string, display: boolean) => string) { engine = e; }

/** The LaTeX in an image's alt text, or null when the image isn't an equation. */
export function latexOf(alt: string): string | null {
  const m = /^\s*latex:\s*([\s\S]*\S)\s*$/i.exec(alt);
  return m ? m[1] : null;
}

/** The typeset equation as HTML, or null when it can't be typeset (the caller shows the
 * picture): no engine registered, or LaTeX KaTeX can't read. */
export function typesetLatex(latex: string, display: boolean): string | null {
  if (!engine) return null;
  try {
    const html = engine(latex, display);
    const title = latex.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
    return `<span class="info-latex" title="${title}">${html}</span>`;
  } catch {
    return null;
  }
}
