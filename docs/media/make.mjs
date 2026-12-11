// Makes the README's pictures from the current code: `node docs/media/make.mjs [names...]`.
//
// For each shot in `shots.json` it starts a release build of the app (`target/release/
// logos-app.exe`, or `--exe PATH`) on a copy of the shot's model, with its own WebView2 data
// folder, settings, configuration folder and secrets file, so the run never reads or changes
// the user's own. It drives the page over the DevTools protocol, saves stills with
// `Page.captureScreenshot`, and records loops with `Page.startScreencast`, which ffmpeg turns
// into GIFs. The assistant's replies come from a stand-in Ollama server on 127.0.0.1 that this
// script runs, so no provider is called. Names given on the command line make only those shots.
//
// Needs Node 22 or later and ffmpeg on PATH. A shot whose settings choose the NetLogo engine
// (the Flowchart's) also needs NetLogo 7.0.4 and the bridge jar; the others run natively.
//
// A shot with `harness` instead of `model` needs no app build: it opens the whole window on the
// browser harness (`app/dev/app-harness`, a stand-in host that runs no model) in headless Edge
// or Chrome (`--browser PATH`), at the harness's URL with the query given, e.g.
// `"harness": "?style=modern&theme=dark&welcome"`. Use it for screens that need no running
// model: the Welcome page, a walkthrough card, the looks.

import { spawn, spawnSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { homedir, tmpdir, userInfo } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const args = process.argv.slice(2);
const flag = (name) => {
  const i = args.indexOf(name);
  if (i < 0) return undefined;
  const v = args[i + 1];
  args.splice(i, 2);
  return v;
};
const exe = resolve(flag("--exe") ?? join(root, "target", "release", "logos-app.exe"));
// The app shows the model's folder in places (a run's results folder), so the work folders
// live where a path names no user: Windows' shared Public folder, unless `--work` says else.
const workRoot = resolve(flag("--work") ?? join(process.env.PUBLIC ?? tmpdir(), "logos-media"));
// A work folder under the home folder, or one whose path has the user's name in it, would show
// that name in the pictures: refuse it.
{
  const lower = workRoot.toLowerCase();
  const user = (() => { try { return userInfo().username; } catch { return ""; } })();
  const named = [user, process.env.USERNAME, process.env.USER].filter((n) => n && n.length >= 3);
  if (lower.startsWith(homedir().toLowerCase()) || named.some((n) => lower.includes(n.toLowerCase()))) {
    console.error(`the work folder ${workRoot} names the user, and the pictures would show it; pass --work with a neutral folder (C:\\logos-media, say)`);
    process.exit(2);
  }
}
const browser = flag("--browser") ?? [
  join(process.env["ProgramFiles(x86)"] ?? "", "Microsoft", "Edge", "Application", "msedge.exe"),
  join(process.env.ProgramFiles ?? "", "Google", "Chrome", "Application", "chrome.exe"),
].find((p) => { try { return statSync(p).isFile(); } catch { return false; } });
const keep = args.includes("--keep") ? (args.splice(args.indexOf("--keep"), 1), true) : false;
const list = JSON.parse(readFileSync(join(here, "shots.json"), "utf8"));
const wanted = args.length ? new Set(args) : null;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

// ---- The stand-in assistant ------------------------------------------------------------

/** An Ollama `/api/chat` server that gives the shot's replies in turn, streamed in pieces. */
function standIn() {
  let replies = [];
  const server = createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", async () => {
      if (req.url === "/api/show") {
        res.writeHead(200, { "content-type": "application/json" });
        res.end(JSON.stringify({ capabilities: ["completion", "tools"] }));
        return;
      }
      if (req.url === "/api/tags") {
        res.writeHead(200, { "content-type": "application/json" });
        res.end(JSON.stringify({ models: [{ name: "stand-in" }] }));
        return;
      }
      if (req.url !== "/api/chat") {
        res.writeHead(404);
        res.end();
        return;
      }
      const reply = replies.shift() ?? { text: "(no more replies in the shot list)" };
      res.writeHead(200, { "content-type": "application/x-ndjson" });
      const line = (o) => res.write(JSON.stringify({ model: "stand-in", ...o }) + "\n");
      for (const piece of (reply.text ?? "").match(/\S+\s*/g) ?? []) {
        line({ message: { role: "assistant", content: piece }, done: false });
        await sleep(reply.wordMs ?? 40);
      }
      const calls = (reply.toolCalls ?? []).map((c) => ({ function: { name: c.name, arguments: c.arguments } }));
      line({ message: { role: "assistant", content: "", tool_calls: calls }, done: false });
      line({ message: { role: "assistant", content: "" }, done: true, done_reason: "stop" });
      res.end();
    });
  });
  return new Promise((ok) =>
    server.listen(0, "127.0.0.1", () =>
      ok({ port: server.address().port, set: (r) => (replies = [...r]), close: () => server.close() }),
    ),
  );
}

// ---- DevTools ----------------------------------------------------------------------------

async function connect(port) {
  let page;
  // A debug build can take a minute or more to show its page.
  for (let i = 0; i < 900 && !page; i++) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      page = targets.find((t) => t.type === "page" && !t.url.startsWith("devtools:"));
    } catch {}
    if (!page) await sleep(200);
  }
  if (!page) throw new Error("the app's page never appeared on the DevTools port");
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, fail) => {
    ws.onopen = ok;
    ws.onerror = fail;
  });
  let id = 0;
  const pending = new Map();
  const listeners = new Map();
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.id && pending.has(m.id)) {
      pending.get(m.id)(m);
      pending.delete(m.id);
    } else if (m.method && listeners.has(m.method)) {
      for (const f of listeners.get(m.method)) f(m.params);
    }
  };
  const call = (method, params = {}) =>
    new Promise((ok, fail) => {
      const n = ++id;
      pending.set(n, (m) => (m.error ? fail(new Error(`${method}: ${m.error.message}`)) : ok(m.result)));
      ws.send(JSON.stringify({ id: n, method, params }));
    });
  const on = (method, f) => listeners.set(method, [...(listeners.get(method) ?? []), f]);
  const off = (method) => listeners.delete(method);
  /** Evaluates `expr` in the page; a rejected promise or exception becomes an error here. */
  const evaluate = async (expr) => {
    const wrapped = `(async () => { try { return { ok: await (async () => (${expr}))() }; } catch (e) { return { err: String(e && e.stack || e) }; } })()`;
    const r = await call("Runtime.evaluate", { expression: wrapped, awaitPromise: true, returnByValue: true });
    const v = r.result?.value;
    if (!v) throw new Error("evaluate: " + JSON.stringify(r.exceptionDetails ?? r));
    if ("err" in v) throw new Error("in the page: " + v.err);
    return v.ok;
  };
  return { call, on, off, evaluate, close: () => ws.close() };
}

// Helpers installed in the page: find an element by CSS selector, or by its text with
// `text=...` (the smallest visible element whose text is exactly that, then one containing it).
const PAGE_HELPERS = `
window.__media = {
  find(sel) {
    const bar = sel.indexOf("|");
    if (bar > 0) {
      const want = sel.slice(bar + 1).trim();
      return [...document.querySelectorAll(sel.slice(0, bar))]
        .find((e) => e.offsetParent !== null && (e.innerText || "").trim() === want) ?? null;
    }
    if (!sel.startsWith("text=")) return document.querySelector(sel);
    const want = sel.slice(5).trim();
    const all = [...document.querySelectorAll("body *")].filter((e) => e.offsetParent !== null || e.tagName === "BODY");
    const exact = all.filter((e) => (e.innerText || e.value || "").trim() === want);
    const pool = exact.length ? exact : all.filter((e) => (e.innerText || "").includes(want));
    pool.sort((a, b) => (a.innerText || "").length - (b.innerText || "").length);
    return pool.find((e) => e.closest("button,[role=button],a,[role=tab],li,label,summary")) ?? pool[0] ?? null;
  },
  rect(sel) {
    const e = this.find(sel);
    if (!e) return null;
    const r = e.getBoundingClientRect();
    return { x: r.x, y: r.y, width: r.width, height: r.height };
  },
};
true`;

/** Waits until `sel` is there and, with `text`, until its text matches that regular expression. */
async function waitFor(page, sel, ms = 30000, text = null) {
  const end = Date.now() + ms;
  const test = text
    ? `new RegExp(${JSON.stringify(text)}).test(window.__media.find(${JSON.stringify(sel)})?.innerText ?? "")`
    : `!!window.__media.find(${JSON.stringify(sel)})`;
  while (Date.now() < end) {
    if (await page.evaluate(test)) return;
    await sleep(250);
  }
  throw new Error(`waited ${ms} ms for ${sel}${text ? ` to show /${text}/` : ""}`);
}

async function center(page, sel) {
  await waitFor(page, sel);
  const r = await page.evaluate(`(() => { const e = window.__media.find(${JSON.stringify(sel)}); e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  return r;
}

async function mouse(page, type, x, y, extra = {}) {
  await page.call("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1, ...extra });
}

const KEYS = {
  Enter: { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" },
  Escape: { key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 },
  Tab: { key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 },
  ArrowDown: { key: "ArrowDown", code: "ArrowDown", windowsVirtualKeyCode: 40 },
  ArrowUp: { key: "ArrowUp", code: "ArrowUp", windowsVirtualKeyCode: 38 },
  F5: { key: "F5", code: "F5", windowsVirtualKeyCode: 116 },
};

/** Presses a key such as "Enter" or "Control+Shift+P". */
async function press(page, combo) {
  const parts = combo.split("+");
  const name = parts.pop();
  const mods = { Alt: 1, Control: 2, Meta: 4, Shift: 8 };
  const modifiers = parts.reduce((m, p) => m | (mods[p] ?? 0), 0);
  const k = KEYS[name] ?? {
    key: name.length === 1 ? (modifiers & 8 ? name.toUpperCase() : name.toLowerCase()) : name,
    code: name.length === 1 ? `Key${name.toUpperCase()}` : name,
    windowsVirtualKeyCode: name.toUpperCase().charCodeAt(0),
  };
  const text = modifiers & ~8 ? undefined : k.text;
  await page.call("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", modifiers, ...k, text });
  await page.call("Input.dispatchKeyEvent", { type: "keyUp", modifiers, ...k });
}

// ---- Pictures ----------------------------------------------------------------------------

async function clipOf(page, crop) {
  if (!crop) return null;
  if (typeof crop === "object" && !Array.isArray(crop)) return crop;
  const sels = Array.isArray(crop) ? crop : [crop];
  const rects = [];
  for (const s of sels) {
    const r = await page.evaluate(`window.__media.rect(${JSON.stringify(s)})`);
    if (!r) throw new Error(`nothing to crop to: ${s}`);
    rects.push(r);
  }
  // Several elements get a margin around them, as a window would; one element is cropped tight.
  const pad = sels.length > 1 ? 8 : 0;
  const x = Math.max(0, Math.min(...rects.map((r) => r.x)) - pad);
  const y = Math.max(0, Math.min(...rects.map((r) => r.y)) - pad);
  const right = Math.max(...rects.map((r) => r.x + r.width)) + pad;
  const bottom = Math.max(...rects.map((r) => r.y + r.height)) + pad;
  return { x: Math.floor(x), y: Math.floor(y), width: Math.ceil(right - x), height: Math.ceil(bottom - y) };
}

async function still(page, step, out) {
  const clip = await clipOf(page, step.crop);
  const r = await page.call("Page.captureScreenshot", {
    format: "png",
    captureBeyondViewport: false,
    ...(clip ? { clip: { ...clip, scale: 1 } } : {}),
  });
  const raw = join(out.work, `${step.still}.raw.png`);
  const dest = join(out.dir, step.still);
  // A still can go in a subfolder.
  mkdirSync(dirname(raw), { recursive: true });
  mkdirSync(dirname(dest), { recursive: true });
  writeFileSync(raw, Buffer.from(r.data, "base64"));
  const width = step.width ? `scale=${step.width}:-1:flags=lanczos` : "null";
  ffmpeg(["-i", raw, "-vf", width, "-update", "1", "-frames:v", "1", dest]);
  report(dest);
}

/** Records the screen while `during` runs (or for `seconds`), then writes a GIF loop. */
async function record(page, step, out, run) {
  const clip = await clipOf(page, step.crop);
  const frames = [];
  let stop = false;
  let polling = null;
  if (step.poll) {
    // Screenshots at a steady rate. The screencast sends a frame only when the compositor
    // makes one, and a page that changes only its SVG's classes (the Flowchart while it is
    // watched) may wait seconds between them; a screenshot always draws the page as it is.
    polling = (async () => {
      while (!stop) {
        const t = Date.now();
        const r = await page.call("Page.captureScreenshot", { format: "png" });
        frames.push({ data: r.data, t: t / 1000 });
        await sleep(Math.max(0, 1000 / (step.fps ?? 8) - (Date.now() - t)));
      }
    })();
  } else {
    page.on("Page.screencastFrame", (p) => {
      frames.push({ data: p.data, t: p.metadata.timestamp });
      page.call("Page.screencastFrameAck", { sessionId: p.sessionId }).catch(() => {});
    });
    await page.call("Page.startScreencast", { format: "png", everyNthFrame: 1 });
  }
  const start = Date.now();
  if (step.during) await run(step.during);
  const left = (step.seconds ?? 0) * 1000 - (Date.now() - start);
  if (left > 0) await sleep(left);
  stop = true;
  if (polling) await polling;
  else {
    await page.call("Page.stopScreencast");
    page.off("Page.screencastFrame");
  }
  if (frames.length < 2) throw new Error(`${step.record}: only ${frames.length} frames`);
  const dir = join(out.work, step.record + ".frames");
  mkdirSync(dir, { recursive: true });
  // The screencast sends a frame only when the page changes; each frame lasts until the next.
  const lines = [];
  frames.forEach((f, i) => {
    const file = join(dir, `${String(i).padStart(5, "0")}.png`);
    writeFileSync(file, Buffer.from(f.data, "base64"));
    const next = frames[i + 1]?.t ?? f.t + (step.holdLast ?? 1.5);
    lines.push(`file '${file.replaceAll("\\", "/")}'`, `duration ${Math.max(0.02, next - f.t).toFixed(3)}`);
  });
  lines.push(lines[lines.length - 2]);
  writeFileSync(join(dir, "list.txt"), lines.join("\n"));
  const fps = step.fps ?? 12;
  const filters = [];
  if (clip) {
    // Frames come at the screen's scale (150% on a laptop), not the page's: the crop, measured
    // in the page, is scaled to the frame. A PNG's width is the big-endian number at byte 16.
    const s = Buffer.from(frames[0].data, "base64").readUInt32BE(16) / out.width;
    const c = Object.fromEntries(Object.entries(clip).map(([k, v]) => [k, Math.round(v * s)]));
    filters.push(`crop=${c.width}:${c.height}:${c.x}:${c.y}`);
  }
  filters.push(`fps=${fps}`);
  if (step.width) filters.push(`scale=${step.width}:-1:flags=lanczos`);
  const colors = step.colors ?? 128;
  const graph = `${filters.join(",")},split[a][b];[a]palettegen=max_colors=${colors}:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle`;
  const dest = join(out.dir, step.record);
  ffmpeg(["-f", "concat", "-safe", "0", "-i", join(dir, "list.txt"), "-filter_complex", graph, "-loop", "0", dest]);
  report(dest);
}

function ffmpeg(a) {
  const r = spawnSync("ffmpeg", ["-y", "-loglevel", "error", ...a], { encoding: "utf8" });
  if (r.status !== 0) throw new Error("ffmpeg failed: " + r.stderr);
}

const made = [];
// Work folders of the shots that worked, removed at the end.
const done = [];
function report(file) {
  const kb = Math.round(statSync(file).size / 1024);
  made.push(`${file.slice(root.length + 1)} (${kb} KB)`);
  console.log(`  wrote ${file.slice(root.length + 1)}, ${kb} KB${kb > 2048 ? "  <-- over 2 MB" : ""}`);
}

// ---- One shot ----------------------------------------------------------------------------

async function shoot(shot, assistant) {
  console.log(`${shot.name}:`);
  // A fixed name, so a path the app shows reads the same each time the pictures are made.
  const work = join(workRoot, shot.name);
  // WebView2's processes from an earlier run can hold the folder for up to a minute.
  for (let i = 0; ; i++) {
    try {
      rmSync(work, { recursive: true, force: true });
      break;
    } catch (e) {
      if (i < 30) {
        await sleep(2000);
        continue;
      }
      console.error(`  can't empty ${work} (${e.code}): is an app from an earlier run still open?`);
      process.exitCode = 1;
      return;
    }
  }
  mkdirSync(work, { recursive: true });
  const vp = { ...(list.viewport ?? {}), ...(shot.viewport ?? {}) };
  const out = { dir: here, work, width: vp.width ?? 1440 };
  if (shot.harness) return shootHarness(shot, work, vp, out);
  // The model is a copy, so nothing the shot does reaches the repository's file: the whole
  // folder when the model reads files beside it (`withFolder`), else the model alone.
  const modelDir = join(work, shot.folderName ?? "model");
  if (shot.model.withFolder) cpSync(join(root, shot.model.folder), modelDir, { recursive: true });
  else {
    mkdirSync(modelDir, { recursive: true });
    cpSync(join(root, shot.model.folder, shot.model.file), join(modelDir, shot.model.file));
  }
  // Files the shot adds beside the model (a notebook, say), from the repository.
  for (const f of shot.files ?? []) {
    mkdirSync(dirname(join(modelDir, f.to)), { recursive: true });
    cpSync(join(root, f.from), join(modelDir, f.to));
  }
  const modelFile = join(modelDir, shot.model.file);
  const appData = join(work, "app-data");
  const config = join(work, "config");
  mkdirSync(appData, { recursive: true });
  // A shot of the map needs the map package and a basemap. They are installed from the web, so
  // the script takes copies of an installation: set LOGOS_MEDIA_MAP_PACKS to a folder holding
  // `landscape-maplibre` and `landscape-basemaps` (an app data folder where the map is installed).
  if (shot.mapPacks) {
    const packs = process.env.LOGOS_MEDIA_MAP_PACKS;
    if (!packs) throw new Error(`${shot.name}: set LOGOS_MEDIA_MAP_PACKS to a folder with landscape-maplibre and landscape-basemaps`);
    for (const d of ["landscape-maplibre", "landscape-basemaps"]) cpSync(join(packs, d), join(appData, d), { recursive: true });
  }
  mkdirSync(config, { recursive: true });
  const settings = {
    walkthrough: 1,
    theme: "light",
    engine: "native",
    aiFeatures: true,
    gabmFeatures: true,
    providers: [{ kind: "ollama", model: "stand-in", endpoint: `http://127.0.0.1:${assistant.port}` }],
    ...(list.settings ?? {}),
    ...(shot.settings ?? {}),
  };
  writeFileSync(join(appData, "settings.json"), JSON.stringify(settings, null, 2));
  assistant.set(shot.assistant ?? []);

  // A random port in 9300 to 9399, so parallel runs rarely collide.
  const port = 9300 + Math.floor(Math.random() * 100);
  const env = { ...process.env };
  for (const k of Object.keys(env)) if (/_API_KEY$|^MICROSOFT_FOUNDRY_KEY$/i.test(k)) delete env[k];
  Object.assign(env, {
    WEBVIEW2_USER_DATA_FOLDER: join(work, "webview2"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    LOGOS_APP_DATA_DIR: appData,
    LOGOS_CONFIG_DIR: config,
    LOGOS_SECRETS_STORE: "file",
    LOGOS_SECRETS_FILE: join(config, "secrets.bin"),
    LOGOS_SECRETS_PASSPHRASE: "readme-media",
    LOGOS_HUBNET_ADDRESS: "127.0.0.1",
    ...(shot.env ?? {}),
  });
  const app = spawn(exe, [modelFile], { env, stdio: ["ignore", "pipe", "pipe"] });
  await drive(shot, app, port, vp, out, work, () => closeApp(app));
}

/** The harness, built once per run and served from the work folder on a free port. */
let harnessUrl = null;
async function harness() {
  if (harnessUrl) return harnessUrl;
  const dir = join(workRoot, "harness-build");
  const r = spawnSync(process.execPath, ["dev/app-harness/build.mjs", dir], { cwd: join(root, "app"), encoding: "utf8" });
  if (r.status !== 0) throw new Error("building the harness failed: " + r.stderr);
  const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".woff": "font/woff", ".svg": "image/svg+xml", ".json": "application/json" };
  const server = createServer((req, res) => {
    const path = decodeURIComponent((req.url ?? "/").split("?")[0]);
    const file = resolve(dir, "." + (path === "/" ? "/index.html" : path));
    if (!file.startsWith(dir)) return res.writeHead(403).end();
    try {
      const body = readFileSync(file);
      const ext = file.slice(file.lastIndexOf("."));
      res.writeHead(200, { "content-type": types[ext] ?? "application/octet-stream" }).end(body);
    } catch {
      res.writeHead(404).end();
    }
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  server.unref();
  harnessUrl = `http://127.0.0.1:${server.address().port}/`;
  return harnessUrl;
}

async function shootHarness(shot, work, vp, out) {
  if (!browser) {
    console.error("  no Edge or Chrome found; pass --browser PATH");
    process.exitCode = 1;
    return;
  }
  const url = (await harness()) + shot.harness;
  const port = 9800 + Math.floor(Math.random() * 500);
  const app = spawn(browser, [
    "--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${join(work, "browser")}`,
    "--no-first-run", "--no-default-browser-check", "--hide-scrollbars", "--force-color-profile=srgb",
    `--window-size=${vp.width ?? 1440},${vp.height ?? 900}`, "about:blank",
  ], { stdio: ["ignore", "pipe", "pipe"] });
  await drive(shot, app, port, vp, out, work, async () => {
    app.kill();
    for (let i = 0; i < 50 && app.exitCode === null; i++) await sleep(100);
  }, url);
}

async function drive(shot, app, port, vp, out, work, close, url = null) {
  let log = "";
  app.stdout.on("data", (d) => (log += d));
  app.stderr.on("data", (d) => (log += d));
  let page;
  try {
    page = await connect(port);
    await page.call("Emulation.setDeviceMetricsOverride", {
      width: vp.width ?? 1440,
      height: vp.height ?? 900,
      deviceScaleFactor: vp.scale ?? 1,
      mobile: false,
    });
    await page.call("Page.enable");
    if (url) {
      // The harness: load it only now, so it lays out at the viewport set above.
      await page.call("Page.navigate", { url });
      await sleep(500);
    }
    await page.evaluate(`new Promise((ok) => document.readyState === "complete" ? ok() : addEventListener("load", ok))`);
    // The window may load its page again after the first one appears; the helpers go into
    // every document it loads.
    await page.call("Page.addScriptToEvaluateOnNewDocument", { source: PAGE_HELPERS });
    await page.call("Runtime.evaluate", { expression: PAGE_HELPERS });
    const run = async (steps) => {
      for (const step of steps) {
        try {
          await doStep(page, { timeout: step.optional ? 3000 : undefined, ...step }, out, run);
        } catch (e) {
          // An optional step (a prompt that shows only sometimes) may find nothing to do.
          if (!step.optional) throw e;
        }
      }
    };
    await run(shot.steps);
  } catch (e) {
    console.error(`  failed: ${e.message}`);
    if (page) {
      try {
        const r = await page.call("Page.captureScreenshot", { format: "png" });
        writeFileSync(join(work, "failure.png"), Buffer.from(r.data, "base64"));
        console.error(`  the page at the failure: ${join(work, "failure.png")}`);
      } catch {}
    }
    if (log.trim()) console.error("  app output:\n" + log.trim().split("\n").slice(-20).join("\n"));
    process.exitCode = 1;
  } finally {
    page?.close();
    await close();
    if (keep || process.exitCode) console.log(`  kept ${work}`);
    else done.push(work);
  }
}

async function doStep(page, step, out, run) {
  if (step.wait !== undefined) await sleep(step.wait);
  else if (step.waitFor) await waitFor(page, step.waitFor, step.timeout, step.text);
  else if (step.set) {
    // An input's value, as typing would set it (Preact listens for input and change).
    await waitFor(page, step.set);
    await page.evaluate(`(() => {
      const e = window.__media.find(${JSON.stringify(step.set)});
      Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), "value").set.call(e, ${JSON.stringify(String(step.value))});
      e.dispatchEvent(new Event("input", { bubbles: true }));
      e.dispatchEvent(new Event("change", { bubbles: true }));
    })()`);
  }
  else if (step.click) {
    const p = await center(page, step.click);
    await mouse(page, "mouseMoved", p.x, p.y);
    await mouse(page, "mousePressed", p.x, p.y, { clickCount: step.double ? 2 : 1 });
    await mouse(page, "mouseReleased", p.x, p.y, { clickCount: step.double ? 2 : 1 });
  } else if (step.press) {
    // A click from the page itself: mouse events sent while screenshots are being taken can
    // lose the press.
    await waitFor(page, step.press, step.timeout);
    await page.evaluate(`window.__media.find(${JSON.stringify(step.press)}).click()`);
  } else if (step.hover) {
    const p = await center(page, step.hover);
    await mouse(page, "mouseMoved", p.x, p.y, { button: "none" });
  } else if (step.drag) {
    const a = await center(page, step.drag.from);
    const [dx, dy] = step.drag.by;
    await mouse(page, "mouseMoved", a.x, a.y);
    await mouse(page, "mousePressed", a.x, a.y);
    for (let i = 1; i <= 15; i++) {
      await mouse(page, "mouseMoved", a.x + (dx * i) / 15, a.y + (dy * i) / 15);
      await sleep(30);
    }
    await mouse(page, "mouseReleased", a.x + dx, a.y + dy);
  } else if (step.key) await press(page, step.key);
  else if (step.type !== undefined) {
    for (const ch of step.type) {
      await page.call("Input.insertText", { text: ch });
      await sleep(step.typeMs ?? 25);
    }
  } else if (step.palette) {
    await press(page, "Control+Shift+P");
    await sleep(300);
    await page.call("Input.insertText", { text: step.palette });
    await sleep(300);
    await press(page, "Enter");
    await sleep(step.after ?? 600);
  } else if (step.eval) await page.evaluate(step.eval);
  else if (step.still) await still(page, step, out);
  else if (step.record) await record(page, step, out, run);
  else throw new Error("unknown step " + JSON.stringify(step));
}

/** Closes the window as a user would; a process that won't go is reported, not killed. */
async function closeApp(app) {
  if (app.exitCode !== null) return;
  spawnSync("powershell", ["-NoProfile", "-Command", `(Get-Process -Id ${app.pid}).CloseMainWindow() | Out-Null`]);
  for (let i = 0; i < 75 && app.exitCode === null; i++) await sleep(200);
  if (app.exitCode === null) console.error(`  the app (process ${app.pid}) is still running; close its window`);
}

// ---- Main ----------------------------------------------------------------------------------

try {
  if (list.shots.some((s) => !s.harness && (!wanted || wanted.has(s.name)))) statSync(exe);
} catch {
  console.error(`No app at ${exe}. Build it first: npm run build in app/, then cargo build --release -p logos-app.`);
  process.exit(2);
}
const assistant = await standIn();
for (const shot of list.shots) {
  if (wanted && !wanted.has(shot.name)) continue;
  await shoot(shot, assistant);
}
assistant.close();
// WebView2's helper processes hold a work folder for a while after its window closes, so the
// folders go at the end.
for (const work of done) {
  for (let i = 0; ; i++) {
    try {
      rmSync(work, { recursive: true, force: true });
      break;
    } catch (e) {
      if (i < 30) await sleep(2000);
      else {
        console.log(`couldn't remove ${work} (${e.code}); remove it later`);
        break;
      }
    }
  }
}
console.log(made.length ? `Made ${made.length}: ${made.join(", ")}` : "Made nothing.");
