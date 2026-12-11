// Builds the chat harness (main.tsx) into the folder given, with an index.html. Run from app/:
// `node dev/chat-harness/build.mjs <folder>`.
import * as esbuild from "esbuild";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2];
if (!out) {
  console.error("usage: node dev/chat-harness/build.mjs <folder>");
  process.exit(2);
}
mkdirSync(out, { recursive: true });
writeFileSync(join(out, "index.html"), `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Logos chat harness</title>
<link rel="stylesheet" href="main.css"></head>
<body><div id="app"></div><script type="module" src="main.js"></script></body></html>
`);
await esbuild.build({
  entryPoints: ["dev/chat-harness/main.tsx"],
  outdir: out,
  entryNames: "main",
  bundle: true,
  format: "esm",
  target: ["chrome110"],
  jsx: "automatic",
  jsxImportSource: "preact",
  loader: { ".woff2": "file", ".woff": "file" },
  logLevel: "warning",
});
