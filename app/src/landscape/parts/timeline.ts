import { useEffect } from "preact/hooks";
import { ticks } from "../../state";
import { autoAdjust, autoStart } from "../logic";
import { type S6 } from "./context";

/** The timeline: a read for each tick of a run, and going back to one. Frames within a tick are liveframes.ts's. */
export function useTimeline(c: Pick<S6,
  "size" | "follow" | "setFollow" | "setIndex" | "setCount" | "setShown" | "setCountLines" | "shownSnaps" | "readTimer" | "placing" |
  "setPlacing" | "picking" | "setPicking" | "scene" | "colorScale" | "history" | "step" | "lastTick" | "turtleSnaps" | "live" |
  "loadGeoref" | "loadShown" | "loadCanalNames" | "loadTerrain" | "buildTerrain" | "showGrid" | "showTurtlesAt" | "sampleSoon">) {
  const {
    size, follow, setFollow, setIndex, setCount, setShown, setCountLines, shownSnaps, readTimer, placing, setPlacing, picking, setPicking,
    scene, colorScale, history, step, lastTick, turtleSnaps, live, loadGeoref, loadShown, loadCanalNames, loadTerrain, buildTerrain,
    showGrid, showTurtlesAt, sampleSoon
  } = c;
  // The run: a new tick is a new grid (the signal changes whenever the model's tick count does).
  // A setup (the tick count is empty, 0, or has gone back) makes a new world: the heights and the history start again.
  useEffect(() => {
    const t = ticks.value;
    if (t === null || t === 0 || (lastTick.current !== null && t < lastTick.current)) {
      history.current.clear(); turtleSnaps.current.clear(); colorScale.current = null; lastTick.current = null; setCount(0); setIndex(0);
      setFollow(true); live.current.follow = true;
      if (scene.current) void loadTerrain();
      void loadGeoref();
      void loadCanalNames();
      void loadShown();
    } else if (follow || history.current.length === 0) sampleSoon();
  }, [ticks.value]);

  useEffect(() => () => window.clearTimeout(readTimer.current), []);

  // Automatic detail follows the frame rate seen while the camera moves.
  useEffect(() => {
    const id = setInterval(() => {
      if (live.current.detail !== "auto" || !size || !scene.current) return;
      const fps = scene.current.takeFps();
      if (fps === null) return;
      const next = autoAdjust(step.current, autoStart(size.w, size.h), fps);
      if (next !== step.current) { step.current = next; buildTerrain(); }
    }, 2000);
    return () => clearInterval(id);
  }, [size?.w, size?.h]);

  function scrub(i: number) {
    setIndex(i);
    setFollow(i >= history.current.length - 1 && live.current.follow);
    const t = history.current.ticks()[i];
    const g = t === undefined ? null : history.current.at(t);
    if (g) showGrid(g.values, g.tick);
    showTurtlesAt(t === undefined ? null : turtleSnaps.current.get(g?.tick ?? t));
    const words = t === undefined ? undefined : shownSnaps.current.get(g?.tick ?? t);
    if (words) { setShown(words.shown); setCountLines(words.counts); }
  }

  /** Shows the newest tick read at or before `tick` (the timeline's dot). */
  function scrubTick(tick: number) {
    const ts = history.current.ticks();
    let i = 0;
    for (let k = 0; k < ts.length; k++) if (ts[k] <= tick) i = k;
    setFollow(false); live.current.follow = false;
    scrub(i);
  }

  function backToNewest() {
    setFollow(true); live.current.follow = true;
    if (history.current.length) scrub(history.current.length - 1);
  }

  // Esc cancels placing a label or picking a kind of land.
  useEffect(() => {
    if (!placing && !picking) return;
    const k = (e: KeyboardEvent) => { if (e.key === "Escape") { setPlacing(false); setPicking(null); } };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [placing, picking]);
  return { scrub, scrubTick, backToNewest };
}
