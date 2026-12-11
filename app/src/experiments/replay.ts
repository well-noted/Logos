// Running an experiment's runs again on the Interface tab: watching a run of an
// assignment's part as it goes, and the pictures of the view a part asks for. A run is run
// again from the settings and seed it has in the experiment (BehaviorSpace's run order) or in
// its results, apart from the experiment's own runs, which go on at full speed in the
// background: watching reads nothing back into them, so it changes no result. When the run
// watched has finished in the experiment too, its final values are compared.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { errorText, ipc, on } from "../ipc";
import { activeDoc, addActivity, addLog, model, modelTab, monitors, replaying, running, setSpeed, showToast, speed } from "../state";
import { sameLiteral } from "./bspace";
import type { LockedValue, Snapshot } from "../classroom/logic";

/** One run as the host's `classroom::ReplayRun` gives it. */
export interface ReplayRun { run: number; settings: LockedValue[]; value: string; finals: string[]; steps?: number | null }
/** A picture the part asks for, of one run; `tick` null at the run's end. */
export interface PictureToTake { run: number; tick: number | null; name: string }
/** How an experiment's runs go, as the host's `classroom::ReplayPlan` gives it. */
export interface ReplayPlan {
  setup: string; go: string; exitCondition: string; timeLimit: number; metrics: string[]; parameter: string;
  runs: ReplayRun[]; pictures: PictureToTake[]; taken: Snapshot[];
  /** The pictures no run can give: "run 1 ended at tick 45, before tick 100". */
  missed: string[];
}

export const replayPlan = (experiment: string, dir: string | null): Promise<ReplayPlan> =>
  invoke<ReplayPlan>("experiment_replay_plan", { id: model.value!.id, name: experiment, dir });

const SEED = "random-seed";
const isSeed = (l: LockedValue) => l.name.toLowerCase() === SEED;

/** The run's seed as a number, or null when it has none. */
function seedOf(r: ReplayRun): number | null {
  const text = r.settings.find(isSeed)?.value;
  return text !== undefined && text.trim() !== "" && Number.isFinite(Number(text)) ? Number(text) : null;
}

/** The run's setting varied and its seed, in words: "food-value 5, seed 1". */
export function aboutRun(plan: ReplayPlan, r: ReplayRun): string {
  const seed = r.settings.find(isSeed)?.value;
  return [plan.parameter && r.value ? `${plan.parameter} ${r.value}` : "", seed !== undefined ? `seed ${seed}` : ""].filter(Boolean).join(", ");
}

/** The person stopped the run (the Interface tab's Stop, or Stop watching). */
class Stopped extends Error {}

/** One run on the Interface tab at a time: watching and taking pictures wait their turn. */
let queue: Promise<unknown> = Promise.resolve();
function queued<T>(f: () => Promise<T>): Promise<T> {
  const p = queue.then(f, f);
  queue = p.catch(() => undefined);
  return p;
}

const frames = () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/** Runs go `steps` times (null: until it stops) or until `stopWhen` reports true, and waits for
 * its end and the monitors read after it. `steps` made counts the step whose go ran `stop`. */
async function stepsUntil(id: number, go: string, steps: number | null, stopWhen: string):
  Promise<{ reason: string; steps: number; error: string | null }> {
  let ended = false;
  let done!: (v: { reason: string; steps: number; error: string | null }) => void;
  let read!: () => void;
  const end = new Promise<{ reason: string; steps: number; error: string | null }>((r) => (done = r));
  const monitored = new Promise<void>((r) => (read = r));
  const offRun = await on("model-run", (e) => {
    if (e.model !== id || e.running) return;
    ended = true;
    done({ reason: e.reason ?? "", steps: e.steps ?? 0, error: e.error?.message ?? null });
  });
  const offMonitors = await on("model-monitors", (e) => { if (e.model === id && ended) read(); });
  try {
    await ipc.runSteps(id, go, steps, stopWhen);
    const out = await end;
    await Promise.race([monitored, sleep(1500)]);
    return out;
  } finally {
    void offRun();
    void offMonitors();
  }
}

/** Runs `r` again on the Interface tab: its settings and seed, setup, then go as BehaviorSpace
 * runs it (the stop condition checked before each step, the time limit), pausing after each of
 * `pauses` steps for `at`. With `toEnd`, it goes on to the run's end; else it stops after the
 * last pause. Returns the steps made, whether the run ended, the pauses not reached, and at the
 * end the metrics' values. */
async function playRun(plan: ReplayPlan, r: ReplayRun, pauses: number[], toEnd: boolean, at: (steps: number) => Promise<void>):
  Promise<{ steps: number; ended: boolean; missed: number[]; finals: string[] }> {
  const m = model.value!;
  activeDoc.value = "model";
  modelTab.value = "interface";
  await frames();
  if (running.value) {
    await ipc.stop(m.id);
    for (let i = 0; i < 50 && running.value; i++) await sleep(100);
  }
  const sets = r.settings.map((l) => (isSeed(l) ? `random-seed ${l.value}` : `set ${l.name} ${l.value}`));
  if (sets.length) await ipc.command(m.id, sets.join(" "), "observer");
  if (plan.setup.trim()) await ipc.command(m.id, plan.setup, "observer");
  const cond = plan.exitCondition.trim();
  const limit = plan.timeLimit > 0 ? plan.timeLimit : null;
  const wanted = [...new Set(pauses)].sort((a, b) => a - b);
  let steps = 0;
  let next = 0;
  // BehaviorSpace checks the stop condition before each step, the first one included.
  let ended = !!cond && (await ipc.observe(m.id, [cond])).values[0]?.text === "true";
  for (;;) {
    while (next < wanted.length && wanted[next] === steps) { await at(steps); next++; }
    if (ended) break;
    if (limit !== null && steps >= limit) { ended = true; break; }
    const pause = next < wanted.length ? wanted[next] : null;
    if (pause === null && !toEnd) break;
    let target = pause ?? limit;
    if (target !== null && limit !== null) target = Math.min(target, limit);
    const end = await stepsUntil(m.id, plan.go, target === null ? null : target - steps, cond);
    if (end.reason === "halted") throw new Stopped();
    if (end.reason === "error") throw new Error(end.error ?? "the run stopped with an error");
    // The step whose go ran stop isn't counted, as in BehaviorSpace.
    if (end.reason === "stopped") { steps += Math.max(0, end.steps - 1); ended = true; }
    else { steps += end.steps; if (end.reason === "condition") ended = true; }
  }
  const finals = ended && plan.metrics.length ? (await ipc.observe(m.id, plan.metrics)).values.map((v) => v.text) : [];
  return { steps, ended, missed: wanted.slice(next), finals };
}

/** Whether two runs' final values are the same, number by number (to the last digits a
 * number's text may round). */
function sameFinals(a: string[], b: string[]): boolean {
  const near = (x: string, y: string) => {
    const nx = Number(x), ny = Number(y);
    return x.trim() !== "" && Number.isFinite(nx) && Number.isFinite(ny) && Math.abs(nx - ny) <= 1e-9 * Math.max(1, Math.abs(nx));
  };
  return a.length === b.length && a.every((x, i) => sameLiteral(x, b[i]) || near(x, b[i]));
}

/** Watches run `run` of `experiment` on the Interface tab, at a speed one can follow (NetLogo's
 * normal speed, unless the slider is already slower), from its settings and seed: in `dir`'s
 * results, else as the experiment numbers it. `study` is the experiment's run going on in the
 * background, whose run `run` the watched one is compared with when both have ended. */
export function watchRun(experiment: string, run: number, dir: string | null, study?: number): Promise<void> {
  return queued(async () => {
    const m = model.value;
    if (!m) return;
    let plan: ReplayPlan;
    try { plan = await replayPlan(experiment, dir); } catch (e) { showToast(errorText(e)); return; }
    const r = plan.runs.find((x) => x.run === run);
    if (!r) { showToast(`${experiment} has no run ${run}.`); return; }
    const before = speed.value;
    if (before > 50) await setSpeed(50);
    replaying.value = { experiment, run, about: aboutRun(plan, r), why: "watch", alongside: study !== undefined };
    addActivity(`Watching run ${run} of ${experiment} (${aboutRun(plan, r)}) on the Interface tab`);
    try {
      const res = await playRun(plan, r, [], true, async () => {});
      let recorded = r.finals;
      let engine: string | undefined;
      if (study !== undefined) {
        // The run in the background may still be going: wait for it a little.
        for (let i = 0; i < 40; i++) {
          const v = await invoke<{ outDir: string; state: string; engine?: string }>("study_status", { id: study }).catch(() => null);
          if (!v) break;
          engine = v.engine;
          const again = await replayPlan(experiment, v.outDir).catch(() => null);
          recorded = again?.runs.find((x) => x.run === run)?.finals ?? [];
          if (recorded.length || v.state !== "running" && v.state !== "starting") break;
          await sleep(500);
        }
      }
      const otherEngine = engine && m.engine && engine !== m.engine;
      const text = !res.ended ? `Run ${run} stopped at tick ${res.steps}.`
        : !recorded.length ? `Run ${run} ended at tick ${res.steps}.`
        : sameFinals(res.finals, recorded) ? `Run ${run} ended at tick ${res.steps}, with the same values as run ${run} of the experiment.`
        : `Run ${run} ended at tick ${res.steps}, with values that differ from run ${run} of the experiment${otherEngine ? `, which ran on ${engine === "native" ? "Logos's own engine" : "NetLogo"}` : ""}.`;
      addLog("info", `${text} Watched: ${res.finals.join(", ")}; the experiment's: ${recorded.join(", ") || "not finished yet"}.`);
      showToast(text);
    } catch (e) {
      if (e instanceof Stopped) showToast(`Stopped watching run ${run}. The experiment's runs go on.`);
      else showToast(`Watching run ${run}: ${errorText(e)}`);
    } finally {
      replaying.value = null;
      if (before > 50 && speed.value === 50) await setSpeed(before);
    }
  });
}

/** Takes the pictures the part of `experiment` asks for, of its results in `dir` (those not
 * taken yet, or all of them with `again`): each run they are of runs again on the Interface tab
 * at full speed from its recorded settings and seed, pausing at each tick to keep the view's
 * picture and the monitors. Returns how many were kept. */
export function takePictures(experiment: string, dir: string, again = false): Promise<number> {
  return queued(async () => {
    const m = model.value;
    if (!m) return 0;
    let plan: ReplayPlan;
    try { plan = await replayPlan(experiment, dir); } catch (e) { showToast(errorText(e)); return 0; }
    const want = plan.pictures.filter((p) => again || !plan.taken.some((t) => t.name === p.name));
    if (!want.length) return 0;
    const before = speed.value;
    if (before < 100) await setSpeed(100);
    let kept = 0;
    const notes: string[] = [];
    showToast(`Taking ${want.length} picture${want.length === 1 ? "" : "s"} of the view for ${experiment}, on the Interface tab.`);
    try {
      for (const run of [...new Set(want.map((p) => p.run))]) {
        const r = plan.runs.find((x) => x.run === run);
        if (!r) { notes.push(`no run ${run}`); continue; }
        const mine = want.filter((p) => p.run === run);
        replaying.value = { experiment, run, about: aboutRun(plan, r), why: "pictures" };
        const keep = async (p: PictureToTake, steps: number) => {
          await frames();
          await sleep(120);
          const canvas = document.querySelector<HTMLCanvasElement>(".w-view .view-area canvas[role=img]")
            ?? document.querySelector<HTMLCanvasElement>(".popout canvas[role=img]");
          if (!canvas) throw new Error("the Interface tab's view isn't showing");
          const cur = model.value!;
          const picture: Snapshot = {
            name: p.name, tick: steps, picture: "",
            monitors: cur.widgets.flatMap((w, i) => (w.data.kind === "monitor"
              ? [{ label: w.display || w.data.source, reporter: w.data.source, text: monitors.value[i]?.text ?? "", precision: w.data.precision }] : [])),
            settings: r.settings.filter((l) => !isSeed(l)), seed: seedOf(r),
            setup: plan.setup, go: plan.go, log: [], engine: cur.engine ?? "netlogo", note: "", answers: [], at: "", modelCoreSha256: "", run, end: p.tick === null,
          };
          await invoke("experiment_picture_save", { id: cur.id, dir, picture, png: canvas.toDataURL("image/png") });
          kept++;
        };
        const ticks = mine.filter((p) => p.tick !== null);
        const res = await playRun(plan, r, ticks.map((p) => p.tick!), mine.some((p) => p.tick === null), async (steps) => {
          for (const p of ticks.filter((x) => x.tick === steps)) await keep(p, steps);
        });
        if (res.ended) for (const p of mine.filter((x) => x.tick === null)) await keep(p, res.steps);
        for (const t of res.missed) notes.push(`run ${run} ended at tick ${res.steps}, before tick ${t}`);
      }
      addActivity(`Took ${kept} picture${kept === 1 ? "" : "s"} of the view for ${experiment}`);
      showToast(`Kept ${kept} picture${kept === 1 ? "" : "s"} of the view for ${experiment}${notes.length ? ` (${notes.join("; ")})` : ""}. They go in the exported document and the submission.`);
    } catch (e) {
      showToast(e instanceof Stopped ? `Stopped taking the pictures: ${kept} kept.` : `Taking the pictures: ${errorText(e)}`);
    } finally {
      replaying.value = null;
      if (before < 100 && speed.value === 100) await setSpeed(before);
    }
    return kept;
  });
}

/** Stops the run going on the Interface tab, which ends watching (or taking pictures). */
export function stopReplay() {
  const m = model.value;
  if (m) void ipc.stop(m.id).catch(() => {});
}

/** After Run on a part's experiment (`study` its run): watches its first run if asked, and when
 * the runs have finished, takes the pictures the part asks for. */
export async function partRunStarted(experiment: string, study: number, watch: boolean): Promise<void> {
  if (watch) void watchRun(experiment, 1, null, study);
  let plan: ReplayPlan;
  try { plan = await replayPlan(experiment, null); } catch { return; }
  if (!plan.pictures.length) return;
  let over = false;
  let off: (() => void) | null = null;
  off = await listen<{ id: number; state: string }>("study", (e) => {
    if (over || e.payload.id !== study || !["finished", "stopped", "failed"].includes(e.payload.state)) return;
    over = true;
    off?.();
    if (e.payload.state !== "finished") return;
    void invoke<{ outDir: string }>("study_status", { id: study }).then((v) => takePictures(experiment, v.outDir)).catch(() => {});
  });
  if (over) off();
}
