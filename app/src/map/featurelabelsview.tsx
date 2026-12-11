// Names on the map over the 2D view (docs/feature-labels.md): the model's own names for its canals, river and places, from
// the file its `view3d-labels` hint names. Muted at rest; pointing at one (or tabbing to it) brings it to full strength,
// outlines what it names and shows its note and source. They only read: the file, and the model's canal and river
// variables through the same patch-grid read the 3D tab uses. Nothing here changes the model, its stamp or its numbers.
import { signal } from "@preact/signals";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { model, outline, setupMark, ticks } from "../state";
import { frames } from "../view2d/frames";
import { runButtons } from "../landscape/player";
import { parsePublicMeta, riverness, type PublicMeta } from "../landscape/publicview";
import { decodeGrid, patchVariables } from "../landscape/logic";
import {
  cardSize, cardSpot, cellIndex, cellOutline, featureCells, labelSpot, markCells, nearestCell, parseFeatureLabels, worldReady, type Box,
  type FeatureLabel, type FeatureLabelFile, type GridShape,
} from "./featurelabels";

const KEY = "logos.namesOnMap";
function stored(): boolean {
  try { return localStorage.getItem(KEY) !== "off"; } catch { return true; }
}
/** Whether the names are shown, in the 2D view and the 3D tab alike; remembered on this computer. */
export const namesOnMap = signal(stored());
export function setNamesOnMap(on: boolean) {
  namesOnMap.value = on;
  try { localStorage.setItem(KEY, on ? "on" : "off"); } catch { /* kept for this session only */ }
}

/** Whether the world has been made, read from the 2D view's own frames: a tick count in its frame, or a setup press that has finished. */
export function useWorldReady(): boolean {
  const [, bump] = useState(0);
  useEffect(() => frames.subscribe(() => bump((n) => n + 1)), []);
  return worldReady(frames.agents?.ticks, setupMark.value, model.value?.id ?? null);
}

/** The model's patch variables and reporters, the names a hint may use. */
function hintNames(): string[] {
  const own = [...new Set(outline.value.filter((e) => e.kind === "variables" && e.group === "patches-own" && e.name).map((e) => e.name))];
  const vars = patchVariables(own);
  return [...vars, ...[...new Set(outline.value.filter((e) => e.kind === "reporter" && e.name).map((e) => e.name))].filter((r) => !vars.includes(r))];
}

/** The open model's hints, for the names file and the water variables. */
export function useHintMeta(): PublicMeta {
  const m = model.value;
  const names = useMemo(hintNames, [outline.value]);
  return useMemo(() => parsePublicMeta(m?.code ?? "", names), [m?.code, names.join("|")]);
}

/** The names file the open model's hint names, read from its folder; null with no hint. Read again when the hint or model changes. */
export function useFeatureLabels(meta: PublicMeta): { file: FeatureLabelFile | null; error: string | null } {
  const m = model.value;
  const [state, setState] = useState<{ file: FeatureLabelFile | null; error: string | null }>({ file: null, error: null });
  useEffect(() => {
    if (!m || !meta.labels) { setState({ file: null, error: null }); return; }
    let live = true;
    invoke<string>("model_feature_labels", { id: m.id, file: meta.labels })
      .then((text) => { if (live) setState({ file: parseFeatureLabels(text), error: null }); })
      .catch((e) => { if (live) setState({ file: null, error: errorText(e) }); });
    return () => { live = false; };
  }, [m?.id, m?.path, meta.labels]);
  return state;
}

/** The canal and river grids, for placing the names off the water and outlining what one names; read again after each setup. */
export function useWaterCells(meta: PublicMeta, shape: GridShape | null, wanted: boolean): { canal: Float32Array | null; river: Float32Array | null } {
  const m = model.value;
  const [grids, setGrids] = useState<{ canal: Float32Array | null; river: Float32Array | null }>({ canal: null, river: null });
  const t = ticks.value;
  const lastTick = useRef<number | null>(null);
  const [setups, setSetups] = useState(0);
  // A new setup (ticks back to 0 or less than before, or first set): the canals may be dug again.
  useEffect(() => {
    const was = lastTick.current;
    lastTick.current = t;
    if (t !== null && (was === null || t < was)) setSetups((n) => n + 1);
  }, [t]);
  const w = meta.water;
  const canalVar = w?.canal ?? null, riverVar = meta.riverWhere ?? w?.river ?? null;
  useEffect(() => {
    if (!m || !wanted || !shape || (!canalVar && !riverVar)) { setGrids({ canal: null, river: null }); return; }
    let live = true;
    const asked = [canalVar, riverVar].filter((v): v is string => !!v);
    invoke<ArrayBuffer>("model_patch_grid", { id: m.id, reporters: asked })
      .then((buf) => {
        if (!live) return;
        const g = decodeGrid(buf);
        if (g.n !== shape.w * shape.h) return;
        let n = 0;
        const canal = canalVar && !g.errors[n] ? g.columns[n] : null;
        if (canalVar) n++;
        let river = riverVar && !g.errors[n] ? g.columns[n] : null;
        if (river && !meta.riverWhere) river = riverness(river, w?.above ?? 0);
        setGrids({ canal, river });
      })
      .catch(() => { if (live) setGrids({ canal: null, river: null }); });
    return () => { live = false; };
  }, [m?.id, wanted, shape?.w, shape?.h, canalVar, riverVar, w?.above, setups]);
  return grids;
}

/** Where each name goes and the cell its tick points at: off the water and canals, beside what it names. */
export function placeLabels(labels: readonly FeatureLabel[], canal: Float32Array | null, river: Float32Array | null, g: GridShape, marks: Uint8Array | null = null):
  { label: FeatureLabel; at: [number, number]; toward: [number, number] | null; cells: Uint8Array | null }[] {
  let busy: Uint8Array | null = null;
  if (canal || river || marks) {
    busy = new Uint8Array(g.w * g.h);
    for (let i = 0; i < busy.length; i++) busy[i] = (canal && canal[i] > 0) || (river && river[i] >= 0.5) || (marks && marks[i]) ? 1 : 0;
  }
  return labels.map((l) => {
    const cells = featureCells(l.feature, canal, river);
    const at = labelSpot(l, busy, g);
    const toward = cells && l.feature !== "river" ? nearestCell(cells, g, at[0], at[1]) : null;
    return { label: l, at, toward, cells };
  });
}

/** The 2D view's names, over its canvas: the drawn picture is fitted inside the area keeping the world's shape. */
export function FeatureLabels({ shape }: { shape: GridShape }) {
  const meta = useHintMeta();
  const { file, error } = useFeatureLabels(meta);
  const on = namesOnMap.value;
  const has = !!file?.labels.length;
  const ready = useWorldReady();
  const water = useWaterCells(meta, shape, has && on);
  const box = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState<{ left: number; top: number; width: number; height: number } | null>(null);
  const [hover, setHover] = useState<number | null>(null);
  // The marks the model draws at setup (its turtles at step 0), so a name does not sit over a village; later steps are left
  // alone, so names stay put while turtles move.
  const [marks, setMarks] = useState<Uint8Array | null>(null);
  const marksKey = useRef("");
  useEffect(() => {
    if (!has || !on) return;
    const take = () => {
      const a = frames.agents;
      if (!a || (a.ticks !== null && a.ticks > 0)) return;
      const m = markCells(a.xcor, a.ycor, a.size, a.hidden, a.n, shape);
      let key = "";
      for (let i = 0; i < m.length; i++) if (m[i]) key += `${i},`;
      if (key !== marksKey.current) { marksKey.current = key; setMarks(key ? m : null); }
    };
    take();
    return frames.subscribe(take);
  }, [has, on, shape.w, shape.h, shape.minPxcor, shape.maxPycor]);
  useLayoutEffect(() => {
    const el = box.current?.parentElement;
    if (!el) return;
    const measure = () => {
      const W = el.clientWidth, H = el.clientHeight, a = shape.w / shape.h;
      const width = Math.min(W, H * a), height = width / a;
      setFit({ left: (W - width) / 2, top: (H - height) / 2, width, height });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [shape.w, shape.h, has]);
  const placed = useMemo(() => (file ? placeLabels(file.labels, water.canal, water.river, shape, marks) : []),
    [file, water.canal, water.river, marks, shape.w, shape.h, shape.minPxcor, shape.maxPycor]);
  if (!meta.labels) return null;
  if (error) return <div class="overlay-list names-error" role="status"><div class="overlay-error">Names on the map: {error}</div></div>;
  if (!has) return null;
  const { w, h, minPxcor, maxPycor } = shape;
  // The names, their lines and the outline wait for setup: before it the view is an empty black square. The toggle stays.
  const shown = on && ready;
  // Patch coordinates to the fitted picture, in percent: patch centers at x - minPxcor + 0.5 across w patches.
  const px = (x: number) => ((x - minPxcor + 0.5) / w) * 100;
  const py = (y: number) => ((maxPycor - y + 0.5) / h) * 100;
  const view = `${minPxcor - 0.5} ${-maxPycor - 0.5} ${w} ${h}`;
  const hv = hover !== null ? placed[hover] : null;
  return (
    <div ref={box} class="names-layer" style={fit ? { left: `${fit.left}px`, top: `${fit.top}px`, width: `${fit.width}px`, height: `${fit.height}px` } : { display: "none" }}>
      {!ready && (
        <div class="names-unset" role="status">
          <b>Not set up yet</b>
          <span>Press <b>{runButtons(model.value?.widgets ?? []).setup?.name ?? "setup"}</b> to make the world.</span>
        </div>
      )}
      {shown && (
        <svg class="names-lines" viewBox={view} preserveAspectRatio="none" aria-hidden="true">
          {placed.map((p, i) => p.toward && (
            <g key={i} class={hover === i ? "on" : hover !== null ? "dim" : ""}>
              <line class="names-tick-halo" x1={p.at[0]} y1={-p.at[1]} x2={p.toward[0]} y2={-p.toward[1]} vector-effect="non-scaling-stroke" />
              <line class="names-tick" x1={p.at[0]} y1={-p.at[1]} x2={p.toward[0]} y2={-p.toward[1]} vector-effect="non-scaling-stroke" />
            </g>
          ))}
          {hv?.cells && <Outline cells={hv.cells} shape={shape} />}
        </svg>
      )}
      {shown && placed.map((p, i) => {
        const l = p.label;
        const cls = `names-label ${l.kind === "river" ? "river" : l.kind === "canal" ? "canal" : "place"}${hover === i ? " on" : hover !== null ? " dim" : ""}`;
        return (
          <span key={i} class={cls} style={{ left: `${px(p.at[0])}%`, top: `${py(p.at[1])}%` }} tabIndex={0} role="note"
            aria-label={[l.name, l.note, l.source && `Source: ${l.source}`].filter(Boolean).join(". ")}
            onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover((x) => (x === i ? null : x))}
            onFocus={() => setHover(i)} onBlur={() => setHover((x) => (x === i ? null : x))}>
            {l.name}
          </span>
        );
      })}
      {shown && hv && (hv.label.note || hv.label.source) && fit && <NameCard p={hv} all={placed} fit={fit} shape={shape} />}
      <button class={`names-toggle${on ? "" : " off"}`} aria-pressed={on} onClick={() => setNamesOnMap(!on)}
        title={on ? "Hide the names of the canals, river and places" : "Show the names of the canals, river and places"}>
        <span class="names-switch" aria-hidden="true" />Names on the map
      </button>
    </div>
  );
}

/** The yellow outline round the cells a name names, along their outer edges. */
function Outline({ cells, shape }: { cells: Uint8Array; shape: GridShape }) {
  const d = useMemo(() => cellOutline(cells, shape).map(([a, b, c, e]) => `M${a},${-b}L${c},${-e}`).join(""), [cells, shape.w, shape.h]);
  return (
    <g class="names-outline">
      <path class="halo" d={d} vector-effect="non-scaling-stroke" />
      <path d={d} vector-effect="non-scaling-stroke" />
    </g>
  );
}

/** The note and source of the name pointed at, on the side of the name away from what it names, kept inside the picture. */
function NameCard({ p, all, fit, shape }: { p: Placed; all: readonly Placed[]; fit: { width: number; height: number }; shape: GridShape }) {
  const at = (q: Placed) => [((q.at[0] - shape.minPxcor + 0.5) / shape.w) * fit.width, ((shape.maxPycor - q.at[1] + 0.5) / shape.h) * fit.height];
  // A name's box as drawn (13 px type, a little wider for a river's italic): centered on its spot.
  const boxOf = (q: Placed): Box => { const [x, y] = at(q); const w = q.label.name.length * (q.label.kind === "river" ? 7.6 : 7) + 8; return [x - w / 2, y - 10, x + w / 2, y + 10]; };
  // Away from what it names: above the name when its feature is below it.
  const featureBelow = (() => {
    if (p.toward) return p.toward[1] < p.at[1];
    if (!p.cells) return false;
    const k = cellIndex(shape, p.at[0], p.at[1] - 2);
    return k >= 0 && p.cells[k] === 1;
  })();
  const spot = cardSpot(boxOf(p), cardSize(p.label), { w: fit.width, h: fit.height }, all.filter((q) => q !== p).map(boxOf), featureBelow);
  return (
    <div class="names-card" role="status" style={{ left: `${spot.x}px`, top: `${spot.top}px`, maxWidth: `${cardSize(p.label).w}px` }}>
      {p.label.note && <div>{p.label.note}</div>}
      {p.label.source && <small>Source: {p.label.source}</small>}
    </div>
  );
}
type Placed = ReturnType<typeof placeLabels>[number];
