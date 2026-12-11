import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { errorText } from "../../ipc";
import { layerColor, toPatchGeometry, type GisLayer } from "../gislayerslogic";
import { landMapRequest } from "../../datastep/landpanel";
import { $t } from "../../i18n";
import { type S8 } from "./context";

/** The model's own GIS vector layers, read in the world's coordinates, and the map behind the picture. */
export function useGisLayers(c: Pick<S8,
  "size" | "setStatus" | "georef" | "gisFiles" | "gisLayers" | "setGisLayers" | "setGisError" | "gisExtra" | "setGisExtra" | "gisHidden" |
  "worldPrj" | "mapOn" | "setMapOn" | "mapInstalled" | "setMapInstalled" | "scene" | "mapAsked">) {
  const {
    size, setStatus, georef, gisFiles, gisLayers, setGisLayers, setGisError, gisExtra, setGisExtra, gisHidden, worldPrj, mapOn, setMapOn,
    mapInstalled, setMapInstalled, scene, mapAsked
  } = c;
  useEffect(() => {
    if (landMapRequest.value === mapAsked.current) return;
    mapAsked.current = landMapRequest.value;
    if (georef && mapInstalled) setMapOn(true);
    else setStatus($t("landscape3d.no_map_installed_to_see"));
  }, [landMapRequest.value]);

  // Read each vector file in the world's coordinates; a failure names the file and keeps the rest out of the way.
  useEffect(() => {
    const paths = [...(gisFiles?.files.filter((f) => f.kind === "vector" && f.exists).map((f) => f.path) ?? []), ...gisExtra];
    if (!georef || paths.length === 0) { setGisLayers([]); return; }
    let gone = false;
    void invoke<Omit<GisLayer, "visible" | "color">[]>("landscape_vectors", { paths: [...new Set(paths)], worldPrj, lonlat: false, geographic: georef.geographic })
      .then((ls) => { if (!gone) { setGisError(null); setGisLayers(ls.map((l, i) => ({ ...l, visible: true, color: layerColor(i) }))); } })
      .catch((e) => { if (!gone) { setGisLayers([]); setGisError(errorText(e)); } });
    return () => { gone = true; };
  }, [gisFiles, gisExtra.join("|"), georef, worldPrj]);

  const shownLayers = gisLayers.map((l) => ({ ...l, visible: !gisHidden.includes(l.path) }));

  useEffect(() => {
    const s = scene.current;
    if (!s) return;
    if (!georef || !size) { s.setGisLayers([]); return; }
    const view = { minX: georef.minX, maxX: georef.maxX, minY: georef.minY, maxY: georef.maxY, w: size.w, h: size.h };
    s.setGisLayers(shownLayers.filter((l) => l.visible).map((l) => ({ color: l.color, geometry: toPatchGeometry(l.geojson, view) })));
  }, [gisLayers, gisHidden.join("|"), georef, scene.current]);

  async function addGisFile() {
    const p = (window as unknown as { __ls3dPickGis?: string }).__ls3dPickGis
      ?? await openDialog({ multiple: false, filters: [{ name: $t("landscape3d.vector_data"), extensions: ["shp", "geojson", "json"] }] });
    if (typeof p === "string") setGisExtra((x) => (x.includes(p) ? x : [...x, p]));
  }

  useEffect(() => { void invoke<{ installed: string | null }>("maplibre_status").then((p) => setMapInstalled(!!p.installed)).catch(() => setMapInstalled(false)); }, [mapOn]);
  return { shownLayers, addGisFile };
}
