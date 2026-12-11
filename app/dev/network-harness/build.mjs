// Builds the Network harness (main.tsx) into the folder given, with an index.html. Run from
// app/: `node dev/network-harness/build.mjs <folder>`, serve the folder and open it.
import * as esbuild from "esbuild";
import { copyFileSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2];
if (!out) {
  console.error("usage: node dev/network-harness/build.mjs <folder>");
  process.exit(2);
}
mkdirSync(out, { recursive: true });
writeFileSync(join(out, "index.html"), `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Logos Network harness</title>
<link rel="stylesheet" href="main.css?v=${Date.now()}"></head>
<body><div id="app"></div><script type="module" src="main.js?v=${Date.now()}"></script></body></html>
`);
for (const f of ["alaska-floor-hints.txt", "alaska-link-breeds.txt"]) copyFileSync(join("tests/fixtures", f), join(out, f));
await esbuild.build({
  entryPoints: ["dev/network-harness/main.tsx"],
  outdir: out,
  entryNames: "main",
  bundle: true,
  format: "esm",
  target: ["chrome115"],
  jsx: "automatic",
  jsxImportSource: "preact",
  loader: { ".woff2": "file", ".woff": "file", ".svg": "dataurl", ".png": "dataurl", ".jpg": "dataurl", ".lgw": "text", ".nlogox": "text" },
  splitting: true,
  logLevel: "warning",
});
