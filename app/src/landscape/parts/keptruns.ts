import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../ipc";
import { runSeed, ticks } from "../../state";
import { recordedMarkers, type RecordedRun } from "../compare";
import { defaultName, readEntry } from "../runlibrary";
import { countText } from "../publicview";
import { isPatchColor } from "../patchcolors";
import { $t } from "../../i18n";
import { type S10 } from "./context";

/** Keeping a run, counting the kept ones, and comparing with one. */
export function useKeptRuns(c: Pick<S10,
  "m" | "size" | "setIndex" | "setCount" | "setStatus" | "meta" | "shownSnaps" | "airSnaps" | "airNow" | "redraw" | "scene" | "history" |
  "turtleSnaps" | "setKept" | "setKeepBusy" | "setLastKept" | "setKeepSaid" | "setLibraryOpen" | "setKeptCount" | "libraryRefresh" |
  "setLibraryRefresh" | "setSolo" | "setSoloTick" | "setOther" | "otherNow" | "setComparing" | "shapeNames" | "live" | "loadRun">) {
  const {
    m, size, setIndex, setCount, setStatus, meta, shownSnaps, airSnaps, airNow, redraw, scene, history, turtleSnaps, setKept, setKeepBusy,
    setLastKept, setKeepSaid, setLibraryOpen, setKeptCount, libraryRefresh, setLibraryRefresh, setSolo, setSoloTick, setOther, otherNow,
    setComparing, shapeNames, live, loadRun
  } = c;
  /**
   * Keep this run: the host makes the run again from the saved model with the same seed, settings and number of steps, compares it with
   * the run on screen, and keeps it in `runs/<name>/` beside the model only when the two are the same (docs/3d-player.md).
   */
  async function keepRun() {
    if (!m) return;
    setKeepBusy(true); setKeepSaid(null);
    try {
      const name = defaultName(null, new Date());
      const got = await invoke<{ name: string; folder: string; said: string }>("landscape_keep_run", { id: m.id, name, seed: runSeed.value });
      setKept({ name: got.name, folder: got.folder });
      setLastKept(got.folder);
      setKeepSaid({ ok: true, text: $t("landscape3d.it_is_in_the_model") });
      // Its picture for the run library: the land as drawn now, from above.
      try {
        const png = await scene.current?.picturePng();
        if (png) await invoke("landscape_run_picture", { id: m.id, folder: got.folder, png: Array.from(png) });
      } catch { /* the library shows it without a picture */ }
      setLibraryRefresh((n) => n + 1);
      // The run on screen is the kept run, step for step (Logos checked it): its every step goes on the timeline, also the months
      // the tab did not read while the run went at full speed.
      try { const r = await loadRun(got.folder, got.name); if (r) fillFromRun(r); } catch { /* the timeline keeps what it read */ }
    } catch (e) { setKeepSaid({ ok: false, text: errorText(e) }); }
    setKeepBusy(false);
  }

  /** Puts every step of a recorded run on the timeline: the colors, the worn soil and dust, the houses and the title's words. */
  function fillFromRun(r: RecordedRun) {
    const f = r.frames;
    if (!f || !size || (!live.current.natural && isPatchColor(live.current.colorVar))) return; // a recording has color numbers, not the colors shown
    const cv = (live.current.colorVar ?? "").toLowerCase();
    const colors = f.grids.get(cv);
    if (!colors) return;
    f.ticks.forEach((t, i) => {
      history.current.add(t, colors[i]);
      const tints = meta.tints.map((_, k) => f.grids.get(`tint-${k}`)?.[i]);
      const step = f.steps[i];
      if (tints.every((g) => !!g)) airSnaps.current.set(t, { tints: tints as Float32Array[], lines: airNow.current?.lines ?? [], haze: step?.haze ?? null });
      if (step) {
        const shownAt = meta.shows.flatMap((x) => (step.shows[x.name] !== undefined ? [{ name: x.name, label: x.label, text: step.shows[x.name], note: x.note }] : []));
        const numbers = step.counts.map((c) => ({ part: c.part, whole: c.whole }));
        const counts = meta.counts.flatMap((c, k) => { const n = numbers[k]; const t2 = n ? countText(c.label, String(n.part), String(n.whole)) : null; return t2 ? [t2] : []; });
        shownSnaps.current.set(t, { shown: shownAt, counts, numbers });
      }
      const rows = f.turtles[i];
      if (rows) turtleSnaps.current.set(t, recordedMarkers(rows, shapeNames.current, { minPxcor: size.minPxcor, maxPycor: size.maxPycor }));
    });
    setCount(history.current.length);
    setIndex(history.current.length - 1);
    redraw((n) => n + 1);
  }

  async function countKept() {
    if (!m) return;
    try { setKeptCount(((await invoke<Record<string, unknown>[]>("landscape_runs", { id: m.id })) ?? []).map(readEntry).filter((r) => r.kind === "kept").length); } catch { setKeptCount(0); }
  }

  useEffect(() => { void countKept(); }, [m?.id, libraryRefresh]);

  /** Compare with a run from the library (or the model's own reference run): read it, then split the picture. */
  async function compareWith(folder: string, name: string, alone = false) {
    try {
      const r = await loadRun(folder, name);
      if (!r) return;
      setOther(r);
      otherNow.current = r;
      setLibraryOpen(false);
      setSolo(alone);
      setSoloTick(r.frames?.ticks.at(-1) ?? r.steps);
      setComparing(true);
    } catch (e) { setStatus(errorText(e)); }
  }

  // A new run is not the kept one.
  useEffect(() => { if (ticks.value === null || ticks.value === 0) { setKept(null); setKeepSaid(null); } }, [ticks.value]);
  return { keepRun, compareWith };
}
