import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { theme } from "../../state";
import { type ShapeDef } from "../shapes";
import { hexRgb } from "./support";
import { type S9 } from "./context";

/** Compare side by side: a second scene beside the first, one camera, and the other run's words. */
export function useCompareSplit(c: Pick<S9,
  "m" | "index" | "natural" | "tilted" | "turtleStyle" | "stand" | "scene" | "history" | "solo" | "soloTick" | "other" | "comparing" |
  "gray" | "setGray" | "host2" | "scene2" | "live" | "soloTickNow" | "buildTerrain" | "drawOther" | "placeLabels2" | "updateOverlays" |
  "scrub">) {
  const {
    m, index, natural, tilted, turtleStyle, stand, scene, history, solo, soloTick, other, comparing, gray, setGray, host2, scene2, live,
    soloTickNow, buildTerrain, drawOther, placeLabels2, updateOverlays, scrub
  } = c;
  useEffect(() => {
    if (!comparing) return;
    let gone = false;
    (async () => {
      const mod = await import("../scene");
      if (gone || !host2.current || !scene.current) return;
      const s2 = new mod.LandscapeScene(host2.current);
      scene2.current = s2;
      const t = theme.value;
      s2.setLook({ background: t.tokens.bgPanel, noData: hexRgb(t.tokens.bgPanel), dark: !!t.dark });
      s2.setDefaultTilt(natural && !tilted ? 15 : 49);
      s2.setStand(natural && !tilted && stand === "auto" ? "flat" : stand);
      s2.setTurtleStyle(turtleStyle);
      if (m) void invoke<ShapeDef[]>("model_turtle_shapes", { id: m.id }).then((d) => s2.setShapes(d)).catch(() => s2.setShapes(null));
      buildTerrain();
      // One camera: moving either picture moves both. Each half is narrow, so the camera stands back to show the whole land.
      const main = scene.current;
      main.fit();
      s2.setView(main.getView());
      main.onCamera = (v) => scene2.current?.setView(v);
      s2.onCamera = (v) => scene.current?.setView(v);
      s2.onDraw = () => { placeLabels2(s2); if (live.current.solo) updateOverlays(); };
      const ts = history.current.ticks();
      if (ts.length) scrub(Math.min(index, ts.length - 1));
      if (live.current.solo) drawOther(soloTickNow.current);
    })();
    return () => {
      gone = true;
      if (scene.current) scene.current.onCamera = null;
      scene2.current?.dispose(); scene2.current = null;
      setGray(false);
      window.setTimeout(() => scene.current?.fit(), 50);
      // The left picture is the whole picture again.
      const ts = history.current.ticks();
      if (ts.length) window.setTimeout(() => scrub(Math.min(index, ts.length - 1)), 0);
    };
  }, [comparing]);

  useEffect(() => { const ts = history.current.ticks(); if (comparing && ts.length) scrub(Math.min(index, ts.length - 1)); }, [gray]);

  useEffect(() => { if (comparing && solo) drawOther(soloTick); }, [comparing, solo, soloTick, other]);
}
