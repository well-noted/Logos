// Builds the data panel's parts page (main.tsx) into the folder given, with an index.html. Run from app/:
// `node dev/datastep-harness/build.mjs <folder>`, then serve the folder (`node dev/app-harness/serve.mjs <folder> <port>`).
import * as esbuild from "esbuild";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2];
if (!out) {
  console.error("usage: node dev/datastep-harness/build.mjs <folder>");
  process.exit(2);
}
mkdirSync(out, { recursive: true });
writeFileSync(join(out, "index.html"), `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Logos data panel parts</title>
<link rel="stylesheet" href="main.css"></head>
<body><div id="app"></div><script type="module" src="main.js"></script></body></html>
`);
await esbuild.build({
  entryPoints: ["dev/datastep-harness/main.tsx"],
  outdir: out,
  entryNames: "main",
  bundle: true,
  format: "esm",
  target: ["chrome115"],
  jsx: "automatic",
  jsxImportSource: "preact",
  loader: { ".woff2": "file", ".woff": "file", ".svg": "dataurl", ".png": "dataurl", ".jpg": "dataurl", ".lgw": "text", ".nlogox": "text" },
  assetNames: "fonts/[name]-[hash]",
  logLevel: "warning",
});
