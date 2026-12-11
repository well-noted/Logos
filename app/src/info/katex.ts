// Registers KaTeX (MIT) as the Info tab's equation engine (latex.ts). Nothing from the
// LaTeX reaches the page but KaTeX's own markup: no links, no pictures, no raw HTML (`trust`
// is off), and a bounded size and macro expansion.

import katex from "katex";
import { setLatexEngine } from "./latex";

setLatexEngine((latex, display) => katex.renderToString(latex, {
  displayMode: display, throwOnError: true, trust: false, strict: "ignore",
  maxSize: 30, maxExpand: 1000, output: "htmlAndMathml",
}));
