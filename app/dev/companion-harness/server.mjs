// A stand-in for the mobile companion's listener (crates/logos-app/src/companion.rs), for
// looking at the phone app (src/mobile) in a browser at phone size without Logos, a phone or a
// certificate. It serves dist/mobile over plain HTTP on localhost, with one made-up model whose
// forever button ticks, monitors, plot and view move while it runs, with a wind overlay over the
// view while the wind chooser isn't "none". Its view frames are PNG rather than JPEG (Node has no
// JPEG encoder); the phone decodes either. Its assistant chat answers each message with a made-up
// reply streamed word by word, a tool card, and an approval card for an edit. Its Code is Fire's
// with a made-up problem, and its Flowchart is Fire's (fire.diagram.json, read from the code by
// logos_project::flow::diagram), whose steps and values move while the flow is watched; with
// HARNESS_CHART=fishery it is the Fishery example's concept chart with two chart edits waiting.
// The other of the two is the model's second chart, "Second chart", for the chart picker.
// Blocks moved on the phone stay moved until it stops.
// Nothing here is the real security: any token it gave out works, and the level is set on the
// command line.
//
//   npm run build
//   node dev/companion-harness/server.mjs [view|run|edit] [port]
//
// Then open http://localhost:47816/ (paired already), or /#<64 hex digits> for the pairing form.

import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { crc32, deflateSync } from "node:zlib";
import { randomBytes } from "node:crypto";

const level = process.argv[2] ?? "run";
const port = Number(process.argv[3] ?? 47816);
const dist = new URL("../../dist/mobile/", import.meta.url);
const tokens = new Set(["harness"]);

const widget = (index, x, y, data, display = null) => ({
  index, element: data.kind, x, y, width: 150, height: 40, oldSize: false, display, data, problems: [],
});
const model = {
  id: 1, name: "Fire.nlogox", info: readInfo(), running: false, button: null, ticks: 0, dirty: false, speed: 100,
  widgets: [
    widget(0, 5, 5, { kind: "button", source: "setup", forever: false, agentKind: "Observer", disableUntilTicks: false }),
    widget(1, 110, 5, { kind: "button", source: "go", forever: true, agentKind: "Observer", disableUntilTicks: true }),
    widget(2, 5, 50, { kind: "slider", variable: "density", min: "0", max: "99", step: "1", value: 57, units: "%", vertical: false }),
    widget(3, 5, 95, { kind: "switch", variable: "show-embers?", on: true }),
    widget(4, 5, 140, { kind: "chooser", variable: "wind", choices: [
      { kind: "string", code: "\"none\"", label: "none" }, { kind: "string", code: "\"east\"", label: "east" },
      { kind: "string", code: "\"north\"", label: "north" }], current: 0 }),
    widget(5, 5, 185, { kind: "input", variable: "run-label", inputType: "string", value: "trial A", multiline: false }),
    widget(6, 5, 230, { kind: "monitor", source: "(burned-trees / initial-trees) * 100", precision: 1, fontSize: 11, units: "%" }, "percent burned"),
    widget(7, 160, 230, { kind: "monitor", source: "count fires", precision: 0, fontSize: 11 }, "fires"),
    widget(8, 5, 280, { kind: "plot", xAxis: "ticks", yAxis: "trees", xMin: 0, xMax: 100, yMin: 0, yMax: 100,
      autoPlotX: true, autoPlotY: true, legend: true, setup: "", update: "", pens: [] }, "Trees burned"),
    widget(9, 5, 480, { kind: "output", fontSize: 11 }),
    widget(10, 5, 560, { kind: "note", text: "Press setup, then go. Density is the share of patches with trees.", fontSize: 11, markdown: false }),
    widget(11, 320, 0, { kind: "view", minPxcor: 0, maxPxcor: 59, minPycor: 0, maxPycor: 59, patchSize: 4, wrapX: false,
      wrapY: false, fontSize: 10, updateMode: 1, showTickCounter: true, frameRate: 30 }),
  ],
};
// The view: a forest of 60 by 60 patches, 0 empty, 1 tree, 2 burning, 3 burned.
const SIDE = 60, SCALE = 4;
let forest = new Uint8Array(SIDE * SIDE);
let frameCount = 0;
function plant() {
  const density = model.widgets.find((w) => w.data.kind === "slider").data.value;
  forest = forest.map(() => (Math.random() * 100 < density ? 1 : 0));
  for (let y = 0; y < SIDE; y++) if (forest[y * SIDE]) forest[y * SIDE] = 2;
}
function spread() {
  const next = forest.slice();
  for (let i = 0; i < forest.length; i++) {
    if (forest[i] !== 2) continue;
    next[i] = 3;
    const x = i % SIDE, y = (i / SIDE) | 0;
    for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
      const nx = x + dx, ny = y + dy;
      if (nx >= 0 && ny >= 0 && nx < SIDE && ny < SIDE && forest[ny * SIDE + nx] === 1) next[ny * SIDE + nx] = 2;
    }
  }
  forest = next;
}
const COLORS = [[0, 0, 0], [89, 176, 60], [215, 50, 41], [70, 40, 30]];
function png() {
  const w = SIDE * SCALE, rows = [];
  for (let y = SIDE * SCALE - 1; y >= 0; y--) {
    const row = Buffer.alloc(1 + w * 3);
    for (let x = 0; x < w; x++) row.set(COLORS[forest[((y / SCALE) | 0) * SIDE + ((x / SCALE) | 0)]], 1 + x * 3);
    rows.push(row);
  }
  const chunk = (type, data) => {
    const head = Buffer.alloc(8); head.writeUInt32BE(data.length); head.write(type, 4, "latin1");
    const tail = Buffer.alloc(4); tail.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])));
    return Buffer.concat([head, data, tail]);
  };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w); ihdr.writeUInt32BE(w, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(Buffer.concat(rows))), chunk("IEND", Buffer.alloc(0))]);
}
/** A rendered frame as companion.rs's `view_message` sends it. */
function viewMessage() {
  const picture = png(), head = Buffer.alloc(28);
  head.writeUInt32LE(24 + picture.length); head[4] = 1; head.writeDoubleLE(model.ticks, 12);
  head.writeUInt32LE(SIDE * SCALE, 20); head.writeUInt32LE(SIDE * SCALE, 24);
  return Buffer.concat([head, picture]);
}
/** The wind as an overlay sample (`overlay::encode`, kind 3), with its length in front. */
function overlayMessage() {
  const wind = model.widgets.find((w) => w.data.kind === "chooser").data;
  const dir = ["none", "east", "north"][wind.current];
  let desc = Buffer.from(JSON.stringify({ overlays: [{ name: "wind", kind: "vector",
    options: { color: "white", show: "wind != \"none\"" }, error: null, shown: dir !== "none" }], problems: [] }));
  desc = Buffer.concat([desc, Buffer.alloc((4 - (desc.length % 4)) % 4, 32)]);
  const n = SIDE * SIDE, head = Buffer.alloc(56), u = Buffer.alloc(n * 4), v = Buffer.alloc(n * 4);
  head[0] = 3; head.writeBigUInt64LE(BigInt(frameCount), 8); head.writeDoubleLE(model.ticks, 16);
  head.writeInt32LE(0, 32); head.writeInt32LE(SIDE - 1, 36); head.writeInt32LE(0, 40); head.writeInt32LE(SIDE - 1, 44);
  head.writeUInt32LE(desc.length, 48); head.writeUInt32LE(2, 52);
  for (let i = 0; i < n; i++) {
    const y = SIDE - 1 - ((i / SIDE) | 0), wobble = Math.sin((y + model.ticks) / 6);
    u.writeFloatLE(dir === "east" ? 1 + wobble * 0.3 : wobble * 0.3, i * 4);
    v.writeFloatLE(dir === "north" ? 1 + wobble * 0.3 : wobble * 0.2, i * 4);
  }
  const body = Buffer.concat([head, desc, u, v]), len = Buffer.alloc(4);
  len.writeUInt32LE(body.length);
  return Buffer.concat([len, body]);
}
plant();

let burned = 0, fires = 0;
const points = { burned: [], fires: [] };
const plot = (full) => ({
  name: "Trees burned", xMin: 0, xMax: Math.max(100, model.ticks), yMin: 0, yMax: 100, legend: true,
  pens: [
    { name: "burned", color: 0xffd73229, mode: 0, interval: 1, hidden: false, inLegend: true, temporary: false,
      reset: full, points: full ? points.burned : points.burned.slice(-1) },
    { name: "fires", color: 0xff2a5bd7, mode: 0, interval: 1, hidden: false, inLegend: true, temporary: false,
      reset: full, points: full ? points.fires : points.fires.slice(-1) },
  ],
});
const monitors = () => [
  { index: 6, text: burned.toFixed(1), error: false },
  { index: 7, text: String(fires), error: false },
];

// The Code view and the Flowchart.
const here = new URL("./", import.meta.url);
const code = readFileSync(new URL("fire.nls", here), "utf8");
const codeLines = code.split("\n");
const warnLine = codeLines.findIndex((l) => l.includes("set burned-trees 0"));
const outline = codeLines.flatMap((l, i) => {
  const m = /^to(-report)?\s+([^\s\[]+)/.exec(l);
  return m ? [{ name: m[2], kind: m[1] ? "reporter" : "procedure", detail: null, group: null, line: i + 1, start: 0, end: 0 }] : [];
}).concat([
  { name: "initial-trees", kind: "globals", detail: null, group: "globals", line: 2, start: 0, end: 0 },
  { name: "burned-trees", kind: "globals", detail: null, group: "globals", line: 3, start: 0, end: 0 },
  { name: "fires", kind: "breed", detail: "fire", group: "breed", line: 6, start: 0, end: 0 },
  { name: "embers", kind: "breed", detail: "ember", group: "breed", line: 7, start: 0, end: 0 },
]);
const language = {
  commands: ["ask", "set", "clear-all", "reset-ticks", "tick", "stop", "set-default-shape", "sprout", "die", "hatch", "if", "ifelse"],
  reporters: ["count", "any?", "not", "patches", "turtles", "with", "of", "neighbors4", "random-float", "min-pxcor", "ticks", "breed"],
  keywords: ["to", "to-report", "end", "globals", "breed", "turtles-own", "patches-own"],
  constants: ["true", "false", "green", "red", "black"],
  variables: ["pcolor", "pxcor", "color", "breed"],
  breedPatterns: [["create-<breeds>", "command", "turtle"]],
};
const chartName = process.env.HARNESS_CHART === "fishery" ? "fishery" : "fire";
const diagram = JSON.parse(readFileSync(new URL(`${chartName}.diagram.json`, here), "utf8"));
const flow = { watching: false, proposals: null, proposed: null };
const otherName = chartName === "fire" ? "fishery" : "fire";
const charts = [
  { name: "Concept", first: true, main: true, diagram },
  { name: "Second chart", first: false, main: false, diagram: JSON.parse(readFileSync(new URL(`${otherName}.diagram.json`, here), "utf8")) },
];
/** The chart a call names, the main one when it names none; undefined for a name not a chart's. */
const chartOf = (name) => (name ? charts.find((c) => c.name === name) : charts[0]);
const noChart = (name) => ({ error: `The model has no chart named "${name}"; its charts are "Concept", "Second chart".` });
if (chartName === "fishery") {
  const market = { id: "concept:13", kind: "process", name: "Fish market", owner: "agent:OBSERVER", state: "planned",
    x: 240, y: 494, width: 180, height: 56, role: "social", description: "Sets the price of fish each year." };
  flow.proposals = { by: "the assistant (\"Add a market\")", items: [
    { id: 1, edit: { op: "add" }, kind: "add", summary: "Add the social process Fish market", blocks: ["concept:13"], edges: [], needs: [] },
    { id: 2, edit: { op: "join" }, kind: "add", summary: "Join Sell the catch to Fish market", blocks: [], edges: [["concept:9", "concept:13"]], needs: [1] },
  ] };
  flow.proposed = { ...diagram, blocks: [...diagram.blocks, market], edges: [...diagram.edges, { from: "concept:9", to: "concept:13", kind: "leadsTo", count: 1 }] };
}
const reporters = chartName === "fire" ? [
  { reporter: "count patches", block: "agent:PATCHES" }, { reporter: "count fires", block: "agent:FIRES" },
  { reporter: "count embers", block: "agent:EMBERS" }, { reporter: "initial-trees", block: "var:OBSERVER:INITIAL-TREES" },
  { reporter: "burned-trees", block: "var:OBSERVER:BURNED-TREES" },
] : [];

const streams = new Set();
function send(name, data) {
  for (const res of streams) res.write(`event: ${name}\ndata: ${JSON.stringify({ model: 1, ...data })}\n\n`);
}
function setup() {
  model.ticks = 0; burned = 0; fires = 12; plant(); frameCount++; points.burned = []; points.fires = [];
  send("model-ticks", { ticks: 0 });
  send("model-monitors", { ticks: 0, values: monitors() });
  send("model-plots", { full: true, plots: [plot(true)] });
  send("model-output", { text: "setup done\n", outputArea: true });
}
setInterval(() => {
  if (!model.running) return;
  model.ticks += 1;
  spread(); frameCount++;
  const density = model.widgets[2].data.value;
  burned = Math.min(100, burned + (density / 99) * 2 * Math.random());
  fires = Math.max(0, Math.round(fires + (Math.random() - 0.45) * 6));
  points.burned.push([model.ticks, burned, true, 0xffd73229]);
  points.fires.push([model.ticks, fires, true, 0xff2a5bd7]);
  send("model-ticks", { ticks: model.ticks });
  send("model-monitors", { ticks: model.ticks, values: monitors() });
  send("model-plots", { full: false, plots: [plot(false)] });
  if (flow.watching && chartName === "fire") {
    send("flow-step", { entry: "proc:GO", steps: [model.ticks % 2] });
    const n = (reporter, v) => ({ reporter, text: String(v), number: v });
    send("flow-values", { ticks: model.ticks, values: [n("count patches", 3600), n("count fires", fires),
      n("count embers", Math.round(fires * 1.6)), n("initial-trees", 2100), n("burned-trees", Math.round(burned * 21))] });
  }
  if (burned >= 100 || model.ticks >= 300) {
    model.running = false; model.button = null;
    send("model-run", { running: false, button: null, reason: "stop" });
    send("model-output", { text: `stopped at tick ${model.ticks}\n`, outputArea: true });
  }
}, 250);

const approvals = [
  { id: 41, kind: "call", actor: "assistant", capability: "model.edit_code", summary: "Make fire spread with the wind",
    project: "fire", categories: ["edit"],
    change: { summary: "Edit the code", line: 24, removed: "ask neighbors4 with [pcolor = green] [ ignite ]",
      inserted: "ask neighbors4 with [pcolor = green and downwind? myself] [ ignite ]" } },
  { id: 42, kind: "call", actor: "assistant", capability: "model.run", summary: "Run setup and 100 ticks", project: "fire", categories: ["run"] },
];

// The assistant's chats: one stored, and a made-up turn for each message.
const chats = [{ id: "20261029-090000-0001", title: "Why does the fire stop?", mode: "ask-before-every-change",
  runFreely: false, provider: "anthropic", model: "claude-sonnet-5-5", running: false, items: [
    { role: "user", text: "Why does the fire stop before the right edge?", tools: [] },
    { role: "assistant", text: "At this **density** the trees form clusters that don't touch, so the fire runs out of fuel.\n\n- Below about 59% it usually stops.\n- Above, it usually crosses.", tools: [
      { capability: "model.read_code", summary: "Read the code", ok: true, resultText: "to go\n  ask fires [ spread ]\nend", change: null }] },
  ] }];
let nextChat = 2;
function summaries() {
  return chats.filter((c) => c.items.length).map((c) => ({ id: c.id, title: c.title, updated: "2026-10-29T15:00:00", turns: c.items.filter((i) => i.role === "user").length }));
}
function turn(chat, text) {
  chat.items.push({ role: "user", text, tools: [] });
  if (!chat.title) chat.title = text.slice(0, 60);
  chat.running = true;
  const words = `I'll look at how ${model.widgets[2].data.variable} is used, then propose a change you can approve.`.split(" ");
  let i = 0;
  const live = (data) => send("assistant-live", { session: chat.id, ...data });
  const timer = setInterval(() => {
    if (i < words.length) { live({ text: (i ? " " : "") + words[i++], replace: false }); return; }
    clearInterval(timer);
    const item = { role: "assistant", text: words.join(" "), tools: [
      { capability: "model.read_code", summary: "Read the code", ok: true, resultText: "to spread\n  ask neighbors4 [ ignite ]\nend", change: null }] };
    live({ item });
    chat.items.push(item);
    approvals.push({ id: 50 + chat.items.length, kind: "call", actor: "assistant", capability: "model.edit_code",
      summary: "Make fire skip a patch now and then", project: "fire", categories: ["edit"],
      change: { summary: "Edit the code", line: 31, removed: "ask neighbors4 [ ignite ]", inserted: "ask neighbors4 [ if random 10 > 0 [ ignite ] ]" } });
    send("approval-request", {});
    setTimeout(() => {
      chat.running = false;
      send("companion-chat", { session: chat.id, error: null });
    }, 400);
  }, 120);
}

function json(res, code, v) {
  res.writeHead(code, { "Content-Type": "application/json", "Cache-Control": "no-store" });
  res.end(JSON.stringify(v));
}
function body(req) {
  return new Promise((ok) => { let b = ""; req.on("data", (c) => (b += c)); req.on("end", () => ok(b ? JSON.parse(b) : {})); });
}
const may = (cats) => (cats.includes("edit") ? level === "edit" : level !== "view");

createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  const p = url.pathname;
  if (p === "/") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    return res.end(`<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover"><title>Logos</title>
<link rel="stylesheet" href="mobile.css"><script>try{localStorage.getItem("logos-companion-token")||location.hash.length>1||localStorage.setItem("logos-companion-token","harness")}catch(e){}</script>
</head><body><div id="app"></div><script type="module" src="mobile.js"></script></body></html>`);
  }
  if (p === "/mobile.js" || p === "/mobile.css") {
    res.writeHead(200, { "Content-Type": p.endsWith(".js") ? "text/javascript" : "text/css" });
    return res.end(readFileSync(new URL(p.slice(1), dist)));
  }
  if (p === "/api/pair") {
    const b = await body(req);
    const t = randomBytes(32).toString("hex");
    tokens.add(t);
    return json(res, 200, { token: t, id: "dev", name: b.name || "Phone" });
  }
  const token = (req.headers.authorization ?? "").replace(/^Bearer /, "");
  if (!tokens.has(token)) return json(res, 401, { error: "This phone isn't paired with Logos, or was removed." });
  if (p === "/api/state") {
    return json(res, 200, { device: "Harness phone", level, approvals, experiments: [
      { id: 1, name: "density sweep", state: "running", total: 40, done: 13, failed: 0, elapsed: 312, model: "fire",
        running: [{ run: 14, steps: 88, settings: "density = 61" }] }] });
  }
  if (p === "/api/models") {
    return json(res, 200, [{ id: 1, name: model.name, running: model.running, ticks: model.ticks, dirty: model.dirty },
      { id: 2, name: "Wolf Sheep Predation.nlogox", running: false, ticks: null, dirty: false }]);
  }
  if (p === "/api/model") {
    if (url.searchParams.get("id") !== "1") return json(res, 404, { error: "That model has no data in the harness." });
    return json(res, 200, { ...model, monitors: monitors(), plots: [plot(true)] });
  }
  if (p === "/api/view") {
    if (url.searchParams.get("id") !== "1") return json(res, 404, { error: "That model has no data in the harness." });
    const fps = Math.min(15, Math.max(1, Number(url.searchParams.get("fps")) || 5));
    res.writeHead(200, { "Content-Type": "application/octet-stream", "Cache-Control": "no-store" });
    let sent = -1;
    const timer = setInterval(() => {
      if (sent === frameCount) return;
      sent = frameCount;
      res.write(Buffer.concat([viewMessage(), overlayMessage()]));
    }, 1000 / fps);
    req.on("close", () => clearInterval(timer));
    return;
  }
  if (p === "/api/events") {
    res.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-store" });
    res.write(": connected\n\n");
    streams.add(res);
    req.on("close", () => streams.delete(res));
    return;
  }
  if (p === "/api/act") {
    if (level === "view") return json(res, 403, { error: "This phone may only view." });
    const b = await body(req);
    const w = model.widgets[b.index];
    if (b.action === "press" && b.index === 0) setup();
    else if (b.action === "press" && b.index === 1 || b.action === "stop") {
      model.running = b.action === "stop" ? false : !model.running;
      model.button = model.running ? 1 : null;
      send("model-run", { running: model.running, button: model.button });
    } else if (b.action === "speed") {
      model.speed = Math.min(100, b.value);
      send("model-speed", { speed: model.speed });
    } else if (b.action === "set" && w) {
      if (w.data.kind === "slider") w.data.value = b.value.value;
      if (w.data.kind === "switch") w.data.on = b.value.value;
      if (w.data.kind === "chooser") { w.data.current = b.value.value; frameCount++; }
      if (w.data.kind === "input") w.data.value = b.value.value;
      model.dirty = true;
    }
    return json(res, 200, {});
  }
  if (p === "/api/answer") {
    const b = await body(req);
    const i = approvals.findIndex((c) => c.id === b.card);
    if (i < 0) return json(res, 409, { error: "That request has already ended." });
    if (b.approve && !may(approvals[i].categories)) return json(res, 403, { error: "This phone can't approve this request." });
    approvals.splice(i, 1);
    return json(res, 200, {});
  }
  if (p === "/api/chats") return json(res, 200, summaries());
  if (p === "/api/chat") {
    const id = url.searchParams.get("session");
    const c = id ? chats.find((x) => x.id === id) : chats[0];
    return c ? json(res, 200, c) : json(res, 404, { error: "No such chat." });
  }
  if (p === "/api/chat/send") {
    if (level === "view") return json(res, 403, { error: "This phone may only view." });
    const b = await body(req);
    let c = b.session ? chats.find((x) => x.id === b.session) : null;
    if (!c) {
      c = { id: `20261029-1500${String(nextChat).padStart(2, "0")}-000${nextChat}`, title: "", mode: "ask-before-every-change",
        runFreely: false, provider: "anthropic", model: "claude-sonnet-5-5", running: false, items: [] };
      nextChat++;
      chats.unshift(c);
    }
    if (c.running) return json(res, 409, { error: "The assistant is still answering in this chat." });
    turn(c, b.text);
    return json(res, 200, { session: c.id });
  }
  if (p === "/api/chat/stop") return json(res, 200, { stopped: false });
  if (p === "/api/code") {
    const diagnostics = [{ range: { start: { line: warnLine, character: 2 }, end: { line: warnLine, character: 20 } }, severity: 2,
      message: "A made-up warning from the harness, to show where problems go." }];
    return json(res, 200, { code, outline, diagnostics });
  }
  if (p === "/api/language") return json(res, 200, language);
  if (p === "/api/flow") {
    const c = chartOf(url.searchParams.get("chart"));
    if (!c) return json(res, 404, noChart(url.searchParams.get("chart")));
    const main = c === charts[0];
    return json(res, 200, {
      diagram: c.diagram, chart: { name: c.name, first: c.first, main: c.main },
      charts: charts.map(({ name, first, main }) => ({ name, first, main })),
      unreadIncludes: [], proposals: main ? flow.proposals : null, proposed: main ? flow.proposed : null,
      watching: flow.watching, reporters: c.diagram === diagram ? reporters : [],
    });
  }
  if (p === "/api/flow/move") {
    if (level !== "edit") return json(res, 403, { error: "This needs Edit." });
    const b = await body(req);
    const c = chartOf(b.chart);
    if (!c) return json(res, 409, noChart(b.chart));
    for (const m of b.blocks ?? []) {
      const block = c.diagram.blocks.find((x) => x.id === m.id);
      if (!block || block.container) return json(res, 409, { error: "Only a block, not a row of one, can be moved." });
      const rows = c.diagram.blocks.filter((x) => x.container === m.id);
      for (const r of rows) { r.x += m.x - block.x; r.y += m.y - block.y; }
      Object.assign(block, { x: m.x, y: m.y });
    }
    send("flow-chart-edited", {});
    return json(res, 200, {});
  }
  if (p === "/api/flow/watch") {
    if (level === "view") return json(res, 403, { error: "This phone may only view." });
    const b = await body(req);
    flow.watching = !!b.on;
    send("flow-watch", { on: flow.watching, reason: flow.watching ? null : "Phone stopped it" });
    return json(res, 200, {});
  }
  if (p === "/api/flow/decide") {
    const b = await body(req);
    if ((b.approve ?? []).length && level !== "edit") return json(res, 403, { error: "Approving chart edits needs Edit." });
    const gone = new Set([...(b.approve ?? []), ...(b.dismiss ?? [])]);
    if (flow.proposals) {
      if ((b.approve ?? []).length) {
        const approved = flow.proposed.blocks.filter((x) => !diagram.blocks.some((y) => y.id === x.id));
        diagram.blocks.push(...approved);
        diagram.edges.push(...flow.proposed.edges.filter((e) => !diagram.edges.some((f) => f.from === e.from && f.to === e.to)));
      }
      flow.proposals.items = flow.proposals.items.filter((x) => !gone.has(x.id));
      if (!flow.proposals.items.length) { flow.proposals = null; flow.proposed = null; }
    }
    send("flow-proposals", {});
    return json(res, 200, { approved: b.approve ?? [], dismissed: b.dismiss ?? [] });
  }
  if (p === "/api/forget") { tokens.delete(token); return json(res, 200, {}); }
  json(res, 404, { error: "Not found." });
}).listen(port, "127.0.0.1", () => console.log(`companion harness at http://localhost:${port}/ (level ${level})`));

function readInfo() {
  return `## WHAT IS IT?

This model simulates the spread of a fire through a forest. It shows that the fire's chance of reaching the right edge
depends critically on the density of trees.

## HOW TO USE IT

Click **setup** to make the trees and the fire on the left. Click **go** to start. The **density** slider sets the
chance that a patch has a tree.

## THINGS TO NOTICE

When density is near 59%, the fire has about an even chance of crossing.`;
}
