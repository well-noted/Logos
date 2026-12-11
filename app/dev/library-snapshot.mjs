// Builds app/src/library/snapshot.json and tex.ts from a Module Library mockup folder.
// Usage, from app/: node dev/library-snapshot.mjs <mockup folder> [uses.json]
// The snapshot is not live: it holds catalogs the mockup copied from the repository
// (decision modules, peer networks, environmental modules, equations, data, time) so the library
// has something to show for the parts the host does not serve (equations, data, time, peer
// networks) and for the extra context (worked examples, math) of the parts it does.
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import vm from "node:vm";

const dir = process.argv[2];
if (!dir) { console.error("usage: node dev/library-snapshot.mjs <mockup folder>"); process.exit(2); }
const out = new URL("../src/library/library", import.meta.url);
const read = (f) => readFileSync(join(dir, f), "utf8");
const code = read("data.js") + "\n" + read("tex.js") + "\n" + read("eqcode.js") +
  "\n;({ CATEGORIES, SHOWCASES, HOLDS, MODULES, ECO_INPUTS, FLUX_ASSUMPTIONS, FLUX_PARAMS, JANSSEN_ASSUMPTIONS, WIND_TABLE, EQCODE, WAVE_TEXT })";
const d = vm.runInNewContext(code, {});

const modules = d.MODULES.map((m) => {
  const { useWhen, notFit, checkedAgainst, ...rest } = m;
  return rest;
});
const snapshot = {
  note: "Snapshot, not live: a saved copy of the catalog text. Decision modules and environmental modules are overlaid by the host's live catalogs when it serves them.",
  categories: d.CATEGORIES, showcases: d.SHOWCASES, holds: d.HOLDS, ecoInputs: d.ECO_INPUTS,
  fluxAssumptions: d.FLUX_ASSUMPTIONS, fluxParams: d.FLUX_PARAMS, janssenAssumptions: d.JANSSEN_ASSUMPTIONS,
  windTable: d.WIND_TABLE, eqcode: d.EQCODE, waveText: d.WAVE_TEXT, modules,
};
writeFileSync(new URL("snapshot.json", out), JSON.stringify(snapshot, null, 1) + "\n");

// tex.ts: the mockup's LaTeX sources, typed.
const types = {
  TEX: "Record<string, TexEntry>", FLUX_TEX: "TexEntry", DESC_TEX: "Record<string, string>", METHOD_TEX: "Record<string, string>",
  OUT_TEX: "Record<string, string>", HOLDS_TEX: "Record<string, string>", ASSUME_TEX: "Record<string, string[]>",
  PARAM_SYM: "Record<string, string>", PARAM_UNIT: "Record<string, string>", PARAM_SRC_TEX: "Record<string, string>",
  UNIT_TEX: "Record<string, string>", INPUT_SYM: "Record<string, string>",
};
let tex = read("tex.js").replace(/^"use strict";\r?\n/m, "").replace(/\r\n/g, "\n");
for (const [k, t] of Object.entries(types)) tex = tex.replace(new RegExp(`^const ${k} = `, "m"), `export const ${k}: ${t} = `);
tex = tex.replace(/^const T = String\.raw;/m, "const T = String.raw;");
tex = tex.replace(/^\/\/ D7 Module Library mockup: /, "// Module Library: ").replace(/^/, "// Generated from the D7 mockup's tex.js by dev/library-snapshot.mjs; edit the mockup's source, not this copy.\n");
tex += "\n";
const head = "/** A formula: its LaTeX and a caption (which may hold $inline$ math). */\nexport type Formula = [string, string];\n/** The formulas of one module and the catalog file:line they are written from. */\nexport interface TexEntry { src: string; f: Formula[] }\n\n";
tex = tex.replace(/\n"use strict";/, "");
const idx = tex.indexOf("const T = String.raw;");
tex = tex.slice(0, idx) + head + tex.slice(idx);
writeFileSync(new URL("tex.ts", out), tex);
console.log(`snapshot: ${modules.length} modules; tex.ts written`);
