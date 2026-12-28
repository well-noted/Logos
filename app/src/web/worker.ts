// The engine of a model exported as a web page, in a worker of its own so a running model
// doesn't hold up the page. It loads the engine (the `logos-web` crate, WebAssembly) and runs
// the model as the app's workspace does (crates/logos-native-bridge/src/workspace.rs): a forever
// button is one run whose iterations go on until it stops itself, fails or is stopped; between
// iterations the page's commands run, the speed slider's pause is kept, and the view, the
// agents, the plots and the monitors are sent when due, as the app's session asks for them
// (crates/logos-app/src/session.rs: the view at 30 frames a second, on ticks or every
// iteration; agents at 10; the monitors every tick). Reading them never changes the run.

/// <reference lib="webworker" />

type Json = Record<string, unknown>;
interface Request { id: number; op: string; [k: string]: unknown }

interface Exports {
  memory: WebAssembly.Memory;
  lw_alloc(len: number): number;
  lw_free(ptr: number, len: number): void;
  lw_out_ptr(): number;
  lw_out_len(): number;
  lw_font(ptr: number, len: number): void;
  lw_assets_clear(): void;
  lw_asset(path: number, pathLen: number, data: number, dataLen: number): void;
  lw_call(ptr: number, len: number): void;
  lw_frame(kind: number): void;
}

const scope = self as unknown as DedicatedWorkerGlobalScope;
let x: Exports | null = null;
const enc = new TextEncoder();
const dec = new TextDecoder();

function send(fn: (p: number, n: number) => void, bytes: Uint8Array) {
  const e = x!;
  const p = e.lw_alloc(bytes.length);
  new Uint8Array(e.memory.buffer, p, bytes.length).set(bytes);
  fn(p, bytes.length);
  e.lw_free(p, bytes.length);
}

/** A gzip file's bytes, unpacked. */
async function gunzip(bytes: Uint8Array): Promise<Uint8Array> {
  const stream = new Blob([bytes as BlobPart]).stream().pipeThrough(new DecompressionStream("gzip"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

/** Gives the engine the model's data files (`data/a.csv`, each gzip) for the file reads of the
 * model about to open: it finds them in the model's folder, which the page makes up. */
async function giveAssets(assets: [string, ArrayBuffer][] | undefined) {
  const e = x!;
  e.lw_assets_clear();
  for (const [path, gz] of assets ?? []) {
    const data = await gunzip(new Uint8Array(gz));
    const name = enc.encode(path);
    const pp = e.lw_alloc(name.length);
    new Uint8Array(e.memory.buffer, pp, name.length).set(name);
    const dp = e.lw_alloc(data.length);
    new Uint8Array(e.memory.buffer, dp, data.length).set(data);
    e.lw_asset(pp, name.length, dp, data.length);
    e.lw_free(pp, name.length);
    e.lw_free(dp, data.length);
  }
}

function out(): Uint8Array {
  const e = x!;
  return new Uint8Array(e.memory.buffer, e.lw_out_ptr(), e.lw_out_len());
}

/** Set once the engine has trapped: what it holds may be half changed, so it answers no more. */
let broken: string | null = null;

/** What the page says when the engine traps: almost always a procedure that calls itself more
 * times over than a browser's call stack allows (the app's stack is far larger). */
function trapped(err: unknown): string {
  const what = (err as { message?: string })?.message ?? String(err);
  broken = /call stack|stack size|too much recursion/i.test(what)
    ? "The model's procedures called themselves more times over than a web page allows, so the page stopped the model. Reload the page to start again; the Logos app runs this model."
    : `The model's engine stopped (${what}). Reload the page to start again.`;
  return broken;
}

/** One call to the engine. */
function call<T = Json>(request: Json): T {
  if (broken) throw { message: broken };
  try {
    send((p, n) => x!.lw_call(p, n), enc.encode(JSON.stringify(request)));
    return JSON.parse(dec.decode(out())) as T;
  } catch (err) {
    if (err instanceof WebAssembly.RuntimeError || err instanceof RangeError) throw { message: trapped(err) };
    throw err;
  }
}

function emit(event: string, payload: unknown, transfer: Transferable[] = []) {
  scope.postMessage({ event, payload }, transfer);
}

function frame(kind: 1 | 2) {
  if (broken) return;
  x!.lw_frame(kind);
  const bytes = out().slice();
  if (bytes.length) emit("frame", bytes.buffer, [bytes.buffer]);
}

// ---- what the page has of the model ---------------------------------------------------------

let widgets: { index: number; data: { kind: string; forever?: boolean; agentKind?: string } }[] = [];
/** The speed slider, 0 to 100 (50 is NetLogo's normal speed, 100 runs without pacing). */
let slider = 50;
let onTicks = true;

function sendMonitors() {
  const m = call<{ ticks: number | null; values: unknown[] }>({ op: "monitors" });
  emit("monitors", m);
}

function sendPlotChanges() {
  const plots = call<unknown[]>({ op: "plotChanges" });
  if (Array.isArray(plots) && plots.length) emit("plots", { full: false, plots });
}

function sendOutput() {
  const printed = call<[string, boolean][]>({ op: "output" });
  for (const [text, area] of printed) emit("output", { text, outputArea: area });
}

/** After commands when nothing runs, as the app does: the view, the agents, the plots'
 * changes, then the monitors and the ticks. */
function snapshot() {
  frame(1);
  frame(2);
  sendPlotChanges();
  sendOutput();
  sendMonitors();
}

// ---- a forever button's run ------------------------------------------------------------------

interface Stream { gapMs: number; lastProgress: number; lastTicks: number | null; lastIteration: number; nextDue: number }

interface Run {
  button: number | null;
  stop: boolean;
  iterations: number;
  view: Stream;
  agents: Stream;
  plotsDue: number;
  lastObserved: number;
  lastMonitors: number;
  pace: { speed: number | null; slowdownMs: number; gapMs: number };
}

let run: Run | null = null;
const now = () => performance.now();
const stream = (fps: number): Stream => ({ gapMs: 1000 / fps, lastProgress: 0, lastTicks: null, lastIteration: 0, nextDue: now() + 1000 / fps });

/** NetLogo's speed (-50 to 50) for the slider, or none at full speed. */
const netlogoSpeed = (v: number) => (v < 100 ? v - 50 : null);

function pace(r: Run) {
  const speed = netlogoSpeed(slider);
  if (r.pace.speed !== speed) {
    const p = call<{ slowdownMs: number; gapMs: number }>({ op: "pace", speed });
    r.pace = { speed, slowdownMs: p.slowdownMs, gapMs: p.gapMs };
  }
  return r.pace;
}

/** The workspace's `frame_due`: a frame goes once the run has moved a tick (or an iteration
 * before ticks start), no sooner than the stream's rate allows, and on ticks only when they
 * changed. */
function due(s: Stream, iterations: number, progress: number, ticks: number | null, ticksOnly: boolean): boolean {
  const t = now();
  if (progress - s.lastProgress < 1 || t < s.nextDue) return false;
  if (ticksOnly && (ticks === null || ticks === s.lastTicks)) return false;
  s.lastProgress = progress;
  s.lastIteration = iterations;
  s.lastTicks = ticks;
  s.nextDue += s.gapMs;
  if (s.nextDue < t) s.nextDue = t + s.gapMs;
  return true;
}

function startRun(button: number | null) {
  run = {
    button, stop: false, iterations: 0, view: stream(30), agents: stream(10), plotsDue: now(),
    lastObserved: 0, lastMonitors: 0, pace: { speed: Number.NaN, slowdownMs: 0, gapMs: 0 },
  };
  emit("run", { running: true, button });
  frame(1);
  frame(2);
  schedule(0);
}

let timer: ReturnType<typeof setTimeout> | null = null;
const channel = new MessageChannel();
channel.port1.onmessage = () => iterateSome();

/** The next turn of the run: after `ms`, or at once (but after the page's waiting messages). */
function schedule(ms: number) {
  if (ms > 0) timer = setTimeout(() => { timer = null; iterateSome(); }, ms);
  else channel.port2.postMessage(0);
}

/** Iterations until the speed slider asks for a pause, or for a moment at full speed, then
 * back to the page's messages. */
function iterateSome() {
  const r = run;
  if (!r) return;
  try {
    iterateOn(r);
  } catch (err) {
    if (run === r) run = null;
    emit("run", {
      running: false, button: r.button, reason: "error", ticks: null, steps: r.iterations,
      error: { message: (err as { message?: string })?.message ?? String(err) },
    });
  }
}

function iterateOn(r: Run) {
  const started = now();
  for (;;) {
    if (r.stop) return finish(r, "halted", null, null);
    const iterationStart = now();
    const it = call<{ running: boolean; reason: string | null; error: string | null; iterations: number; ticks: number | null }>({ op: "iterate" });
    r.iterations = it.iterations;
    if (it.reason === "error" || it.reason === "halted") return finish(r, it.reason, it.ticks, it.error);
    const progress = it.ticks ?? r.iterations;
    if (due(r.view, r.iterations, progress, it.ticks, onTicks)) frame(1);
    if (due(r.agents, r.iterations, progress, it.ticks, false)) frame(2);
    if (now() >= r.plotsDue) {
      sendPlotChanges();
      r.plotsDue = now() + r.view.gapMs;
    }
    sendOutput();
    if (progress - r.lastObserved >= 1) {
      r.lastObserved = progress;
      // The app sends the monitors at most every 50 ms (MONITOR_INTERVAL).
      if (now() - r.lastMonitors >= 50) {
        r.lastMonitors = now();
        sendMonitors();
      } else {
        emit("ticks", { ticks: it.ticks });
      }
    }
    if (it.reason === "stopped") return finish(r, "stopped", it.ticks, null);
    const p = pace(r);
    const wait = p.slowdownMs + Math.max(0, p.gapMs - (now() - iterationStart));
    if (wait > 0.5) return schedule(wait);
    if (now() - started > 12) return schedule(0);
  }
}

function finish(r: Run, reason: string, ticks: number | null, error: string | null) {
  if (timer) { clearTimeout(timer); timer = null; }
  if (run === r) run = null;
  call({ op: "stop" });
  if (r.view.lastIteration !== r.iterations) frame(1);
  if (r.agents.lastIteration !== r.iterations) frame(2);
  sendPlotChanges();
  sendOutput();
  emit("run", {
    running: false, button: r.button, reason, ticks, steps: r.iterations,
    error: error ? { message: error } : null,
  });
  sendMonitors();
}

// ---- the page's requests ---------------------------------------------------------------------

/** Commands run now, or between two iterations of a run (they are: requests wait for the run
 * to give the worker back). When nothing runs, the page gets a snapshot after them. */
function command(source: string) {
  const r = call<{ ok: boolean; error?: string }>({ op: "command", source });
  if (!run) snapshot();
  else sendOutput();
  if (!r.ok) throw { message: r.error ?? "the command failed" };
}

function press(index: number) {
  const w = widgets[index];
  if (!w || w.data.kind !== "button") throw { message: `widget ${index} is not a button` };
  if (w.data.forever && w.data.agentKind === "Observer") {
    if (run) {
      if (run.button === index) { run.stop = true; schedule(0); return; }
      throw { message: "Another forever button is running. Logos runs one at a time for now." };
    }
    const r = call<{ ok: boolean; running?: boolean; error?: string }>({ op: "press", index });
    if (!r.ok) throw { message: r.error ?? "the button can't run" };
    if (r.running) startRun(index);
    return;
  }
  const r = call<{ ok: boolean; error?: string }>({ op: "press", index });
  if (!run) snapshot();
  else sendOutput();
  if (!r.ok) throw { message: r.error ?? "the button failed" };
}

function answer(req: Request): unknown {
  switch (req.op) {
    case "open": {
      run = null;
      if (req.font) send((p, n) => x!.lw_font(p, n), new Uint8Array(req.font as ArrayBuffer));
      const view = call<Json & { ok?: boolean; error?: string; widgets?: typeof widgets }>({ op: "open", model: req.model, name: req.name, includes: req.includes });
      if (view.ok === false) throw { message: view.error };
      widgets = view.widgets ?? [];
      return view;
    }
    case "attach": {
      // As the app attaches a model's view: the view and agents, the monitors, every plot.
      frame(1);
      frame(2);
      sendOutput();
      sendMonitors();
      emit("plots", { full: true, plots: call({ op: "plots" }) });
      return null;
    }
    case "command": return command(String(req.source ?? ""));
    case "press": return press(Number(req.index));
    case "set": {
      const r = call<{ ok: boolean; error?: string }>({ op: "set", index: req.index, value: req.value });
      if (!run) snapshot();
      if (!r.ok) throw { message: r.error ?? "that value doesn't fit this widget" };
      return null;
    }
    case "step": {
      if (run) throw { message: "The model is running; pause it first." };
      const r = call<{ ok?: boolean; reason?: string | null; error?: string | null }>({ op: "step" });
      if (r.ok === false) throw { message: r.error };
      snapshot();
      if (r.reason === "error") throw { message: r.error };
      return null;
    }
    case "stop": {
      if (run) { run.stop = true; schedule(0); }
      return null;
    }
    case "speed": slider = Number(req.speed); return null;
    // The page's engine runs an iteration to its end on this thread, with nothing to stop it
    // part way, so "continuous" draws after each iteration, as "iteration" does.
    case "viewUpdates": onTicks = req.updates ? req.updates === "ticks" : !!req.onTicks; return null;
    case "observe": return call({ op: "observe", reporters: req.reporters });
    default: throw { message: `no request ${req.op}` };
  }
}

scope.onmessage = async (e: MessageEvent<Request & { wasm?: ArrayBuffer }>) => {
  const req = e.data;
  try {
    if (req.op === "init") {
      const module = await WebAssembly.compile(req.wasm!);
      const imports: Record<string, Record<string, unknown>> = {
        env: {
          logos_now_ms: () => performance.now(),
          logos_date_ms: () => Date.now(),
          logos_tz_minutes: () => -new Date().getTimezoneOffset(),
        },
      };
      // Imports the engine has but never calls in a page (proj4rs's, for gis): they throw.
      for (const i of WebAssembly.Module.imports(module)) {
        imports[i.module] ??= {};
        if (!(i.name in imports[i.module])) {
          imports[i.module][i.name] = () => { throw new Error(`${i.module}.${i.name} is not in a web page`); };
        }
      }
      const instance = await WebAssembly.instantiate(module, imports as WebAssembly.Imports);
      x = instance.exports as unknown as Exports;
      scope.postMessage({ id: req.id, result: null });
      return;
    }
    if (req.op === "open") await giveAssets(req.assets as [string, ArrayBuffer][] | undefined);
    scope.postMessage({ id: req.id, result: answer(req) ?? null });
  } catch (err) {
    const message = (err as { message?: string })?.message ?? String(err);
    scope.postMessage({ id: req.id, error: { message } });
  }
};
