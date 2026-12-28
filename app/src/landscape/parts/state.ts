import { useMemo, useRef, useState } from "preact/hooks";
import { ipc } from "../../ipc";
import { model, outline, settings, setupMark, ticks } from "../../state";
import { type RecordedRun } from "../compare";
import {
  type BackgroundKind, GridHistory, type TurtleStyle, detailOf, patchVariables, type ColorScale, type Georef, type Markers,
} from "../logic";
import { type LandscapeScene } from "../scene";
import { FrameWatch } from "../liveframes";
import { standModeOf } from "../shapes";
import { type GisFiles, type GisLayer } from "../gislayerslogic";
import { parsePublicMeta, type WorldInfo } from "../publicview";
import { type KeyEdit, type Preview } from "../../view3d/legendpanel";
import { type Canal } from "../water";
import { namesOnMap, useFeatureLabels } from "../../map/featurelabelsview";
import { worldReady, type FeatureLabel } from "../../map/featurelabels";
import { CardController, type CardState } from "../../view2d/hovercardlogic";
import { breedsOf, hasCards, parseHover, readCard } from "../../view2d/hover";
import { landMapRequest } from "../../datastep/landpanel";
import { $t } from "../../i18n";
import { type AirGrids, type WaterGrids, type ShownLine, ownPatchVariables, reporterNames, worldSize } from "./support";

/** The tab's own state: what is chosen, what is open, and the refs the drawing and the cards share. */
export function useLandscapeState() {
  const m = model.value;

  const size = worldSize();

  const names = useMemo(() => patchVariables(ownPatchVariables()), [outline.value]);

  const own = useMemo(() => ownPatchVariables(), [outline.value]);

  /** The names a hint may use: the patch variables, then the model's reporters. */
  const hintNames = useMemo(() => [...names, ...reporterNames().filter((r) => !names.includes(r))], [outline.value]);

  const [heightVar, setHeightVar] = useState<string | null>(null);

  const [colorVar, setColorVar] = useState<string | null>(null);

  const [scale, setScale] = useState(1);

  const [follow, setFollow] = useState(true);

  const [index, setIndex] = useState(0);

  const [, setCount] = useState(0);

  const [status, setStatus] = useState<string | null>(null);

  const [cells, setCells] = useState<{ drawn: number; total: number } | null>(null);

  const [legend, setLegend] = useState<ColorScale | null>(null);

  const [georef, setGeoref] = useState<Georef | null>(null);

  const hover = useRef<HTMLSpanElement>(null);

  const north = useRef<HTMLDivElement>(null);

  const bar = useRef<HTMLDivElement>(null);

  const georefNow = useRef<Georef | null>(null);

  georefNow.current = georef;

  const [bgKind, setBgKind] = useState<BackgroundKind>("none");

  const [bgOpacity, setBgOpacity] = useState(0.6);

  const [bgPath, setBgPath] = useState<string | null>(null);

  const [bgPrj, setBgPrj] = useState<string | null>(null);

  // The model's own gis vector layers.
  const [gisFiles, setGisFiles] = useState<GisFiles | null>(null);

  const [gisLayers, setGisLayers] = useState<GisLayer[]>([]);

  const [gisError, setGisError] = useState<string | null>(null);

  const [gisExtra, setGisExtra] = useState<string[]>([]);

  const [gisHidden, setGisHidden] = useState<string[]>([]);

  const [layersOpen, setLayersOpen] = useState(false);

  // The public look: natural colors, the water drawn as water, words in the legend.
  const meta = useMemo(() => parsePublicMeta(m?.code ?? "", hintNames), [m?.code, hintNames.join("|")]);

  const [look, setLook] = useState<"data" | "natural" | null>(null);

  const natural = (look ?? (meta.natural ? "natural" : "data")) === "natural";

  const [smooth, setSmooth] = useState<0 | 1 | 2>(1);

  const [animate, setAnimate] = useState(true);

  /** The natural look opens nearly straight down, like a map; this tips it to the oblique view. */
  const [tilted, setTilted] = useState(false);

  const [aboutOpen, setAboutOpen] = useState(false);

  /** Arrowheads along the canals as a layer over the flowing lines (off to begin with). */
  const [showArrows, setShowArrows] = useState(false);

  // Hover and tap cards for turtles (docs/view-hover.md): the model's `; @view-hover` lines, the card on the screen, and where it stands.
  const hoverDoc = useMemo(() => parseHover(m?.code ?? ""), [m?.code]);

  const hoverBreeds = useMemo(() => breedsOf(m?.code ?? ""), [m?.code]);

  const hoverOn = hasCards(hoverDoc, hoverBreeds, "turtle");

  /** Lines that are not understood, in the format of the names file's problems: "line N: ..., and K more". */
  const hoverProblem = hoverDoc.leftover.length ? (hoverDoc.leftover.length > 1 ? $t("landscape3d.view_hover_line_line_why", { line: hoverDoc.leftover[0].line, why: hoverDoc.leftover[0].why, more: hoverDoc.leftover.length - 1 }) : $t("landscape3d.view_hover_line_line_why_2", { line: hoverDoc.leftover[0].line, why: hoverDoc.leftover[0].why })) : null;

  const [hcard, setHcard] = useState<CardState | null>(null);

  const hcardRef = useRef<CardState | null>(null);

  const hcardEl = useRef<HTMLDivElement | null>(null);

  /** Set when the card came from a tap or the keys: a second tap on the same turtle inspects it, and the card has an Inspect button. */
  const hcardSticky = useRef(false);

  const hover3d = useRef({ doc: hoverDoc, breeds: hoverBreeds, id: m?.id });

  hover3d.current = { doc: hoverDoc, breeds: hoverBreeds, id: m?.id };

  const cardCtl = useMemo(() => new CardController({
    read: async (agent) => {
      const id = hover3d.current.id;
      if (id === undefined) return null;
      return readCard((r) => ipc.observe(id, r), hover3d.current.doc, hover3d.current.breeds, agent);
    },
    changed: (s) => { hcardRef.current = s; if (!s) hcardSticky.current = false; setHcard(s); },
  }), []);

  /** The name of the canal under the pointer (or the last tap), where to show it. */
  const [canalTip, setCanalTip] = useState<{ text: string; x: number; y: number } | null>(null);

  const canalsNow = useRef<Canal[]>([]);

  /** The natural look keeps the many controls out of sight until asked for. */
  const [more, setMore] = useState(false);

  /** The settings the model asked to have shown with the title, as they are now. */
  const [shown, setShown] = useState<ShownLine[]>([]);

  /** "12 of 40 fields watered", from the model's own reporters (read only). */
  const [countLines, setCountLines] = useState<string[]>([]);

  /** The title's settings and counts as they were at each tick read (the timeline shows a past month's words with its picture). */
  const shownSnaps = useRef(new Map<number, { shown: ShownLine[]; counts: string[]; numbers: { part: number; whole: number }[] }>());

  /** The sampling throttle: when the last read ended and what it cost, and a read waiting for its turn. */
  const lastRead = useRef({ at: 0, cost: 0 });

  const readTimer = useRef<number | undefined>(undefined);

  /** The most water seen in any canal so far, so a dry year's canals are drawn thinner than a wet year's, not rescaled to look the same. */
  const flowSeen = useRef(0);

  const [info, setInfo] = useState<WorldInfo | null>(null);

  const [canalNames, setCanalNames] = useState<string[]>([]);

  const [naturalLegend, setNaturalLegend] = useState<{ key: string; label: string; color: [number, number, number]; cls?: { variable: string; value: number }; edit: KeyEdit | null }[]>([]);

  /** Every line the key can have (also those not on it now, such as the dust in a month without any), for the panel's Colors tab. */
  const [keyAll, setKeyAll] = useState<{ key: string; label: string; color: [number, number, number]; cls?: { variable: string; value: number }; edit: KeyEdit | null }[]>([]);

  /** A name being typed in the panel, shown on the map at once; the label whose card is open, lit on the map. */
  const [preview, setPreview] = useState<Preview>(null);

  const [litPlace, setLitPlace] = useState<number | null>(null);

  /** The Legend and labels panel, a label being placed by a click on the map, and the key entry whose row to open. */
  const [panelOpen, setPanelOpen] = useState(false);

  const [placing, setPlacing] = useState(false);

  /** The patch variable whose kind a click on the map should name (the panel's "Click the map" button), or null. */
  const [picking, setPicking] = useState<string | null>(null);

  const [panelFocus, setPanelFocus] = useState<{ variable: string; value: number } | { key: string } | null>(null);

  const [labels, setLabels] = useState<{ text: string; px: number; py: number; kind: string; note?: string; sub?: string; place?: number; feature?: number }[]>([]);

  // Names on the map (docs/feature-labels.md): the model's own names file, the one pointed at, and its outline drawn each frame.
  const nameFile = useFeatureLabels(meta);

  // Read by the drawing, which a long-lived per-step callback may call from an earlier render: the file as it is now.
  const nameFileNow = useRef(nameFile.file);

  nameFileNow.current = nameFile.file;

  // Names wait for the world: a tick count, or a finished setup press (a model with no reset-ticks has no count).
  const namesReady = worldReady(ticks.value, setupMark.value, m?.id ?? null);

  const namesReadyNow = useRef(namesReady);

  namesReadyNow.current = namesReady;

  const namesOn = namesOnMap.value;

  const namesShown = namesOn && namesReady;

  const [nameHover, setNameHover] = useState<number | null>(null);

  const nameHoverRef = useRef<number | null>(null);

  nameHoverRef.current = nameHover;

  /** Each shown name's label and what its outline follows: a canal's path, or the river's edge (segments in the grid's coordinates). */
  const nameShapes = useRef<{ label: FeatureLabel; canal: number | null; river: [number, number, number, number][] | null }[]>([]);

  const nameLine = useRef<SVGPathElement>(null);

  const nameLineHalo = useRef<SVGPathElement>(null);

  const [nameCard, setNameCard] = useState<{ i: number; x: number; y: number; up: boolean; w: number } | null>(null);

  const labelEls = useRef<(HTMLDivElement | null)[]>([]);

  const scaleTouched = useRef(false);

  const waterSnaps = useRef(new Map<number, WaterGrids>());

  const waterNow = useRef<WaterGrids | null>(null);

  /** What the model's tint and haze hints read (worn soil, dust in the air), by tick, and the latest. */
  const airSnaps = useRef(new Map<number, AirGrids>());

  const airNow = useRef<AirGrids | null>(null);

  const drawHeights = useRef<{ raw: Float32Array; smooth: number; out: Float32Array } | null>(null);

  /** The world's coordinate system file: the one the user picked, else the one the model loads. */
  const worldPrj = bgPrj ?? gisFiles?.coordinateSystem ?? null;

  const [bgNote, setBgNote] = useState<string | null>(null);

  const bgSeq = useRef(0);

  const [showTurtles, setShowTurtles] = useState(true);

  const [turtleStyle, setTurtleStyle] = useState<TurtleStyle>("shapes");

  const stand = standModeOf(settings.value.landscapeStand);

  const counts = useRef<HTMLSpanElement>(null);

  const [mapOn, setMapOn] = useState(false);

  const [mapInstalled, setMapInstalled] = useState(false);

  const [turtleCount, setTurtleCount] = useState(0);

  /** The same count, for the key (which is built outside a render). */
  const turtleCountRef = useRef(0);

  const [, redraw] = useState(0);

  const detail = detailOf(settings.value.landscapeDetail);

  const host = useRef<HTMLDivElement>(null);

  const scene = useRef<LandscapeScene | null>(null);

  const heights = useRef<Float32Array | null>(null);

  const colorScale = useRef<ColorScale | null>(null);

  const history = useRef(new GridHistory());

  const busy = useRef(false);

  const again = useRef(false);

  const step = useRef(1);

  const lastTick = useRef<number | null>(null);

  const turtleSnaps = useRef(new Map<number, Markers>());

  /** Counts terrain reads, so a slow earlier one (before a setup) can't replace a later one. */
  const terrainSeq = useRef(0);

  /** A recording the model ships (a usual year), loaded for display beside the live run; nothing is rerun. */
  const [showRef, setShowRef] = useState(false);

  const [refInfo, setRefInfo] = useState<{ label: string; settings: Record<string, number>; counts: { label: string; part: number; whole: number }[] } | null>(null);

  const refGrids = useRef<Map<string, Float32Array> | null>(null);

  const [refNote, setRefNote] = useState<string | null>(null);

  /** Keep this run: the kept run's name once kept, busy while it is made again, and what it said. The run library's panel. */
  const [kept, setKept] = useState<{ name: string; folder: string } | null>(null);

  const [keepBusy, setKeepBusy] = useState(false);

  /** The run kept last, tagged "Just kept" in the run library (also after setup starts a new run). */
  const [lastKept, setLastKept] = useState<string | null>(null);

  const [keepSaid, setKeepSaid] = useState<{ ok: boolean; text: string } | null>(null);

  const [libraryOpen, setLibraryOpen] = useState(false);

  /** Where the run library was opened from (Compare makes choosing a run the point), how many kept runs there are, and a number that reads it again. */
  const [libraryFrom, setLibraryFrom] = useState<"toolbar" | "compare">("toolbar");

  const [keptCount, setKeptCount] = useState(0);

  const [libraryRefresh, setLibraryRefresh] = useState(0);

  /** Open from the run library: the other run alone, as it was, with the timeline over its own steps. */
  const [solo, setSolo] = useState(false);

  const [soloTick, setSoloTick] = useState(0);

  const [playerNote, setPlayerNote] = useState<string | null>(null);

  /** Compare side by side: the other run (read from its folder), whether the split is on, and "Gray out what is the same in both". */
  const [other, setOther] = useState<RecordedRun | null>(null);

  const otherNow = useRef<RecordedRun | null>(null);

  otherNow.current = other;

  const [comparing, setComparing] = useState(false);

  const [gray, setGray] = useState(false);

  // The Data panel's "Open the map" asks this tab to show its map.
  const mapAsked = useRef(landMapRequest.peek());

  const host2 = useRef<HTMLDivElement>(null);

  const scene2 = useRef<LandscapeScene | null>(null);

  const shapeNames = useRef<string[]>([]);

  /** The tick both sides show now, and the other side's labels (placed by its own camera, which is the same). */
  const shownTickNow = useRef<number | null>(null);

  const labelEls2 = useRef<(HTMLDivElement | null)[]>([]);

  const live = useRef({ heightVar, colorVar, follow, scale, detail, showTurtles, bgKind, bgOpacity, bgPath, bgPrj, natural, smooth, animate, showRef, showArrows, comparing, gray, solo });

  live.current = { heightVar, colorVar, follow, scale, detail, showTurtles, bgKind, bgOpacity, bgPath, bgPrj, natural, smooth, animate, showRef, showArrows, comparing, gray, solo };

  const soloTickNow = useRef(soloTick);

  soloTickNow.current = soloTick;

  const firstFor = useRef<number | null>(null);

  /** The height and color the view chose by itself (null where the model or the user chose), and the variables it passes over. */
  const chosen = useRef<{ height: string | null; color: string | null; unfit: Set<string> }>({ height: null, color: null, unfit: new Set() });

  /** How many patches without a value each chosen variable had when it was last looked into. */
  const noDataSeen = useRef(new Map<string, number>());

  const frameWatch = useRef(new FrameWatch());

  const cardFrame = useRef(0);

  const cardLast = useRef<{ e: PointerEvent; x: number; y: number } | null>(null);

  // A click on a marker (not the end of a drag) inspects that turtle.
  const down = useRef<[number, number] | null>(null);

  /** Keys on the picture: `]` and `[` step through the turtles that have cards (nearest the middle first, up to 50), Enter inspects, Esc clears. */
  const cardStep = useRef(-1);

  /** The recording the reference line names, and whether it matches the saved model; read again when the panel opens, the hint changes or a recording is made. */
  const [refStatus, setRefStatus] = useState<{ found: boolean; stale: boolean; unsaved: boolean } | null>(null);
  return { m, size, names, own, hintNames, heightVar, setHeightVar, colorVar, setColorVar, scale, setScale, follow, setFollow, index, setIndex, setCount, status, setStatus, cells, setCells, legend, setLegend, georef, setGeoref, hover, north, bar, georefNow, bgKind, setBgKind, bgOpacity, setBgOpacity, bgPath, setBgPath, bgPrj, setBgPrj, gisFiles, setGisFiles, gisLayers, setGisLayers, gisError, setGisError, gisExtra, setGisExtra, gisHidden, setGisHidden, layersOpen, setLayersOpen, meta, setLook, natural, smooth, setSmooth, animate, setAnimate, tilted, setTilted, aboutOpen, setAboutOpen, showArrows, setShowArrows, hoverOn, hoverProblem, hcard, hcardRef, hcardEl, hcardSticky, cardCtl, canalTip, setCanalTip, canalsNow, more, setMore, shown, setShown, countLines, setCountLines, shownSnaps, lastRead, readTimer, flowSeen, info, setInfo, canalNames, setCanalNames, naturalLegend, setNaturalLegend, keyAll, setKeyAll, preview, setPreview, litPlace, setLitPlace, panelOpen, setPanelOpen, placing, setPlacing, picking, setPicking, panelFocus, setPanelFocus, labels, setLabels, nameFile, nameFileNow, namesReady, namesReadyNow, namesOn, namesShown, nameHover, setNameHover, nameHoverRef, nameShapes, nameLine, nameLineHalo, nameCard, setNameCard, labelEls, scaleTouched, waterSnaps, waterNow, airSnaps, airNow, drawHeights, worldPrj, bgNote, setBgNote, bgSeq, showTurtles, setShowTurtles, turtleStyle, setTurtleStyle, stand, counts, mapOn, setMapOn, mapInstalled, setMapInstalled, turtleCount, setTurtleCount, turtleCountRef, redraw, detail, host, scene, heights, colorScale, history, busy, again, step, lastTick, turtleSnaps, terrainSeq, showRef, setShowRef, refInfo, setRefInfo, refGrids, refNote, setRefNote, kept, setKept, keepBusy, setKeepBusy, lastKept, setLastKept, keepSaid, setKeepSaid, libraryOpen, setLibraryOpen, libraryFrom, setLibraryFrom, keptCount, setKeptCount, libraryRefresh, setLibraryRefresh, solo, setSolo, soloTick, setSoloTick, playerNote, setPlayerNote, other, setOther, otherNow, comparing, setComparing, gray, setGray, mapAsked, host2, scene2, shapeNames, shownTickNow, labelEls2, live, soloTickNow, firstFor, chosen, noDataSeen, frameWatch, cardFrame, cardLast, down, cardStep, refStatus, setRefStatus };
}
