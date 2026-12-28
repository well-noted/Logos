import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { errorText, ipc } from "../../ipc";
import { sampleWait } from "../player";
import { gridsAt, grayOut, recordedMarkers, sameMask } from "../compare";
import {
  backgroundSize, decodeBackground, placementText, shadedRelief, valueRange, worldBox, type Background, autoStart, cellsAt, decodeAgents,
  FLAT, automaticChoice, countNoData, unfitReporter, fixedStep, patchGroundMeters, scaleFor, widenScale, type Markers,
} from "../logic";
import { frameMarkers, frameTick, markersOf } from "../liveframes";
import { PATCH_COLOR_REPORTER, isPatchColor, packPatchColors } from "../patchcolors";
import { type ShapeDef } from "../shapes";
import { toPatch } from "../gislayerslogic";
import {
  GROUND_LOW, WATER_COLOR, WATER_PALE, classLegend, displayHeights, naturalImage, riverLabelSpot, riverness, widenRiver,
} from "../publicview";
import { type KeyEdit } from "../../view3d/legendpanel";
import { canalPaths, intakeStubs, canalNameSpot } from "../water";
import { namesOnMap, placeLabels as placeNames } from "../../map/featurelabelsview";
import { cellOutline } from "../../map/featurelabels";
import { frames } from "../../view2d/frames";
import { running } from "../../state";
import { $t } from "../../i18n";
import { type AirGrids, type WaterGrids, baseName } from "./support";
import { type S2 } from "./context";

/** Drawing the land: reading the heights, the colors and the turtles, and showing them in either look. */
export function useLandscapeDrawing(c: Pick<S2,
  "m" | "size" | "setIndex" | "setCount" | "setStatus" | "setCells" | "setLegend" | "georefNow" | "setBgPath" | "setBgPrj" | "meta" |
  "cardCtl" | "canalsNow" | "setShown" | "setCountLines" | "shownSnaps" | "lastRead" | "readTimer" | "flowSeen" | "canalNames" |
  "setNaturalLegend" | "setKeyAll" | "setLabels" | "nameFileNow" | "namesReadyNow" | "nameShapes" | "waterSnaps" | "waterNow" |
  "airSnaps" | "airNow" | "drawHeights" | "setBgNote" | "bgSeq" | "setTurtleCount" | "turtleCountRef" | "scene" | "heights" |
  "colorScale" | "history" | "busy" | "again" | "step" | "lastTick" | "turtleSnaps" | "terrainSeq" | "refInfo" | "refGrids" | "otherNow" |
  "scene2" | "shapeNames" | "shownTickNow" | "live" | "ask" | "readShown" | "own" |
  "chosen" | "noDataSeen" | "frameWatch" | "setHeightVar" | "setColorVar">) {
  const {
    m, size, setIndex, setCount, setStatus, setCells, setLegend, georefNow, setBgPath, setBgPrj, meta, cardCtl, canalsNow, setShown,
    setCountLines, shownSnaps, lastRead, readTimer, flowSeen, canalNames, setNaturalLegend, setKeyAll, setLabels, nameFileNow,
    namesReadyNow, nameShapes, waterSnaps, waterNow, airSnaps, airNow, drawHeights, setBgNote, bgSeq, setTurtleCount, turtleCountRef,
    scene, heights, colorScale, history, busy, again, step, lastTick, turtleSnaps, terrainSeq, refInfo, refGrids, otherNow, scene2,
    shapeNames, shownTickNow, live, ask, readShown, own, chosen, noDataSeen, frameWatch, setHeightVar, setColorVar
  } = c;
  /** Whether the patches are drawn in their own colors: `pcolor` in the data look (the natural look reads its number as a class). */
  const showsPatchColors = () => !live.current.natural && isPatchColor(live.current.colorVar);

  /**
   * Looks again at a variable the view chose by itself once it has patches with nothing to draw. One that holds lists, or no
   * numbers at all, is passed over from then on and the view chooses again; what the model or the user chose is left alone.
   */
  async function reconsider(name: string, values: Float32Array) {
    const pick = chosen.current;
    if (!m || (name !== pick.height && name !== pick.color)) return;
    const missing = countNoData(values);
    if (missing === (noDataSeen.current.get(name) ?? 0)) return;
    noDataSeen.current.set(name, missing);
    const r = await ipc.observe(m.id, [unfitReporter(name)]);
    if (!r.values[0]?.ok || r.values[0].text !== "true") return;
    pick.unfit.add(name);
    const next = automaticChoice(own, pick.unfit);
    if (pick.height !== null && pick.unfit.has(pick.height)) { pick.height = next.height; setHeightVar(next.height); }
    if (pick.color !== null && pick.unfit.has(pick.color)) { pick.color = next.color; setColorVar(next.color); }
  }

  /** Reads the heights and builds the terrain; the colors follow. With `ifChanged`, heights as they were leave the terrain as it is. */
  async function loadTerrain(ifChanged = false) {
    const { heightVar: hv } = live.current;
    if (!hv || !size) return;
    const seq = ++terrainSeq.current;
    try {
      const read = hv === FLAT ? new Float32Array(size.w * size.h) : (await ask([hv])).columns[0];
      if (seq !== terrainSeq.current) return;
      const before = heights.current;
      if (ifChanged && before?.length === read.length && read.every((v, i) => Object.is(v, before[i]))) { void sample(); return; }
      heights.current = read;
      void reconsider(hv, read).catch(() => {});
      step.current = live.current.detail === "auto" ? autoStart(size.w, size.h) : fixedStep(live.current.detail);
      buildTerrain();
      setStatus(null);
      void sample();
      void applyBackground();
    } catch (e) { setStatus($t("landscape3d.heights_name_error", { name: hv, error: errorText(e) })); }
  }

  /** The heights as drawn: the model's, or in the natural look the same with buttes squeezed and cuts smoothed (the picture only). */
  function heightsForDrawing(): Float32Array {
    const raw = heights.current!;
    if (!live.current.natural || !size) return raw;
    const c = drawHeights.current;
    if (c && c.raw === raw && c.smooth === live.current.smooth) return c.out;
    const out = displayHeights(raw, size.w, size.h, live.current.smooth);
    drawHeights.current = { raw, smooth: live.current.smooth, out };
    return out;
  }

  function buildTerrain() {
    if (!scene.current || !heights.current || !size) return;
    const drawnHeights = heightsForDrawing();
    // A model that says how tall to draw its land (`relief=N`, times the true height) gets that, with the slider as a multiple of it.
    const pm = georefNow.current ? patchGroundMeters(georefNow.current) : null;
    const span = valueRange(drawnHeights);
    const stated = live.current.natural && meta.relief && pm && span ? ((meta.relief / pm) * Math.max(1e-9, span[1] - span[0])) / (0.2 * Math.max(size.w, size.h)) : null;
    const drawn = scene.current.setTerrain(drawnHeights, size.w, size.h, step.current, stated !== null ? stated * live.current.scale : live.current.scale);
    scene2.current?.setTerrain(drawnHeights, size.w, size.h, step.current, stated !== null ? stated * live.current.scale : live.current.scale);
    setCells({ drawn, total: cellsAt(size.w, size.h, 1) });
    const at = history.current.at(Number.MAX_SAFE_INTEGER);
    if (at) showGrid(at.values);
  }

  /** Draws the chosen background under the patch colors (nothing, relief from the heights, or a picture read by the host). */
  async function applyBackground() {
    const sc = scene.current, sz = size, hs = heights.current;
    if (!sc || !sz) return;
    const seq = ++bgSeq.current;
    const kind = live.current.bgKind;
    if (kind === "none") { sc.setBackground(null, live.current.bgOpacity); setBgNote(null); return; }
    if (kind === "relief") {
      if (!hs) return;
      const range = valueRange(hs);
      const exaggeration = range ? (0.2 * Math.max(sz.w, sz.h)) / Math.max(1e-9, range[1] - range[0]) : 1;
      sc.setBackground(shadedRelief(hs, sz.w, sz.h, exaggeration), live.current.bgOpacity);
      setBgNote($t("landscape3d.light_from_the_north_west"));
      return;
    }
    const path = live.current.bgPath;
    if (!path) { sc.setBackground(null, live.current.bgOpacity); setBgNote($t("landscape3d.pick_a_picture_with_its")); return; }
    const g = georefNow.current;
    const out = backgroundSize(sz.w, sz.h);
    setBgNote($t("landscape3d.reading_the_picture"));
    try {
      const bg: Background = decodeBackground(await invoke<ArrayBuffer>("landscape_background", {
        path, world: worldBox(g), worldPrj: live.current.bgPrj, width: out.w, height: out.h,
      }));
      if (seq !== bgSeq.current) return;
      scene.current?.setBackground(bg, live.current.bgOpacity);
      setBgNote(placementText(g, live.current.bgPrj ? baseName(live.current.bgPrj) : null));
    } catch (e) {
      if (seq !== bgSeq.current) return;
      scene.current?.setBackground(null, live.current.bgOpacity);
      setBgNote(errorText(e));
    }
  }

  async function pickBackground() {
    // `__ls3dPick` is a seam for the DevTools checks of the real app, which can't answer a native dialog.
    const seam = (window as unknown as { __ls3dPick?: string }).__ls3dPick;
    const p = seam ?? await openDialog({ multiple: false, filters: [
      { name: $t("landscape3d.pictures_and_grids"), extensions: ["jpg", "jpeg", "png", "tif", "tiff", "asc", "grd"] },
    ] });
    if (typeof p === "string") { live.current.bgPath = p; setBgPath(p); }
  }

  async function pickProjection() {
    const p = (window as unknown as { __ls3dPickPrj?: string }).__ls3dPickPrj ?? await openDialog({ multiple: false, filters: [{ name: $t("landscape3d.coordinate_system"), extensions: ["prj"] }] });
    if (typeof p === "string") { live.current.bgPrj = p; setBgPrj(p); }
  }

  /** The natural look: the ground in tan, the model's classes in their own colors and words, the river and the canals as water. */
  function showNatural(values: Float32Array, tick?: number) {
    const sc = scene.current;
    if (!sc || !size || !heights.current) return;
    const defs = meta.classes.get((live.current.colorVar ?? "").toLowerCase()) ?? [];
    const rec = live.current.showRef && refInfo ? refGrids.current : null;
    if (rec) values = rec.get((live.current.colorVar ?? "").toLowerCase()) ?? values;
    const water = meta.water;
    const wg: WaterGrids | null = rec && water
      ? { river: rec.get((meta.riverWhere ? "river-band" : water.river ?? "").toLowerCase()) ?? null, canal: rec.get((water.canal ?? "").toLowerCase()) ?? null, order: rec.get((water.order ?? "").toLowerCase()) ?? null, flow: rec.get((water.flow ?? "").toLowerCase()) ?? null }
      : (tick !== undefined ? waterSnaps.current.get(tick) : undefined) ?? waterNow.current;
    const rvBase = wg?.river && meta.water ? riverness(wg.river, meta.riverWhere ? 0 : meta.water.above) : null;
    const rv = rvBase ? widenRiver(rvBase, size.w, size.h) : null;
    // In a recording the tints are the recording's own (`tint-0`, `tint-1`... as it kept them); the lines are the model's survey, as it is now; no haze.
    const liveAir = (tick !== undefined ? airSnaps.current.get(tick) : undefined) ?? airNow.current;
    const recTints = rec ? meta.tints.map((_, i) => rec.get(`tint-${i}`)) : null;
    const air: AirGrids | null = rec
      ? { tints: recTints!.every((g) => !!g) ? (recTints as Float32Array[]) : [], lines: liveAir?.lines ?? [], haze: null }
      : liveAir;
    const tints = air && air.tints.length === meta.tints.length ? meta.tints.map((x, i) => ({ values: air.tints[i], color: x.color })) : undefined;
    const haze = air && meta.haze && air.haze !== null ? { amount: air.haze, color: meta.haze.color } : null;
    const lines = air && air.lines.length === meta.lines.length ? meta.lines.map((x, i) => ({ values: air.lines[i], color: x.color })) : undefined;
    // A sharp-edged picture of a small world is drawn with more texels to a patch, so a parcel's corners are square.
    const k = meta.sharp && size.w * size.h <= 40000 ? 8 : 4;
    let img = naturalImage({ heights: heightsForDrawing(), w: size.w, h: size.h, k, classValues: values, classes: defs, river: rv, tints, haze, sharp: meta.sharp, lines });
    const shownTick = tick ?? history.current.ticks().at(-1) ?? 0;
    shownTickNow.current = shownTick;
    if (live.current.comparing && otherNow.current) img = drawOther(shownTick, { img, values, tints: air?.tints ?? [], k }) ?? img;
    sc.setNaturalLook(img);
    sc.setHaze(haze);
    const canals = wg?.canal && wg.order ? canalPaths(wg.canal, wg.order, wg.flow, size.w) : [];
    canalsNow.current = canals;
    for (const c of canals) for (const f of c.flow) if (f > flowSeen.current) flowSeen.current = f;
    // Each intake is joined to the nearest river cell the model has by a short dashed stub, unless the river is far (the label then says so).
    const gg = georefNow.current, pm = gg ? patchGroundMeters(gg) : null;
    const stubs = rvBase && pm !== null ? intakeStubs(canals, rvBase, size.w, pm) : [];
    sc.setRiver(rvBase, size.w, size.h, meta.riverFlow);
    sc.setShowArrows(live.current.showArrows);
    sc.setCanals([...canals, ...stubs], live.current.animate, flowSeen.current);
    const keyDefs = defs.filter((d) => d.kind !== "water");
    const cvar = live.current.colorVar ?? "";
    const legendRows: { key: string; label: string; color: [number, number, number]; cls?: { variable: string; value: number }; edit: KeyEdit | null }[] = classLegend(keyDefs, GROUND_LOW, WATER_COLOR).map((r, i) => ({ ...r, key: `class:${cvar.toLowerCase()}:${keyDefs[i].value}`, cls: { variable: cvar, value: keyDefs[i].value }, edit: { kind: "class", variable: cvar, value: keyDefs[i].value } }));
    const all = [...legendRows];
    // A tint is in the key when some patch is pulled toward its color; a haze when it is thick enough to see.
    meta.tints.forEach((x, i) => { const row = { key: `tint:${i}`, label: x.label, color: x.color, edit: { kind: "tint", i } as KeyEdit }; all.push(row); if (air?.tints[i]?.some((v) => v > 0.15)) legendRows.push(row); });
    meta.lines.forEach((x, i) => { const row = { key: `lines:${i}`, label: x.label, color: x.color, edit: { kind: "lines", i } as KeyEdit }; all.push(row); legendRows.push(row); });
    if (meta.haze) { const row = { key: "haze", label: meta.haze.label, color: meta.haze.color, edit: { kind: "haze" } as KeyEdit }; all.push(row); if (haze && haze.amount > 0.05) legendRows.push(row); }
    if (meta.agents) { const row = { key: "agents", label: meta.agents, color: [250, 248, 242] as [number, number, number], edit: { kind: "agents" } as KeyEdit }; all.push(row); if (turtleCountRef.current > 0) legendRows.push(row); }
    if (rv) { const row = { key: "river", label: meta.riverLabel ?? $t("landscape3d.river"), color: WATER_COLOR, edit: { kind: "river" } as KeyEdit }; all.push(row); legendRows.push(row); }
    if (canals.length) { const row = { key: "canal", label: live.current.showArrows ? $t("landscape3d.canal_with_water_light_streaks") : $t("landscape3d.canal_with_water_light_streaks_2"), color: WATER_PALE, edit: null }; all.push(row); legendRows.push(row); }
    if (stubs.length) { const row = { key: "stub", label: $t("landscape3d.dashed_line_where_a_canal"), color: WATER_COLOR, edit: null }; all.push(row); legendRows.push(row); }
    setNaturalLegend(legendRows);
    setKeyAll(all);
    setLegend(null);
    // Names: the places the model gave, the river, and each canal at its middle.
    const ls: { text: string; px: number; py: number; kind: string; note?: string; sub?: string; place?: number; feature?: number }[] = [];
    // The model's names file, when it has one and the names are on: its river name replaces the hint's, and a canal it names is not named twice.
    const feat = namesOnMap.value && namesReadyNow.current && nameFileNow.current ? nameFileNow.current.labels : [];
    const shape = { w: size.w, h: size.h, minPxcor: size.minPxcor, maxPycor: size.maxPycor };
    const featSpots = feat.length ? placeNames(feat, wg?.canal ?? null, rvBase, shape) : [];
    // The names the file gives take the place of the model's own river and canal names whether they are shown or not, so
    // switching Names on the map off leaves no names, not the older ones.
    const fileNames = nameFileNow.current?.labels ?? [];
    const fileHasRiver = fileNames.some((l) => l.feature === "river" || l.kind === "river");
    const fileCanals = new Set(fileNames.flatMap((l) => (typeof l.feature === "number" ? [l.feature] : [])));
    nameShapes.current = featSpots.map((p) => ({
      label: p.label,
      canal: typeof p.label.feature === "number" ? p.label.feature : null,
      river: p.label.feature === "river" && p.cells
        ? cellOutline(p.cells, shape).map(([a, b, c, d]) => [a - size.minPxcor, size.maxPycor - b, c - size.minPxcor, size.maxPycor - d] as [number, number, number, number])
        : null,
    }));
    featSpots.forEach((p, i) => ls.push({ text: p.label.name, px: p.at[0] - size.minPxcor, py: size.maxPycor - p.at[1], kind: "feature", feature: i }));
    const g = georefNow.current;
    if (g && namesReadyNow.current) {
      const view = { minX: g.minX, maxX: g.maxX, minY: g.minY, maxY: g.maxY, w: size.w, h: size.h };
      meta.places.forEach((p, i) => { const [px, py] = toPatch(view, p.x, p.y); ls.push({ text: p.label, px, py, kind: "place", note: p.note ?? undefined, place: i }); });
    }
    if (namesReadyNow.current && rv && meta.riverLabel && !fileHasRiver) { const spot = riverLabelSpot(rv, size.w, canals.flatMap((c) => c.pts)); if (spot) ls.push({ text: meta.riverLabel, px: spot[0], py: spot[1], kind: "river" }); }
    // No standing notes on the water: the picture shows where water runs out. `tails` and
    // `intakes` in water.ts find those places, for a callout.
    canals.forEach((c) => {
      const name = canalNames[c.id - 1];
      if (namesReadyNow.current && name && !fileCanals.has(c.id)) { const spot = canalNameSpot(c); ls.push({ text: name, px: spot.px, py: spot.py, kind: "canal" }); }
    });
    setLabels(ls);
  }

  /**
   * The other run (Compare, or Open from the run library) at a tick, on the right-hand picture: its own colors, worn soil, dust and houses;
   * the lines and the river are the model's. With the live run's picture given (Compare), "Gray out what is the same" grays both and the
   * live picture comes back grayed.
   */
  function drawOther(tick: number, mine?: { img: { w: number; h: number; rgba: Uint8ClampedArray }; values: Float32Array; tints: Float32Array[]; k: number }) {
    const oth = otherNow.current, s2 = scene2.current;
    if (!oth || !size || !heights.current) return null;
    const k = mine?.k ?? (meta.sharp && size.w * size.h <= 40000 ? 8 : 4);
    const defs = meta.classes.get((live.current.colorVar ?? "").toLowerCase()) ?? [];
    const at = gridsAt(oth, tick);
    const cv = (live.current.colorVar ?? "").toLowerCase();
    const ov = at.grids.get(cv) ?? mine?.values ?? new Float32Array(size.w * size.h);
    const oTints = meta.tints.map((_, i) => at.grids.get(`tint-${i}`));
    const oStep = at.step !== null ? oth.frames!.steps[at.step] : null;
    const oHaze = oStep && meta.haze && oStep.haze !== null ? { amount: oStep.haze, color: meta.haze.color } : null;
    const liveAir = airNow.current;
    const lines = liveAir && liveAir.lines.length === meta.lines.length ? meta.lines.map((x, i) => ({ values: liveAir.lines[i], color: x.color })) : undefined;
    const wg = waterNow.current;
    const rvBase = wg?.river && meta.water ? riverness(wg.river, meta.riverWhere ? 0 : meta.water.above) : null;
    const rv = rvBase ? widenRiver(rvBase, size.w, size.h) : null;
    let oImg = naturalImage({ heights: heightsForDrawing(), w: size.w, h: size.h, k, classValues: ov, classes: defs, river: rv, tints: oTints.every((g) => !!g) ? meta.tints.map((x, i) => ({ values: oTints[i]!, color: x.color })) : undefined, haze: oHaze, sharp: meta.sharp, lines });
    let img = mine?.img ?? null;
    if (mine && live.current.gray) {
      const mask = sameMask([mine.values, ...mine.tints], [ov, ...oTints], size.w * size.h);
      img = grayOut(mine.img, mask, size.w, k);
      oImg = grayOut(oImg, mask, size.w, k);
    }
    if (s2) {
      s2.setNaturalLook(oImg);
      s2.setHaze(oHaze);
      s2.setRiver(rvBase, size.w, size.h, meta.riverFlow);
      const rows = at.step !== null ? oth.frames!.turtles[at.step] : null;
      s2.setMarkers(live.current.showTurtles && rows ? recordedMarkers(rows, shapeNames.current, { minPxcor: size.minPxcor, maxPycor: size.maxPycor }) : null);
    }
    return img;
  }

  function showGrid(values: Float32Array, tick?: number) {
    if (live.current.natural) { showNatural(values, tick); return; }
    if (showsPatchColors()) { scene.current?.setPatchColors(values); setLegend(null); return; }
    colorScale.current = widenScale(colorScale.current ?? scaleFor(values), values);
    scene.current?.setColors(values, colorScale.current);
    setLegend(colorScale.current);
  }

  /**
   * The turtles and links for a tick just read, kept with it for the slider. The latest agent frame has them when it is of
   * that tick. When the ticks go by faster than the frames, the host is asked; when they are slow it is not, because the
   * answer would wait for the end of the tick and hold up every other read, and a frame of the tick is on its way.
   */
  async function sampleTurtles(tick: number): Promise<Markers | null> {
    if (!m || !size || !live.current.showTurtles) return null;
    try {
      const latest = frames.agents;
      let marks: Markers;
      if (latest && frameTick(latest) === tick) marks = frameMarkers(latest, size);
      else if (running.peek() !== null && frameWatch.current.slowTicks(performance.now())) return null;
      else {
        const a = decodeAgents(await invoke<ArrayBuffer>("model_agent_state", { id: m.id }));
        marks = markersOf(a, a.links, size);
      }
      turtleSnaps.current.set(tick, marks);
      const kept = new Set(history.current.ticks());
      for (const k of [...turtleSnaps.current.keys()]) if (!kept.has(k) && k !== tick) turtleSnaps.current.delete(k);
      return marks;
    } catch (e) { setStatus($t("landscape3d.turtles_error", { error: errorText(e) })); return null; }
  }

  function showTurtlesAt(marks: Markers | null | undefined) {
    scene.current?.setMarkers(live.current.showTurtles ? marks ?? null : null);
    setTurtleCount(marks?.count ?? 0);
    turtleCountRef.current = marks?.count ?? 0;
  }

  /** The model's turtle shapes, for drawing the turtles as solids; none (spheres only) when they can't be read. */
  async function loadShapes() {
    if (!m) return;
    try {
      const defs = await invoke<ShapeDef[]>("model_turtle_shapes", { id: m.id });
      shapeNames.current = (defs ?? []).map((d) => (d as unknown as { name?: string }).name ?? "");
      scene.current?.setShapes(defs);
      scene2.current?.setShapes(defs);
    } catch { scene.current?.setShapes(null); }
  }

  /** Reads the color variable now (a tick has come), keeps it in the history and, following, shows it. */
  async function sample() {
    if (busy.current) { again.current = true; return; }
    const cv = live.current.colorVar;
    if (!cv || !heights.current) return;
    busy.current = true;
    const started = performance.now();
    try {
      const real = showsPatchColors();
      const g = await ask([real ? PATCH_COLOR_REPORTER : cv]);
      // Another variable or look was chosen meanwhile: this answer is not its color.
      if (real !== showsPatchColors() || cv !== live.current.colorVar) { busy.current = false; again.current = false; void sample(); return; }
      const t = g.ticks ?? 0;
      if (lastTick.current !== null && t < lastTick.current) history.current.clear(); // a new setup
      lastTick.current = t;
      // The colors go with the turtles: both from the tick's latest frame when there is one.
      const latest = frames.agents;
      const colors = real && latest && frameTick(latest) === t && latest.pw * latest.ph === g.n ? packPatchColors(latest.patches) : g.columns[0];
      if (!real) {
        colorScale.current = widenScale(colorScale.current ?? scaleFor(g.columns[0]), g.columns[0]);
        void reconsider(cv, g.columns[0]).catch(() => {});
      }
      if (live.current.natural && meta.water) {
        const w = meta.water;
        const vars = [meta.riverWhere ?? w.river, w.canal, w.order, w.flow];
        const asked = vars.filter((v): v is string => !!v);
        if (asked.length) {
          const wgrid = await ask(asked);
          let n = 0;
          const take = (v: string | null) => (v ? wgrid.columns[n++] : null);
          const grids: WaterGrids = { river: take(meta.riverWhere ?? w.river), canal: take(w.canal), order: take(w.order), flow: take(w.flow) };
          waterNow.current = grids;
          waterSnaps.current.set(t, grids);
          const kept = new Set([...history.current.ticks(), t]);
          for (const k of [...waterSnaps.current.keys()]) if (!kept.has(k)) waterSnaps.current.delete(k);
        }
      }
      if (live.current.natural && (meta.tints.length || meta.haze || meta.lines.length)) {
        const air: AirGrids = { tints: [], lines: [], haze: null };
        try { if (meta.tints.length) air.tints = (await ask(meta.tints.map((x) => x.reporter))).columns; } catch (e) { setStatus($t("landscape3d.tint_error", { error: errorText(e) })); }
        try { if (meta.lines.length) air.lines = (await ask(meta.lines.map((x) => x.variable))).columns; } catch (e) { setStatus($t("landscape3d.lines_error", { error: errorText(e) })); }
        try {
          if (meta.haze && m) { const r = await ipc.observe(m.id, [meta.haze.reporter]); const v = r.values[0]?.ok ? Number(r.values[0].text) : NaN; air.haze = Number.isFinite(v) ? Math.max(0, Math.min(1, v)) : null; }
        } catch { /* the haze is left out */ }
        airNow.current = air;
        airSnaps.current.set(t, air);
        const kept = new Set([...history.current.ticks(), t]);
        for (const k of [...airSnaps.current.keys()]) if (!kept.has(k)) airSnaps.current.delete(k);
      }
      let words: Awaited<ReturnType<typeof readShown>> = null;
      try { words = await readShown(); } catch { /* the title keeps its last words */ }
      // While the model runs, the grid and the title's settings are two reads: words read at another tick are not that tick's.
      if (words && words.ticks !== undefined && words.ticks !== null && words.ticks !== t) words = null;
      if (words) {
        shownSnaps.current.set(t, words);
        const kept = new Set([...history.current.ticks(), t]);
        for (const k of [...shownSnaps.current.keys()]) if (!kept.has(k)) shownSnaps.current.delete(k);
      }
      history.current.add(t, colors);
      setCount(history.current.length);
      const marks = await sampleTurtles(t);
      turtleCountRef.current = marks?.count ?? turtleCountRef.current;
      if (live.current.follow) {
        setIndex(history.current.length - 1); showGrid(colors, t);
        if (marks) showTurtlesAt(marks);
        if (words) { setShown(words.shown); setCountLines(words.counts); }
      }
      setStatus(null);
      cardCtl.refresh(); // the open card asks again, no oftener than this read does
    } catch (e) { setStatus($t("landscape3d.colors_name_error", { name: cv, error: errorText(e) })); }
    lastRead.current = { at: performance.now(), cost: performance.now() - started };
    busy.current = false;
    if (again.current) { again.current = false; void sample(); }
  }

  /**
   * The throttle: the next read waits three times as long as the last one took, so the engine spends at most
   * about a quarter of its time answering this tab; reads that come due meanwhile are one read, of the newest tick. While the page is
   * hidden nothing is read; the picture catches up when it shows again.
   */
  function sampleSoon() {
    if (readTimer.current !== undefined) return;
    const due = lastRead.current.at + sampleWait(lastRead.current.cost) - performance.now();
    const go = () => { readTimer.current = undefined; if (document.hidden) { readTimer.current = window.setTimeout(go, 250); return; } void sample(); };
    if (due <= 0 && !document.hidden) { void sample(); return; }
    readTimer.current = window.setTimeout(go, Math.max(0, due));
  }
  return { loadTerrain, buildTerrain, applyBackground, pickBackground, pickProjection, showNatural, drawOther, showGrid, showTurtlesAt, loadShapes, sample, sampleSoon };
}
