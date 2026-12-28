import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { appliedStamp, running } from "../../state";
import { frames } from "../../view2d/frames";
import { bindOverlayStreaks } from "../../map/overlays";
import { autoStart, fixedStep } from "../logic";
import { type GisFiles } from "../gislayerslogic";
import { isPatchColor } from "../patchcolors";
import { type WorldInfo } from "../publicview";
import { $t } from "../../i18n";
import { type S9 } from "./context";

/** What the scene follows of the choices: the turtles' look, the background, the heights, and the natural look. */
export function useSceneSettings(c: Pick<S9,
  "m" | "size" | "heightVar" | "colorVar" | "scale" | "setScale" | "setIndex" | "setCount" | "setStatus" | "georef" | "bgKind" |
  "bgOpacity" | "bgPath" | "bgPrj" | "setGisFiles" | "setGisLayers" | "setGisError" | "setGisExtra" | "setGisHidden" | "meta" | "natural" |
  "smooth" | "animate" | "tilted" | "setInfo" | "canalNames" | "setNaturalLegend" | "setLabels" | "nameFile" | "namesReady" | "namesOn" |
  "scaleTouched" | "turtleStyle" | "stand" | "detail" | "scene" | "heights" | "colorScale" | "history" | "step" | "lastTick" |
  "turtleSnaps" | "live" | "loadCanalNames" | "loadTerrain" | "buildTerrain" | "applyBackground" | "showNatural" | "loadShapes" | "sample">) {
  const {
    m, size, heightVar, colorVar, scale, setScale, setIndex, setCount, setStatus, georef, bgKind, bgOpacity, bgPath, bgPrj, setGisFiles,
    setGisLayers, setGisError, setGisExtra, setGisHidden, meta, natural, smooth, animate, tilted, setInfo, canalNames, setNaturalLegend,
    setLabels, nameFile, namesReady, namesOn, scaleTouched, turtleStyle, stand, detail, scene, heights, colorScale, history, step,
    lastTick, turtleSnaps, live, loadCanalNames, loadTerrain, buildTerrain, applyBackground, showNatural, loadShapes, sample
  } = c;
  // A new height variable: the terrain again. A new color variable: a fresh history and scale.
  useEffect(() => { if (scene.current && heightVar) void loadTerrain(); }, [heightVar, scene.current, m?.id]);

  // Apply made a new world (a place added, a world resized): read the heights again.
  useEffect(() => { if (appliedStamp.value > 0 && scene.current && heightVar) void loadTerrain(); }, [appliedStamp.value]);

  useEffect(() => {
    setInfo(null);
    if (m) void invoke<WorldInfo | null>("landscape_world_info", { id: m.id }).then(setInfo).catch(() => setInfo(null));
  }, [m?.id]);

  useEffect(() => {
    setGisFiles(null); setGisLayers([]); setGisExtra([]); setGisHidden([]); setGisError(null);
    if (m) void invoke<GisFiles>("landscape_gis_files", { id: m.id }).then(setGisFiles).catch(() => setGisFiles(null));
  }, [m?.id, m?.code]);

  useEffect(() => { if (scene.current) void loadShapes(); }, [scene.current, m?.id, m?.code]);

  // The model's vector overlays (wind, blowing dust), carried over the terrain: the same samples,
  // `show` reporters and settings as the 2D view's canvas (map/overlays.ts).
  useEffect(() => {
    const s = scene.current;
    if (!s) return;
    return bindOverlayStreaks({ draw: (o, streaks, opacity) => s.drawStreaks(o, streaks, opacity), fade: (opacity) => s.fadeStreaks(opacity) },
      frames, () => running.value !== null, (l) => running.subscribe(l));
  }, [scene.current]);

  useEffect(() => { scene.current?.setTurtleStyle(turtleStyle); }, [turtleStyle, scene.current]);

  // Seen from above (the natural look's map view) a house standing up shows only its edge, so shapes lie flat there, like footprints on a map.
  useEffect(() => { scene.current?.setStand(natural && !tilted && stand === "auto" ? "flat" : stand); }, [stand, natural, tilted, scene.current]);

  useEffect(() => {
    history.current.clear(); turtleSnaps.current.clear(); colorScale.current = null; lastTick.current = null; setCount(0); setIndex(0);
    if (scene.current && colorVar) void sample();
  }, [colorVar, scene.current, m?.id]);

  // A new background, picture, coordinate system or world position: the background again. The opacity only remixes.
  useEffect(() => { void applyBackground(); }, [bgKind, bgPath, bgPrj, georef, scene.current]);

  useEffect(() => { scene.current?.setBackgroundOpacity(bgOpacity); }, [bgOpacity]);

  // The look: the natural look has a gentler height scale (until the user moves it) and its own terrain heights.
  useEffect(() => {
    if (!scaleTouched.current) { const to = natural && !meta.relief ? 0.15 : 1; live.current.scale = to; setScale(to); }
    if (!natural) { scene.current?.setNaturalLook(null); scene.current?.setCanals([], false); setNaturalLegend([]); setLabels([]); }
    // The natural look reads color numbers, the data look the colors themselves: one's timeline is not the other's.
    if (isPatchColor(colorVar)) { history.current.clear(); colorScale.current = null; }
    if (heights.current) { buildTerrain(); void sample(); }
  }, [natural, smooth]);

  useEffect(() => { void loadCanalNames(); }, [m?.id, meta.water?.names]);

  useEffect(() => { if (natural && scene.current) { const at = history.current.at(Number.MAX_SAFE_INTEGER); if (at) showNatural(at.values, at.tick); } }, [canalNames.join("|"), animate, nameFile.file, namesOn, namesReady]);

  useEffect(() => {
    if (nameFile.error) setStatus($t("landscape3d.names_on_the_map_error", { error: nameFile.error }));
    else if (nameFile.file?.problems.length) setStatus(nameFile.file.problems.length > 3 ? $t("landscape3d.names_on_the_map_problems", { problems: nameFile.file.problems.slice(0, 3).map((p) => $t("landscape3d.line_line_message", { line: p.line, message: p.message })).join(" "), more: nameFile.file.problems.length - 3 }) : $t("landscape3d.names_on_the_map_problems_2", { problems: nameFile.file.problems.slice(0, 3).map((p) => $t("landscape3d.line_line_message", { line: p.line, message: p.message })).join(" ") }));
  }, [nameFile.error, nameFile.file]);

  // Height scale and detail: the terrain again from the heights already read.
  useEffect(() => { if (heights.current) buildTerrain(); }, [scale]);

  useEffect(() => {
    if (!size || !heights.current) return;
    step.current = detail === "auto" ? autoStart(size.w, size.h) : fixedStep(detail);
    buildTerrain();
  }, [detail]);
}
