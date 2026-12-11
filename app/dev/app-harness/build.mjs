// Builds the whole-app harness (main.tsx) into the folder given, with an index.html. Run from app/:
// `node dev/app-harness/build.mjs <folder>`.
import * as esbuild from "esbuild";
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2];
if (!out) {
  console.error("usage: node dev/app-harness/build.mjs <folder>");
  process.exit(2);
}
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
writeFileSync(join(out, "index.html"), `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Logos app harness</title>
<link rel="stylesheet" href="main.css"></head>
<body><div id="app"></div><script type="module" src="main.js"></script></body></html>
`);
await esbuild.build({
  entryPoints: ["dev/app-harness/main.tsx"],
  outdir: out,
  entryNames: "main",
  bundle: true,
  format: "esm",
  splitting: true,
  chunkNames: "chunks/[name]-[hash]",
  target: ["chrome110", "safari16"],
  jsx: "automatic",
  jsxImportSource: "preact",
  loader: { ".woff2": "file", ".woff": "file", ".ttf": "file", ".svg": "dataurl", ".png": "dataurl", ".jpg": "dataurl", ".lgw": "text", ".nlogox": "text" },
  assetNames: "fonts/[name]-[hash]",
  sourcemap: true,
  logLevel: "warning",
});
