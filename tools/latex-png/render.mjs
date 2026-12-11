// LaTeX to PNG for a model's Info tab (docs/info-html.md, "Equations").
// MathJax (Apache-2.0) typesets the LaTeX to SVG with the glyphs drawn as paths, so nothing
// depends on a font; @napi-rs/canvas (MIT) draws that SVG into a PNG.

import { mathjax } from "mathjax-full/js/mathjax.js";
import { TeX } from "mathjax-full/js/input/tex.js";
import { SVG } from "mathjax-full/js/output/svg.js";
import { liteAdaptor } from "mathjax-full/js/adaptors/liteAdaptor.js";
import { RegisterHTMLHandler } from "mathjax-full/js/handlers/html.js";
import { AllPackages } from "mathjax-full/js/input/tex/AllPackages.js";
import { createCanvas, loadImage } from "@napi-rs/canvas";

const adaptor = liteAdaptor();
RegisterHTMLHandler(adaptor);
const doc = mathjax.document("", {
  InputJax: new TeX({ packages: AllPackages.filter((p) => !["bussproofs", "html", "noundefined", "noerrors"].includes(p)), formatError: (_jax, err) => { throw err; } }),
  OutputJax: new SVG({ fontCache: "none" }),
});

/** A typeset equation: the SVG text and its size in `ex` units, as MathJax gives it. */
export function typeset(latex, { display = false } = {}) {
  const node = doc.convert(latex, { display, em: 16, ex: 8, containerWidth: 80 * 16 });
  const svg = adaptor.innerHTML(node);
  if (/data-mjx-error|<merror/.test(svg)) throw new Error("MathJax could not typeset it");
  const w = /width="([\d.]+)ex"/.exec(svg), h = /height="([\d.]+)ex"/.exec(svg);
  if (!w || !h) throw new Error("MathJax gave no size");
  return { svg, widthEx: parseFloat(w[1]), heightEx: parseFloat(h[1]) };
}

/** The PNG for `latex`. `size` is the em size in pixels (the text size the equation sits
 * beside; NetLogo draws an Info picture at its own pixel size), `scale` multiplies the pixels
 * for a sharper picture, `color` is the ink, `background` a color or "transparent". */
export async function renderPng(latex, { display = false, size = 22, scale = 1, color = "#000000", background = "#ffffff", padding = 4 } = {}) {
  const { svg, widthEx, heightEx } = typeset(latex, { display });
  const px = (size / 2) * scale; // one ex is about half an em
  const w = Math.max(1, Math.ceil(widthEx * px)), h = Math.max(1, Math.ceil(heightEx * px));
  const pad = Math.round(padding * scale);
  const sized = svg
    .replace(/(<svg[^>]*?) width="[^"]*"/, `$1 width="${w}"`)
    .replace(/(<svg[^>]*?) height="[^"]*"/, `$1 height="${h}"`)
    .replace(/currentColor/g, color);
  const image = await loadImage(Buffer.from(sized));
  const canvas = createCanvas(w + 2 * pad, h + 2 * pad);
  const ctx = canvas.getContext("2d");
  if (background !== "transparent") { ctx.fillStyle = background; ctx.fillRect(0, 0, canvas.width, canvas.height); }
  ctx.drawImage(image, pad, pad, w, h);
  return { png: canvas.toBuffer("image/png"), width: canvas.width, height: canvas.height, scale };
}

/** The Markdown (or, for a scaled picture, HTML) line for a picture at `src`, with the LaTeX in
 * its alt text the way Logos reads it: `![latex: ...](src)` (docs/info-html.md). */
export function infoLine(latex, src, { width, scale = 1 } = {}) {
  if (scale > 1) {
    // An HTML attribute: no Markdown escapes, only HTML's.
    const alt = ("latex: " + latex.trim().replace(/\s*\n\s*/g, " ")).replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
    return `<img src="${src}" alt="${alt}" width="${Math.round(width / scale)}">`;
  }
  return `![latex: ${altEscape(latex)}](${src})`;
}

/** LaTeX as Markdown alt text: a bracket, and a backslash before punctuation (which Markdown
 * would read as an escape), get a backslash, and the line ends become spaces, so the alt text
 * reads back as the LaTeX it was. `\propto` stays as it is. */
export function altEscape(latex) {
  return latex.trim().replace(/\s*\n\s*/g, " ").replace(/\\(?=[!-/:-@[-`{-~])|[[\]]/g, (c) => "\\" + c);
}
