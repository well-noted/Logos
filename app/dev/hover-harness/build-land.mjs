// Builds the Landscape hover harness (land.tsx) into the folder given, with an index.html. Run from
// app/: `node dev/hover-harness/build-land.mjs <folder>`, serve the folder and open it.
import * as esbuild from "esbuild";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2];
if (!out) {
  console.error("usage: node dev/hover-harness/build.mjs <folder>");
  process.exit(2);
}
mkdirSync(out, { recursive: true });
writeFileSync(join(out, "index.html"), `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Hover cards landscape harness</title>
<link rel="stylesheet" href="land.css"></head>
<body><div id="app"></div><script type="module" src="land.js"></script></body></html>
`);
await esbuild.build({
  entryPoints: ["dev/hover-harness/land.tsx"],
  outdir: out,
  entryNames: "land",
  bundle: true,
  format: "esm",
  target: ["chrome115"],
  jsx: "automatic",
  jsxImportSource: "preact",
  loader: { ".woff2": "file", ".woff": "file", ".svg": "dataurl", ".png": "dataurl", ".jpg": "dataurl", ".lgw": "text", ".nlogox": "text" },
  logLevel: "warning",
});
