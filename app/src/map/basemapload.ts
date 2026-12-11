// Puts a basemap (a downloaded package or a picked .pmtiles file) under a MapLibre map's own layers, or takes it
// away. Shared by the Landscape tab's map and the place picker. Nothing is fetched from the network: every tile
// is read from this computer through the host.

import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { osmLayers, tileKind } from "./basemaplogic";
import type { MapLibreMap, MapLibreModule } from "./maplibreloader";
import { PMTiles } from "./pmtiles";

/** What a map draws under its own layers: nothing, a downloaded package, or a file the user picked. */
export type BasemapChoice = { kind: "none" } | { kind: "pkg"; id: string } | { kind: "file"; path: string };

/** Each map's own tile scheme and archive: the Landscape map and the place picker can be open at once, with
 *  different basemaps, and neither's choice reaches the other's tiles. */
interface MapBasemap { scheme: string; archive: PMTiles | null }
const perMap = new WeakMap<MapLibreMap, MapBasemap>();
let schemes = 0;

/** The deepest zoom `m`'s basemap has tiles for, or null with none. */
export function basemapMaxZoom(m: MapLibreMap): number | null {
  const a = perMap.get(m)?.archive;
  return a ? a.header.maxZoom : null;
}

/** The place picker's own layers, bottom first; its basemap goes under the first of them (the box and the snapped
 *  grid must stay visible over an opaque basemap). */
export const PICKER_UNDER = ["grid-line", "box-fill", "box-line"] as const;

/** The layer a basemap goes under on `m`: the first of `under` the map has, else on top. */
export function basemapBefore(m: Pick<MapLibreMap, "getLayer">, under: readonly string[]): string | undefined {
  return under.find((id) => !!m.getLayer(id));
}

/** Replaces the basemap on `m` with `c`, under the first of `under` the map has (the Landscape map's "patches",
 *  the picker's grid and box). Answers null when it worked, else the words for what went wrong. */
export async function putBasemap(m: MapLibreMap, ml: MapLibreModule, c: BasemapChoice, under: readonly string[] = ["patches"]): Promise<string | null> {
  for (const l of ["basemap", ...osmLayers("basemap").map((x) => String(x.id))]) if (m.getLayer(l)) m.removeLayer(l);
  if (m.getSource("basemap")) m.removeSource("basemap");
  let own = perMap.get(m);
  if (own) own.archive = null;
  if (c.kind === "none") return null;
  try {
    const read = c.kind === "pkg"
      ? (offset: number, length: number) => invoke<ArrayBuffer>("basemap_read", { id: c.id, offset, length }).then((b) => new Uint8Array(b))
      : (offset: number, length: number) => invoke<ArrayBuffer>("pmtiles_read", { path: c.path, offset, length }).then((b) => new Uint8Array(b));
    const pm = await PMTiles.open(read);
    const kind = tileKind(pm.header.tileType);
    if (!kind) return "This archive's tiles aren't a kind the map draws (png, jpeg, webp or vector tiles).";
    if (!own) {
      const entry: MapBasemap = { scheme: `logospm${++schemes}`, archive: null };
      ml.addProtocol(entry.scheme, async (params) => {
        const [z, x, y] = params.url.slice(entry.scheme.length + 3).split("/").map(Number);
        const tile = entry.archive ? await entry.archive.tile(z, x, y) : null;
        if (!tile) throw new Error("no tile");
        return { data: tile };
      });
      perMap.set(m, entry);
      own = entry;
    }
    own.archive = pm;
    const before = basemapBefore(m, under);
    const tiles = [`${own.scheme}://{z}/{x}/{y}`];
    if (kind === "raster") {
      m.addSource("basemap", { type: "raster", tiles, tileSize: 256, minzoom: pm.header.minZoom, maxzoom: pm.header.maxZoom });
      m.addLayer({ id: "basemap", type: "raster", source: "basemap" }, before);
    } else {
      m.addSource("basemap", { type: "vector", tiles, minzoom: pm.header.minZoom, maxzoom: pm.header.maxZoom });
      for (const layer of osmLayers("basemap")) m.addLayer(layer, before);
    }
    return null;
  } catch (e) { return errorText(e); }
}
