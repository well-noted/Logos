// Builds the front end into dist/ with esbuild. `node build.mjs --watch` rebuilds on change;
// `node build.mjs --test` builds the tests in tests/ and runs them with node's test runner.
import * as esbuild from "esbuild";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, resolve } from "node:path";
import { gzipSync, inflateSync } from "node:zlib";

// KaTeX's stylesheet lists each font in three formats; the app's WebView reads WOFF2, so
// the other two are left out (they would add about 1 MB to the program). The exported web
// page uses the same plugin, so its Info equations carry one font format as well.
const katexWoff2Only = {
  name: "katex-woff2-only",
  setup(b) {
    b.onLoad({ filter: /katex\.min\.css$/ }, (a) => ({
      contents: readFileSync(a.path, "utf8").replace(/,url\([^)]*\.woff\) format\("woff"\)/g, "").replace(/,url\([^)]*\.ttf\) format\("truetype"\)/g, ""),
      loader: "css", resolveDir: dirname(a.path),
    }));
  },
};

const watch = process.argv.includes("--watch");
const test = process.argv.includes("--test");

if (test) {
  rmSync("dist-test", { recursive: true, force: true });
  const entries = readdirSync("tests").filter((f) => f.endsWith(".test.ts")).map((f) => `tests/${f}`);
  await esbuild.build({
    entryPoints: entries, outdir: "dist-test", bundle: true, platform: "node", format: "esm",
    outExtension: { ".js": ".mjs" }, loader: { ".svg": "dataurl", ".png": "dataurl", ".jpg": "dataurl", ".lgw": "text", ".txt": "text", ".nlogox": "text", ".css": "empty" }, logLevel: "warning",
  });
  const files = readdirSync("dist-test").map((f) => `dist-test/${f}`);
  const r = spawnSync(process.execPath, ["--test", ...files], { stdio: "inherit" });
  process.exit(r.status ?? 1);
}

rmSync("dist", { recursive: true, force: true });
mkdirSync("dist", { recursive: true });
cpSync("index.html", "dist/index.html");
const options = {
  entryPoints: ["src/main.tsx"],
  outdir: "dist",
  bundle: true,
  format: "esm",
  // The 3D view (three.js) loads on first use, as a chunk of its own.
  splitting: true,
  chunkNames: "chunks/[name]-[hash]",
  target: ["chrome110", "safari16"],
  jsx: "automatic",
  jsxImportSource: "preact",
  // The logo (docs/media/logo) goes into the bundle as a data URL.
  // The built-in walkthroughs (src/tours/*.lgw) go in as their text.
  loader: { ".woff2": "file", ".woff": "file", ".svg": "dataurl", ".png": "dataurl", ".jpg": "dataurl", ".lgw": "text", ".txt": "text", ".nlogox": "text" },
  assetNames: "fonts/[name]-[hash]",
  plugins: [katexWoff2Only],
  sourcemap: true,
  minify: !watch,
  logLevel: "info",
};
// The mobile companion's phone app (src/mobile), which crates/logos-app includes in the
// program and serves to paired phones: one script and one stylesheet, system fonts only.
const mobile = {
  entryPoints: { mobile: "src/mobile/main.tsx" },
  outdir: "dist/mobile",
  bundle: true,
  format: "esm",
  target: ["chrome110", "safari16"],
  jsx: "automatic",
  jsxImportSource: "preact",
  minify: true,
  logLevel: "info",
};
// The template of a model exported as a web page (src/web, crates/logos-export): the page's
// script and styles with their fonts inside, the engine's worker, the engine (logos-web built
// for wasm32, gzip) and the view's label font. Built when the engine has been built
// (`cargo build --release -p logos-web --target wasm32-unknown-unknown`, or LOGOS_WEB_WASM names
// the file), or with `--web`, which needs it. Cargo writes to CARGO_TARGET_DIR when it is set
// (a relative one is from the repository, where cargo runs), so the engine is looked for there
// first.
const wasmIn = (target) => resolve("..", target, "wasm32-unknown-unknown/release/logos_web.wasm");
const wasmPlaces = process.env.LOGOS_WEB_WASM ? [process.env.LOGOS_WEB_WASM]
  : [process.env.CARGO_TARGET_DIR, "target"].filter(Boolean).map(wasmIn);
const webWasm = wasmPlaces.find((f) => existsSync(f));
const page = {
  entryPoints: { page: "src/web/page.tsx" },
  outdir: "dist/web",
  bundle: true,
  format: "iife",
  target: ["chrome110", "safari16"],
  jsx: "automatic",
  jsxImportSource: "preact",
  // One file: fonts and pictures inside the script and styles.
  loader: { ".woff2": "dataurl", ".woff": "dataurl", ".svg": "dataurl", ".png": "dataurl", ".jpg": "dataurl", ".lgw": "text", ".txt": "text", ".nlogox": "text" },
  plugins: [katexWoff2Only],
  legalComments: "none",
  minify: true,
  logLevel: "info",
};
const worker = {
  entryPoints: { worker: "src/web/worker.ts" },
  outdir: "dist/web",
  bundle: true,
  format: "iife",
  target: ["chrome110", "safari16"],
  legalComments: "none",
  minify: true,
  logLevel: "info",
};

/** A WOFF 1 font as the TrueType file it compresses (each table inflated, offsets redone), for
 * the engine's label drawing, which reads TrueType: IBM Plex Sans, which the app shows already. */
function woffToTtf(woff) {
  const r = (o) => woff.readUInt32BE(o);
  const flavor = r(4), numTables = woff.readUInt16BE(12);
  const tables = [];
  for (let i = 0; i < numTables; i++) {
    const o = 44 + i * 20;
    const [tag, offset, compLength, origLength, checksum] = [woff.subarray(o, o + 4), r(o + 4), r(o + 8), r(o + 12), r(o + 16)];
    const raw = woff.subarray(offset, offset + compLength);
    const data = compLength < origLength ? inflateSync(raw) : raw;
    tables.push({ tag, data, checksum });
  }
  let entrySelector = 0;
  while (1 << (entrySelector + 1) <= numTables) entrySelector++;
  const searchRange = (1 << entrySelector) * 16;
  const head = Buffer.alloc(12 + numTables * 16);
  head.writeUInt32BE(flavor, 0);
  head.writeUInt16BE(numTables, 4);
  head.writeUInt16BE(searchRange, 6);
  head.writeUInt16BE(entrySelector, 8);
  head.writeUInt16BE(numTables * 16 - searchRange, 10);
  const parts = [head];
  let at = head.length;
  tables.forEach((t, i) => {
    const o = 12 + i * 16;
    t.tag.copy(head, o);
    head.writeUInt32BE(t.checksum, o + 4);
    head.writeUInt32BE(at, o + 8);
    head.writeUInt32BE(t.data.length, o + 12);
    const padded = Buffer.alloc((t.data.length + 3) & ~3);
    t.data.copy(padded);
    parts.push(padded);
    at += padded.length;
  });
  return Buffer.concat(parts);
}

async function buildWeb() {
  if (!webWasm) throw new Error(`The web page template needs the engine, which isn't built: ${wasmPlaces.join(", ")}`);
  mkdirSync("dist/web", { recursive: true });
  await esbuild.build(page);
  await esbuild.build(worker);
  // The page carries these inside <script> elements (crates/logos-export checks the same).
  for (const f of ["page.js", "worker.js"]) {
    const js = readFileSync(`dist/web/${f}`, "utf8").toLowerCase();
    const at = js.indexOf("<!--");
    if (js.includes("</script") || (at >= 0 && js.indexOf("<script", at) >= 0)) {
      throw new Error(`dist/web/${f} holds "</script", or "<!--" and then "<script", which would break the page's script`);
    }
  }
  writeFileSync("dist/web/logos_web.wasm.gz", gzipSync(readFileSync(webWasm), { level: 9 }));
  writeFileSync("dist/web/label-font.ttf",
    woffToTtf(readFileSync("node_modules/@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-400-normal.woff")));
}

if (process.argv.includes("--web")) {
  await buildWeb();
  process.exit(0);
}

if (watch) {
  const ctx = await esbuild.context(options);
  await ctx.watch();
  const phone = await esbuild.context(mobile);
  await phone.watch();
} else {
  await esbuild.build(options);
  await esbuild.build(mobile);
  if (webWasm) await buildWeb();
  else console.warn(`\nWARNING: no web page template, so File > Export as web page won't work in this build, and no release package can be made from it.\nThe engine isn't built: ${wasmPlaces.join(", ")}\nBuild it first: cargo build --release -p logos-web --target wasm32-unknown-unknown\n`);
}
