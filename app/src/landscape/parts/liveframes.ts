import { useEffect, useRef } from "preact/hooks";
import { frames } from "../../view2d/frames";
import { running } from "../../state";
import { frameMarkers, frameTick } from "../liveframes";
import { sampleWait } from "../player";
import { isPatchColor, packPatchColors } from "../patchcolors";
import { type S6 } from "./context";

/** How long after a command's frame the model is read again, so a new tick count or a new world that comes with it is read once. */
const SETTLE_MS = 60;

/**
 * Draws each agent frame as it reaches the page, so the picture moves whenever the model shows its world: between ticks, at a
 * `display` within one, and after a button that does not tick. ../liveframes.ts has the rule for what the timeline keeps.
 */
export function useLiveFrames(c: Pick<S6,
  "m" | "size" | "history" | "turtleSnaps" | "lastTick" | "live" | "scene" | "terrainSeq" | "frameWatch" | "colorScale" |
  "loadTerrain" | "showGrid" | "showTurtlesAt" | "sampleSoon">) {
  const { m, size, history, turtleSnaps, lastTick, live, scene, terrainSeq, frameWatch, colorScale, loadTerrain, showGrid, showTurtlesAt, sampleSoon } = c;
  const settle = useRef<number | undefined>(undefined);

  function take() {
    const a = frames.agents;
    if (!a || !size || !scene.current || a.pw !== size.w || a.ph !== size.h) return;
    const tick = frameTick(a), { follow, showTurtles, natural, colorVar } = live.current;
    const kind = frameWatch.current.note(tick, running.peek() !== null, performance.now());
    const onTimeline = tick === lastTick.current;
    if (showTurtles && (follow || onTimeline)) {
      const marks = frameMarkers(a, size);
      if (onTimeline) turtleSnaps.current.set(tick, marks);
      if (follow) showTurtlesAt(marks);
    }
    const colors = !natural && isPatchColor(colorVar);
    if (colors && (follow || onTimeline)) {
      const values = packPatchColors(a.patches);
      if (onTimeline) history.current.add(tick, values);
      if (follow) showGrid(values, tick);
    }
    // Any other color, and the natural look, are the model's to tell; the throttle keeps the reads from slowing it.
    if (kind === "within" && !colors) sampleSoon();
    if (kind === "command") readAgain();
  }

  /** After a command that left the tick count alone: the heights and the colors, unless a new world is being read already. */
  function readAgain() {
    const seq = terrainSeq.current;
    window.clearTimeout(settle.current);
    settle.current = window.setTimeout(() => {
      if (!scene.current || running.peek() !== null || seq !== terrainSeq.current) return;
      // At tick 0 there is no earlier picture to stay comparable with, so the colors are scaled to the world as it is now.
      if (!lastTick.current) colorScale.current = null;
      void loadTerrain(true);
    }, SETTLE_MS);
  }

  // The subscription outlives a render; it calls the latest one's `take`, once a drawn frame at most. A frame that is slow to
  // draw (thousands of links) makes the next wait, as a slow read does, so the page never takes the processor from the run.
  const latest = useRef(take);
  latest.current = take;
  useEffect(() => {
    let raf = 0, wait = 0, seen = frames.agentVersion;
    const next = () => {
      if (raf || wait || seen === frames.agentVersion) return;
      raf = requestAnimationFrame(() => {
        raf = 0; seen = frames.agentVersion;
        const began = performance.now();
        latest.current();
        wait = window.setTimeout(() => { wait = 0; next(); }, sampleWait(performance.now() - began));
      });
    };
    const off = frames.subscribe(next);
    return () => { off(); if (raf) cancelAnimationFrame(raf); window.clearTimeout(wait); window.clearTimeout(settle.current); };
  }, [m?.id]);

  const going = running.value !== null;
  useEffect(() => { if (going) frameWatch.current.runStarted(performance.now()); }, [going]);
}
