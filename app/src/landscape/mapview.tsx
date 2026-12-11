// The optional map for the Landscape tab: MapLibre, loaded from the package the
// user installed in Settings, shows the world's patch colors in their real place, over a basemap: one of the
// downloadable ones from Settings (world relief, OpenStreetMap vector tiles), or a .pmtiles file the user picks,
// which overrides them. Nothing is fetched from the network here: every tile is read from this computer.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { attributionFor, defaultBasemap, type BasemapPackage } from "../map/basemaplogic";
import { putBasemap, type BasemapChoice } from "../map/basemapload";
import { loadMapLibre, type MapLibreMap, type MapLibreModule } from "../map/maplibreloader";
import { mapLayerSpecs, type GisLayer } from "./gislayerslogic";

export interface MapProps {
  /** The world as [min x, max x, min y, max y] in its own coordinates. */
  world: [number, number, number, number];
  geographic: boolean;
  /** The world's .prj file, when the user picked one. */
  worldPrj: string | null;
  /** The patch colors as a PNG at a blob URL. */
  patchImage: () => Promise<string | null>;
  /** The model's own gis layers, with what shows and in which color; the map reads each file in longitude and latitude. */
  gis?: { path: string; name: string; kind: GisLayer["kind"]; color: string; visible: boolean }[];
  onClose: () => void;
}

const baseName = (p: string) => p.split(/[\\/]/).pop() || p;

type Choice = BasemapChoice;

const REMEMBERED = "ls3d.basemap";
function remembered(): string | null { try { return localStorage.getItem(REMEMBERED); } catch { return null; } }
function remember(v: string): void { try { localStorage.setItem(REMEMBERED, v); } catch { /* not kept */ } }

export function LandscapeMap({ world, geographic, worldPrj, patchImage, gis = [], onClose }: MapProps) {
  const host = useRef<HTMLDivElement>(null);
  const map = useRef<MapLibreMap | null>(null);
  const lib = useRef<MapLibreModule | null>(null);
  const [status, setStatus] = useState<string | null>("Loading the map…");
  const [packs, setPacks] = useState<BasemapPackage[]>([]);
  const [choice, setChoice] = useState<Choice>({ kind: "none" });
  const [opacity, setOpacity] = useState(0.75);
  const corners = useRef<[number, number][] | null>(null);
  const packsRef = useRef<BasemapPackage[]>([]);
  const gisRef = useRef(gis);
  gisRef.current = gis;
  const gisIds = useRef<string[]>([]);

  /** Puts a basemap under the patch colors (replacing the one there), or takes it away. */
  async function applyChoice(c: Choice): Promise<void> {
    const m = map.current, ml = lib.current;
    if (!m || !ml) return;
    const err = await putBasemap(m, ml, c);
    if (err) { setStatus(err); return; }
    setChoice(c);
    setStatus(null);
  }

  useEffect(() => {
    let gone = false;
    (async () => {
      const ml = await loadMapLibre();
      if (gone || !host.current) return;
      lib.current = ml;
      const list = await invoke<BasemapPackage[]>("basemap_status").catch(() => [] as BasemapPackage[]);
      packsRef.current = list;
      setPacks(list);
      // A map stops at the Mercator limits: a world that reaches past them (a globe padded by half a patch) is cut there.
      corners.current = (await invoke<[number, number][]>("landscape_lonlat", { world, worldPrj, geographic }))
        .map(([lon, lat]) => [Math.max(-180, Math.min(180, lon)), Math.max(-85.0511, Math.min(85.0511, lat))]);
      if (gone || !host.current) return;
      const m = new ml.Map({
        container: host.current, attributionControl: false, renderWorldCopies: false,
        style: { version: 8, sources: {}, layers: [{ id: "ground", type: "background", paint: { "background-color": "#dfe6ec" } }] },
      });
      map.current = m;
      m.on("error", (e) => { const msg = (e as { error?: { message?: string } } | undefined)?.error?.message; if (msg) setStatus(msg); });
      m.once("load", async () => {
        const url = await patchImage();
        if (!url || !corners.current) { setStatus("There are no patch colors to show yet."); return; }
        m.addSource("patches", { type: "image", url, coordinates: corners.current });
        m.addLayer({ id: "patches", type: "raster", source: "patches", paint: { "raster-opacity": opacityRef.current, "raster-resampling": "nearest" } });
        const xs = corners.current.map((c) => c[0]), ys = corners.current.map((c) => c[1]);
        m.fitBounds([[Math.min(...xs), Math.min(...ys)], [Math.max(...xs), Math.max(...ys)]], { padding: 30, duration: 0 });
        const first = defaultBasemap(packsRef.current, remembered());
        if (first) await applyChoice({ kind: "pkg", id: first }); else setStatus(null);
        await addGis(m);
      });
    })().catch((e) => setStatus(errorText(e)));
    return () => { gone = true; map.current?.remove(); map.current = null; };
  }, [world.join(","), worldPrj, geographic]);

  /** Draws the model's gis layers, read in longitude and latitude, above everything else. */
  async function addGis(m: MapLibreMap): Promise<void> {
    const list = gisRef.current;
    if (!list.length) return;
    try {
      const ls = await invoke<{ geojson: unknown }[]>("landscape_vectors", { paths: list.map((g) => g.path), worldPrj, lonlat: true, geographic });
      gisIds.current = [];
      ls.forEach((l, i) => {
        const g = list[i];
        if (!g) return;
        const source = `gis-${i}`;
        m.addSource(source, { type: "geojson", data: l.geojson });
        for (const spec of mapLayerSpecs(g, source, g.visible)) { m.addLayer(spec); gisIds.current.push(String(spec.id)); }
      });
    } catch (e) { setStatus(errorText(e)); }
  }
  useEffect(() => {
    const m = map.current;
    if (!m) return;
    gis.forEach((g, i) => {
      for (const id of [`gis-${i}-fill`, `gis-${i}-line`, `gis-${i}-point`]) {
        try { if (m.getLayer(id)) m.setLayoutProperty(id, "visibility", g.visible ? "visible" : "none"); } catch { /* not added yet */ }
      }
    });
  }, [gis.map((g) => `${g.path}:${g.visible}`).join("|")]);

  const opacityRef = useRef(opacity);
  opacityRef.current = opacity;
  useEffect(() => { try { map.current?.setPaintProperty("patches", "raster-opacity", opacity); } catch { /* not added yet */ } }, [opacity]);

  async function pickFile() {
    // `__ls3dPickPm` is a seam for the DevTools checks, which can't answer a native dialog.
    const p = (window as unknown as { __ls3dPickPm?: string }).__ls3dPickPm ?? await openDialog({ multiple: false, filters: [{ name: "PMTiles archive", extensions: ["pmtiles"] }] });
    if (typeof p === "string") await applyChoice({ kind: "file", path: p });
  }

  const value = choice.kind === "none" ? "none" : choice.kind === "pkg" ? `pkg:${choice.id}` : "file";
  const installed = packs.filter((p) => p.installed);
  const credit = choice.kind === "pkg" ? attributionFor(packs, choice.id) : null;

  return (
    <div class="ls3d-map">
      <div class="ls3d-map-bar">
        <b>Map</b>
        <label>Basemap <select value={value} aria-label="Basemap under the patch colors" onChange={(e) => {
          const v = (e.target as HTMLSelectElement).value;
          if (v === "none") void applyChoice({ kind: "none" });
          else if (v === "pick") void pickFile();
          else if (v.startsWith("pkg:")) { remember(v.slice(4)); void applyChoice({ kind: "pkg", id: v.slice(4) }); }
        }}>
          <option value="none">None</option>
          {installed.map((p) => <option value={`pkg:${p.id}`}>{p.name}</option>)}
          {choice.kind === "file" && <option value="file">{baseName(choice.path)}</option>}
          <option value="pick">A file on this computer…</option>
        </select></label>
        {installed.length === 0 && choice.kind !== "file" && <span class="ls3d-hint">Download a basemap in Settings (Running models), or pick a file.</span>}
        <label>Patch colors <input type="range" min="0" max="1" step="0.05" value={opacity} aria-label="Patch color opacity on the map"
          onInput={(e) => setOpacity(+(e.target as HTMLInputElement).value)} /></label>
        <span class="spacer" />
        <button onClick={onClose}>Back to 3D</button>
      </div>
      <div class="ls3d-map-host" ref={host} />
      {credit && <div class="ls3d-map-credit">{credit}</div>}
      {status && <div class="ls3d-status" role="status">{status}</div>}
    </div>
  );
}
