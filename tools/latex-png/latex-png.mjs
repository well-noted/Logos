#!/usr/bin/env node
// latex-png: LaTeX to the PNG and the Markdown line for a model's Info tab.
//
//   node latex-png.mjs "S(f) \propto 1/f^{\alpha}" --model path/to/model-folder --name eq-pink-1
//   node latex-png.mjs --file equations.txt --model path/to/model-folder
//
// Writes <model>/info/<name>.png and prints `![latex: ...](file:info/<name>.png)`: NetLogo
// 7.0.4 shows the picture, and Logos renders the LaTeX in place, with the picture as its
// fallback (docs/info-html.md). Options:
//   --model <folder>   the model's folder; the PNG goes in its info/ folder (default ".")
//   --out <file.png>   an exact output path instead (its folder's name is used in the line)
//   --name <name>      the file name without .png (default: a short hash of the LaTeX)
//   --display          display style (fractions and limits full size); default is inline
//   --size <px>        the em size in pixels (default 22, about a line of NetLogo's Info text)
//   --scale <n>        pixel multiplier for a sharper picture (default 1); above 1 the line is
//                      an <img> tag with the natural width, since NetLogo shows pixels as they are
//   --color <css>      ink color (default #000000)
//   --transparent      no background (default: white, which reads in NetLogo's dark theme too)
//   --background <css> another background color
// A --file holds one equation per line, "name: latex"; blank lines and # lines are skipped.
//
// Why the printed alt text has doubled backslashes: Markdown reads a backslash before punctuation
// as an escape (`\,` is a plain comma), so the line says `\\,`; Logos undoes it and typesets
// `\,`. `\alpha` is left alone. Paste the line as printed and never "fix" the backslashes.

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { basename, dirname, join, resolve } from "node:path";
import { infoLine, renderPng } from "./render.mjs";

function parse(argv) {
  const o = { _: [] };
  const takes = new Set(["model", "out", "name", "size", "scale", "color", "background", "file"]);
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a.startsWith("--")) {
      const k = a.slice(2);
      if (takes.has(k)) o[k] = argv[++i];
      else o[k] = true;
    } else o._.push(a);
  }
  return o;
}

async function one(latex, name, o) {
  const out = o.out ? resolve(o.out) : join(resolve(o.model ?? "."), "info", `${name}.png`);
  mkdirSync(dirname(out), { recursive: true });
  const opts = {
    display: !!o.display,
    size: o.size ? Number(o.size) : 22,
    scale: o.scale ? Number(o.scale) : 1,
    color: o.color ?? "#000000",
    background: o.transparent ? "transparent" : (o.background ?? "#ffffff"),
  };
  const r = await renderPng(latex, opts);
  writeFileSync(out, r.png);
  const src = `file:${basename(dirname(out))}/${basename(out)}`.replace(/ /g, "%20");
  const line = infoLine(latex, src, { width: r.width, scale: opts.scale });
  console.error(`${out}  ${r.width}x${r.height} px`);
  return line;
}

const o = parse(process.argv.slice(2));
if (o.help || (!o._.length && !o.file)) {
  console.error(readFileSync(new URL(import.meta.url), "utf8").split("\n").slice(1, 24).map((l) => l.replace(/^\/\/ ?/, "")).join("\n"));
  process.exit(o.help ? 0 : 2);
}
try {
  if (o.file) {
    for (const raw of readFileSync(o.file, "utf8").split(/\r?\n/)) {
      const l = raw.trim();
      if (!l || l.startsWith("#")) continue;
      const m = /^([\w.-]+)\s*:\s*(.+)$/.exec(l);
      if (!m) throw new Error(`line needs "name: latex": ${l}`);
      console.log(await one(m[2], m[1], { ...o, out: undefined }));
    }
  } else {
    const latex = o._.join(" ");
    const name = o.name ?? "eq-" + createHash("sha256").update(latex).digest("hex").slice(0, 8);
    console.log(await one(latex, name, o));
  }
} catch (e) {
  console.error("latex-png: " + (e?.message ?? e));
  process.exit(1);
}
