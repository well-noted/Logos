// Runs a model in the engine a web page carries (the `logos-web` crate built for wasm32) under
// Node, and writes what the `worlds` tool writes for it: the world's hashes after setup and
// after each go step, how the run ended, and a hash of what was printed. `web.py` compares the
// record with the `worlds` tool's for the same model, which must be the same, bit for bit.
//
//   node tools/worlds/web.mjs WASM MODEL OUT --pressed JSON [--steps N] [--font FILE] [--page HTML]
//
// MODEL is a .nlogox file; the files its code includes are read from beside it, as a page
// carries them. --pressed is the `worlds` record's `pressed` line (setup, untilStopped, go), so
// the same buttons are pressed. The model opens with seed 42 and runs `startup`, then
// `random-seed 42` and the setup buttons, then go as a forever button's iterations, as the
// tool does. --font is the label font (the tool's is the system's).
//
// --page is a page the `logos export-page` command made for MODEL: the model's text and its data
// files (assets, gzip in base 64) are then those the page carries, given to the engine as the
// page's worker gives them, so the run checks the exporter as well as the engine.

import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : fallback;
};
const [wasmPath, modelPath, outPath] = args;
const pressed = JSON.parse(opt("--pressed", "{}"));
const steps = Number(opt("--steps", "100"));
const fontPath = opt("--font", null);
const pagePath = opt("--page", null);

const module = await WebAssembly.compile(fs.readFileSync(wasmPath));
const imports = {
  env: {
    logos_now_ms: () => performance.now(),
    logos_date_ms: () => Date.now(),
    logos_tz_minutes: () => -new Date().getTimezoneOffset(),
  },
};
// Imports the engine never calls (proj4rs's, for a page without gis): they throw if called.
for (const i of WebAssembly.Module.imports(module)) {
  imports[i.module] ??= {};
  if (!(i.name in imports[i.module])) {
    imports[i.module][i.name] = () => { throw new Error(`${i.module}.${i.name} is not in a page`); };
  }
}
const { exports: x } = await WebAssembly.instantiate(module, imports);

const enc = new TextEncoder();
const dec = new TextDecoder();
function send(fn, bytes) {
  const p = x.lw_alloc(bytes.length);
  new Uint8Array(x.memory.buffer, p, bytes.length).set(bytes);
  fn(p, bytes.length);
  x.lw_free(p, bytes.length);
}
function call(request) {
  send(x.lw_call, enc.encode(JSON.stringify(request)));
  return JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, x.lw_out_ptr(), x.lw_out_len())));
}

if (fontPath) send(x.lw_font, fs.readFileSync(fontPath));
let text = fs.readFileSync(modelPath, "utf8");
const dir = path.dirname(modelPath);
x.lw_assets_clear();
if (pagePath) {
  const html = fs.readFileSync(pagePath, "utf8");
  const found = /<script type="application\/json" id="logos-page">([\s\S]*?)<\/script>/.exec(html);
  if (!found) throw new Error(`${pagePath} has no model data`);
  const pageData = JSON.parse(found[1]);
  const name = path.basename(modelPath);
  const m = pageData.models.find((q) => q.name === name) ?? pageData.models[0];
  text = m.text;
  for (const [file, b64] of Object.entries(m.assets ?? {})) {
    const data = zlib.gunzipSync(Buffer.from(b64, "base64"));
    const nameBytes = enc.encode(file);
    const pp = x.lw_alloc(nameBytes.length);
    new Uint8Array(x.memory.buffer, pp, nameBytes.length).set(nameBytes);
    const dp = x.lw_alloc(data.length);
    new Uint8Array(x.memory.buffer, dp, data.length).set(data);
    x.lw_asset(pp, nameBytes.length, dp, data.length);
    x.lw_free(pp, nameBytes.length);
    x.lw_free(dp, data.length);
  }
}
const includes = [];
const block = /__includes\s*\[([^\]]*)\]/i.exec(text);
for (const m of block ? block[1].matchAll(/"([^"]+)"/g) : []) {
  const file = path.join(dir, m[1]);
  if (fs.existsSync(file)) includes.push([m[1], fs.readFileSync(file, "utf8")]);
}
const started = performance.now();
const opened = call({ op: "open", model: text, name: path.basename(modelPath), includes, seed: 42 });
let record;
if (opened.ok === false) {
  record = `end not opened: open: ${opened.error}\n`;
} else {
  const r = call({
    op: "worlds", setup: pressed.setup ?? null, untilStopped: pressed.untilStopped ?? null,
    go: pressed.go ?? null, steps,
  });
  record = r.record;
}
fs.writeFileSync(outPath, record);
process.stderr.write(`web ${((performance.now() - started) / 1000).toFixed(2)} s\n`);
