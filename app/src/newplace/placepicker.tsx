// Steps 1 and 2 of the New place page (newplace/page.tsx): the MapLibre map
// the Landscape tab uses, a box drawn on it or typed as four edges, and the patch-size slider with its gauge. The map needs
// the MapLibre package and a basemap from Settings; without them the typed edges, the slider and Build still work, because
// the summary and Create are arithmetic and local (see the empty states on `PlaceMap`).
// File › New model from a place… and the start-screen button open the page.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { addLog, settingsOpen } from "../state";
import { loadMapLibre, forgetMapLibre, type MapLibreMap, type MapLibreModule } from "../map/maplibreloader";
import { installMapOffer, type MapPackage } from "../map/maplibrelogic";
import { attributionFor, defaultBasemap, type BasemapPackage } from "../map/basemaplogic";
import { PICKER_UNDER, basemapMaxZoom, putBasemap, type BasemapChoice } from "../map/basemapload";
import {
  PATCH_MAX_M, PATCH_MIN_M, SLIDER_STEPS, boxFromCorners, boxGeoJson, formatCount, formatLength, gridGeoJson, parseEdge, patchFromSlider, sliderFromTyped,
  sizeClassWords, sizeWarning, textFromArea, worldWords, type EdgeText, type PlaceArea, type SizeClass,
} from "./placelogic";
import { anchoredWheelZoom } from "../placesearch/wheelzoom";
import { CITY_NAMES_KEY, cityLabels, cityNamesOn } from "../placesearch/cityLabels";
import { PlaceSearch } from "../placesearch/searchbox";
import { boxAround, type Place } from "../placesearch/placesearch";
import { BandBar } from "../datastep/bandbar";
import { GAUGE_MAX, GAUGE_MIN, PATCH_BANDS, gaugeScale, gaugeText } from "./logic";
import { $t } from "../i18n";

type MapState = "checking" | "ready" | "missing";
const REMEMBERED = "ls3d.basemap";
function remembered(): string | null { try { return localStorage.getItem(REMEMBERED); } catch { return null; } }
const baseName = (p: string) => p.split(/[\\/]/).pop() || p;
type LngLatEvent = { lngLat: { lng: number; lat: number }; originalEvent?: MouseEvent };

export interface PlaceMapProps {
  /** The box to draw (a valid area), or null. */
  area: PlaceArea | null;
  /** The host's snapped grid corners for that box, or null while it hasn't answered. */
  grid: [number, number][] | null;
  /** A box drawn on the map. */
  onBox: (a: PlaceArea) => void;
  /** Bumped when the user typed edges: the map moves to the box. */
  fitRequest: number;
  /** Drawing only in step 1; later steps show the box. */
  canDraw: boolean;
  /** False: the offline banner over the map. */
  online: boolean;
  onRetryOnline?: () => void;
}

/** The map side of the page. Empty states: no MapLibre, no basemap, zoomed past the basemap's detail, offline. */
export function PlaceMap(p: PlaceMapProps) {
  const host = useRef<HTMLDivElement>(null);
  const map = useRef<MapLibreMap | null>(null);
  const lib = useRef<MapLibreModule | null>(null);
  const [mapState, setMapState] = useState<MapState>("checking");
  const [mapNote, setMapNote] = useState<string | null>(null);
  const [packs, setPacks] = useState<BasemapPackage[] | null>(null);
  const [choice, setChoice] = useState<BasemapChoice>({ kind: "none" });
  const [mapReady, setMapReady] = useState(false);
  const [zoomedPast, setZoomedPast] = useState(false);
  const [drawing, setDrawing] = useState(false);
  const [cities, setCities] = useState(cityNamesOn());
  const cityLayer = useRef<{ set(on: boolean): void; remove(): void } | null>(null);

  // "Install the map" on this page: the package and the backgrounds not installed yet, in one press.
  const [offer, setOffer] = useState<ReturnType<typeof installMapOffer> | null>(null);
  const [installing, setInstalling] = useState<string | null>(null);
  async function loadOffer(): Promise<void> {
    const lib = await invoke<MapPackage>("maplibre_status").catch(() => null);
    const list = await invoke<BasemapPackage[]>("basemap_status").catch(() => [] as BasemapPackage[]);
    setOffer(installMapOffer(lib, list));
  }
  async function installMap(): Promise<void> {
    setInstalling($t("placepicker.downloading_the_map"));
    setMapNote(null);
    try {
      const lib = await invoke<MapPackage>("maplibre_status");
      if (!lib.installed) await invoke<MapPackage>("maplibre_install");
      const list = await invoke<BasemapPackage[]>("basemap_status");
      for (const b of list.filter((x) => !x.installed)) {
        setInstalling($t("maplibresettings.downloading_name", { name: b.name }));
        await invoke<BasemapPackage[]>("basemap_install", { id: b.id });
      }
      forgetMapLibre();
      await checkMap();
    } catch (e) {
      setMapNote(errorText(e));
    } finally {
      setInstalling(null);
    }
  }

  async function checkMap(): Promise<void> {
    try {
      const st = await invoke<{ installed: string | null } | null>("maplibre_status").catch(() => null);
      if (!st?.installed) { setMapState("missing"); setMapNote(null); addLog("info", "datastep map state=no-maplibre"); return; }
      lib.current = await loadMapLibre();
      setMapState("ready");
      setMapNote(null);
    } catch (e) {
      setMapState("missing");
      setMapNote(errorText(e));
    }
  }
  useEffect(() => { void checkMap(); }, []);
  useEffect(() => { if (mapState === "missing") void loadOffer(); }, [mapState]);
  // Coming back from Settings: look again, so an installed package shows at once.
  const settingsShown = !!settingsOpen.value;
  useEffect(() => { if (!settingsShown && mapState === "missing") void checkMap(); }, [settingsShown]);
  // Only once the style has loaded (mapReady): a source added before that throws "Style is not done loading".
  useEffect(() => {
    if (!settingsShown && mapState === "ready" && mapReady) {
      void invoke<BasemapPackage[]>("basemap_status").catch(() => [] as BasemapPackage[]).then((l) => {
        setPacks(l);
        if (!l.some((x) => x.installed)) addLog("info", "datastep map state=no-basemap");
        if (choice.kind === "none") { const first = defaultBasemap(l, remembered()); if (first) void applyChoice({ kind: "pkg", id: first }); }
      });
    }
  }, [settingsShown, mapState, mapReady]);

  async function applyChoice(c: BasemapChoice): Promise<void> {
    const m = map.current, ml = lib.current;
    if (!m || !ml) return;
    // Under the snapped grid, which lies under the box: both stay visible over an opaque basemap.
    const err = await putBasemap(m, ml, c, PICKER_UNDER);
    if (err) { setMapNote(err); return; }
    setMapNote(null);
    setChoice(c);
    setZoomedPast(false);
  }

  useEffect(() => {
    if (mapState !== "ready" || !host.current || !lib.current) return;
    const ml = lib.current;
    const m = new ml.Map({
      container: host.current, attributionControl: false, renderWorldCopies: false, center: [-100, 40], zoom: 1.6,
      style: { version: 8, sources: {}, layers: [{ id: "ground", type: "background", paint: { "background-color": "#dfe6ec" } }] },
    });
    map.current = m;
    const stopWheel = anchoredWheelZoom(m, host.current);
    cityLayer.current = cityLabels(m, host.current, cityNamesOn());
    m.on("error", (e) => { const msg = (e as { error?: { message?: string } } | undefined)?.error?.message; if (msg) setMapNote(msg); });
    m.on("zoom", () => { const z = basemapMaxZoom(m); setZoomedPast(z !== null && m.getZoom() > z + 0.5); });
    m.once("load", () => {
      m.addSource("grid", { type: "geojson", data: gridGeoJson(null) });
      m.addLayer({ id: "grid-line", type: "line", source: "grid", paint: { "line-color": "#0b6e99", "line-width": 1.5, "line-dasharray": [2, 2] } });
      m.addSource("box", { type: "geojson", data: boxGeoJson(null) });
      m.addLayer({ id: "box-fill", type: "fill", source: "box", paint: { "fill-color": "#d9480f", "fill-opacity": 0.18 } });
      m.addLayer({ id: "box-line", type: "line", source: "box", paint: { "line-color": "#d9480f", "line-width": 2 } });
      setMapReady(true);
      if (p.area) fitTo(p.area);
    });
    return () => { stopWheel(); cityLayer.current?.remove(); cityLayer.current = null; setMapReady(false); m.remove(); map.current = null; };
  }, [mapState]);

  const key = p.area ? `${p.area.west},${p.area.south},${p.area.east},${p.area.north}` : "";
  useEffect(() => {
    const m = map.current;
    if (!m || !mapReady) return;
    m.getSource("box")?.setData?.(boxGeoJson(p.area));
    m.getSource("grid")?.setData?.(gridGeoJson(p.grid));
  }, [mapReady, key, p.grid]);
  useEffect(() => { if (p.fitRequest && p.area) fitTo(p.area); }, [p.fitRequest]);

  function fitTo(a: PlaceArea): void {
    map.current?.fitBounds([[a.west, a.south], [a.east, a.north]], { padding: 40, duration: 0 });
  }
  /** A place picked from the search: lay a box of a sensible size around it and fly there. The box can still be drawn over or edited. */
  function flyToPlace(pl: Place): void {
    const a = boxAround(pl);
    p.onBox(a);
    setDrawing(false);
    map.current?.fitBounds([[a.west, a.south], [a.east, a.north]], { padding: 120, duration: 1200 });
  }

  // Drawing: press and drag on the map; Shift keeps the box square; Escape stops.
  useEffect(() => {
    const m = map.current;
    if (!m || !mapReady || !drawing) return;
    let start: [number, number] | null = null;
    m.dragPan.disable();
    m.getCanvas().style.cursor = "crosshair";
    const down = (e?: unknown) => { const q = (e as LngLatEvent).lngLat; start = [q.lng, q.lat]; };
    const move = (e?: unknown) => {
      if (!start) return;
      const ev = e as LngLatEvent;
      p.onBox(boxFromCorners(start, [ev.lngLat.lng, ev.lngLat.lat], !!ev.originalEvent?.shiftKey));
    };
    const up = () => { if (start) { start = null; setDrawing(false); } };
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); setDrawing(false); } };
    m.on("mousedown", down);
    m.on("mousemove", move);
    m.on("mouseup", up);
    // A release outside the map ends the box too, rather than leaving it following the mouse.
    window.addEventListener("mouseup", up);
    window.addEventListener("keydown", esc, true);
    return () => {
      m.off("mousedown", down); m.off("mousemove", move); m.off("mouseup", up);
      window.removeEventListener("mouseup", up);
      window.removeEventListener("keydown", esc, true);
      m.dragPan.enable();
      m.getCanvas().style.cursor = "";
    };
  }, [mapReady, drawing]);
  useEffect(() => { if (!p.canDraw) setDrawing(false); }, [p.canDraw]);

  async function pickFile() {
    const f = await openDialog({ multiple: false, filters: [{ name: "PMTiles archive", extensions: ["pmtiles"] }] });
    if (typeof f === "string") await applyChoice({ kind: "file", path: f });
  }

  const installed = (packs ?? []).filter((x) => x.installed);
  const credit = choice.kind === "pkg" ? attributionFor(packs ?? [], choice.id) : null;
  const noBasemap = !!packs && installed.length === 0 && choice.kind !== "file";

  return (
    <div class="np-map">
      {!p.online && (
        <div class="np-banner" role="status">
          <span><strong>{$t("placepicker.you_re_offline")}</strong> {$t("placepicker.the_world_map_works_if_it")}</span>
          {p.onRetryOnline && <button class="btn small" onClick={p.onRetryOnline}>Try again</button>}
        </div>
      )}
      {mapState === "missing" ? (
        <div class="pp-card np-nomap" role="note">
          <strong>{$t("placepicker.no_map_installed")}</strong>
          <span class="muted small">{offer?.note ?? $t("placepicker.to_pick_on_a_map_install_the_map")}</span>
          {mapNote && <span class="small pp-warn">{mapNote}</span>}
          {installing && <span class="small" role="status">{installing}</span>}
          <div style="display: flex; gap: 8px; flex-wrap: wrap">
            <button class="btn primary" disabled={!!installing} data-tour="newplace.install-map" onClick={() => void installMap()}>{offer?.label ?? $t("placepicker.install_the_map")}</button>
            <button class="btn" disabled={!!installing} onClick={() => { settingsOpen.value = "maplibre"; }}>{$t("placepicker.open_settings")}</button>
          </div>
        </div>
      ) : (
        <div class="pp-map np-mapframe">
          <div class="pp-map-bar">
            {p.canDraw && <PlaceSearch onPick={flyToPlace} disabled={!mapReady} />}
            {p.canDraw && (
              <button class="btn" aria-pressed={drawing} disabled={!mapReady} data-tour="newplace.draw" onClick={() => setDrawing(!drawing)}
                title={$t("placepicker.press_then_drag_on_the_map")}>{drawing ? "Drag on the map…" : "Draw area"}</button>
            )}
            {mapState === "ready" && (
              <label class="small ps-toggle"><input type="checkbox" checked={cities} aria-label={$t("placepicker.show_city_names_on_the_map")} onChange={(e) => {
                const v = (e.target as HTMLInputElement).checked;
                setCities(v); cityLayer.current?.set(v);
                try { localStorage.setItem(CITY_NAMES_KEY, v ? "on" : "off"); } catch { /* not remembered */ }
              }} /> {$t("placepicker.city_names")}</label>
            )}
            {mapState === "ready" && (
              <label class="small">{$t("placepicker.basemap")} <select value={choice.kind === "none" ? "none" : choice.kind === "pkg" ? `pkg:${choice.id}` : "file"} aria-label={$t("placepicker.basemap_under_the_box")}
                onChange={(e) => {
                  const v = (e.target as HTMLSelectElement).value;
                  if (v === "none") void applyChoice({ kind: "none" });
                  else if (v === "pick") void pickFile();
                  else if (v.startsWith("pkg:")) void applyChoice({ kind: "pkg", id: v.slice(4) });
                }}>
                <option value="none">{$t("placepicker.none")}</option>
                {installed.map((x) => <option value={`pkg:${x.id}`}>{x.name}</option>)}
                {choice.kind === "file" && <option value="file">{baseName(choice.path)}</option>}
                <option value="pick">A file on this computer…</option>
              </select></label>
            )}
          </div>
          <div class="pp-map-host np-map-host" ref={host} role="img" aria-label={$t("placepicker.map_for_drawing_the_area_the")} />
          {mapState === "checking" && <div class="pp-map-note" role="status">{$t("placepicker.loading_the_map")}</div>}
          {credit && <div class="pp-credit">{credit}</div>}
          {noBasemap && (
            <div class="pp-map-note" role="status">
              <strong>No world map yet.</strong> Download a basemap in Settings (Running models), or pick a file.{" "}
              <button class="link-btn" onClick={() => { settingsOpen.value = "maplibre"; }}>Open Settings</button>{" · "}
              <button class="link-btn" onClick={() => void pickFile()}>Pick a map file…</button>
            </div>
          )}
          {zoomedPast && !noBasemap && (
            <div class="pp-map-note" role="status">
              <strong>No closer detail.</strong> This map has no closer detail. Type the edges, or pick a more detailed map file from your computer (a .pmtiles file).{" "}
              <button class="link-btn" onClick={() => void pickFile()}>Pick a map file…</button>
            </div>
          )}
          {mapNote && !zoomedPast && !noBasemap && <div class="pp-map-note" role="status">{mapNote}</div>}
        </div>
      )}
    </div>
  );
}

/** Step 1's fields: the four edges, bound both ways to the box on the map. */
export function PlaceEdges(p: { edges: EdgeText; onEdges: (e: EdgeText) => void; onTyped: () => void; problem: string | null }) {
  const edge = (k: keyof EdgeText, label: string, hint: string) => (
    <label class="pp-edge">{label}
      <input type="text" inputMode="decimal" value={p.edges[k]} placeholder={hint} aria-label={`${label} edge, in degrees`} data-tour={`newplace.${k}`}
        aria-invalid={p.edges[k] !== "" && parseEdge(p.edges[k]) === null}
        onInput={(e) => { const v = (e.target as HTMLInputElement).value; p.onEdges({ ...p.edges, [k]: v }); }}
        onChange={p.onTyped} />
    </label>
  );
  return (
    <fieldset class="pp-edges">
      <legend>Edges, in degrees</legend>
      <div class="pp-edge-grid">
        <span />{edge("north", "North", "e.g. 40.20")}<span />
        {edge("west", "West", "e.g. -100.60")}<span class="pp-compass" aria-hidden="true">box</span>{edge("east", "East", "e.g. -100.40")}
        <span />{edge("south", "South", "e.g. 40.00")}<span />
      </div>
      <p class="small muted" style="margin: 4px 0 0">{$t("placepicker.west_and_south_are_negative_at")}</p>
      {p.problem && p.edges.west + p.edges.east + p.edges.south + p.edges.north !== "" && <p class="small pp-warn" role="alert" style="margin: 4px 0 0">{p.problem}</p>}
    </fieldset>
  );
}

/** the patch-size slider (30 m to 2 km) and the gauge (BandBar, good end on the left). */
export function PlaceDetail(p: {
  pos: number; onPos: (n: number) => void;
  grid: { columns: number; rows: number; patches: number } | null; klass: SizeClass;
  exact: { utmZone: number; south: boolean; areaKm2: number } | null;
}) {
  const patchSizeM = patchFromSlider(p.pos);
  // What the number box shows while it is typed in; the slider's own value when it is not.
  const [typed, setTyped] = useState<string | null>(null);
  const warning = p.grid ? sizeWarning(p.grid.patches) : null;
  const tooMany = p.klass === "too many";
  return (
    <div class="pp-detail">
      <label for="np-size"><strong>Patch size</strong></label>
      <div class="pp-size-row">
        <span class="small muted">{formatLength(PATCH_MIN_M)}</span>
        <input id="np-size" type="range" min="0" max={SLIDER_STEPS} step="1" value={p.pos} aria-valuetext={formatLength(patchSizeM)} data-tour="newplace.size"
          onInput={(e) => { setTyped(null); p.onPos(+(e.target as HTMLInputElement).value); }} />
        <span class="small muted">{formatLength(PATCH_MAX_M)}</span>
        <input class="pp-size-num" type="text" inputMode="decimal" size={5} aria-label={$t("placepicker.patch_size_in_meters")} data-tour="newplace.size-number"
          value={typed ?? String(patchSizeM)}
          onInput={(e) => { const t = (e.target as HTMLInputElement).value; setTyped(t); const n = sliderFromTyped(t); if (n !== null) p.onPos(n); }}
          onBlur={() => setTyped(null)} />
        <span class="small muted">m</span>
      </div>
      <div class="pp-count" role="status" aria-live="polite">
        {p.grid ? <>
          <span><strong>{formatCount(p.grid.patches)}</strong> patches · {worldWords(p.grid.columns, p.grid.rows, patchSizeM)}</span>
          <span class={`pp-gauge pp-${p.klass.replace(" ", "-")}`}>{sizeClassWords(p.klass)}</span>
        </> : <span class="muted">Enter an area to see how many patches it makes.</span>}
      </div>
      {p.grid && (
        <BandBar value={p.grid.patches} min={GAUGE_MIN} max={GAUGE_MAX} bands={PATCH_BANDS} scale={gaugeScale} labels label="Patch count"
          valueText={gaugeText(p.grid.patches, p.klass)} className="np-gauge" />
      )}
      {warning && <p class={`small ${tooMany ? "pp-warn" : "pp-caution"}`} role="alert" style="margin: 4px 0 0">{warning}</p>}
      {p.exact && <p class="small muted" style="margin: 4px 0 0">UTM zone {p.exact.utmZone}{p.exact.south ? " south" : " north"} · {formatCount(Math.round(p.exact.areaKm2))} km²</p>}
    </div>
  );
}

export { textFromArea };
