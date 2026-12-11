// The optional world basemaps: what Settings says about them, which one the map
// uses, what it must show as credit, and the style that draws the OpenStreetMap vector tiles. Pure logic,
// so it runs under node's test runner.

import { formatBytes, hostOf } from "./maplibrelogic";

/** What the host reports for each package (`basemap_pkg::Status`, crates/logos-app/src/basemap_pkg.rs). */
export interface BasemapPackage {
  id: string;
  name: string;
  url: string;
  size: number;
  sha256: string;
  license: string;
  attribution: string;
  kind: "raster" | "vector";
  maxZoom: number;
  source: string;
  installed: boolean;
}

/** What will be downloaded, before the user presses the button. */
export function packageOffer(p: BasemapPackage): string {
  return `${p.name}: ${p.source}. ${p.kind === "vector" ? "Vector" : "Raster"} tiles to zoom ${p.maxZoom}, ${formatBytes(p.size)}, `
    + `${p.license}. Downloaded from the public logos-maps repository on GitHub (${hostOf(p.url)}) and checked against a fixed SHA-256 before it is installed. `
    + `The map shows "${p.attribution}" while it is used.`;
}

/** The basemap the map starts with: the one chosen last if it is installed, else the relief, else the street map, else none. */
export function defaultBasemap(packages: BasemapPackage[], chosen: string | null): string | null {
  const have = packages.filter((p) => p.installed);
  if (chosen && have.some((p) => p.id === chosen)) return chosen;
  return (have.find((p) => p.id === "relief") ?? have[0])?.id ?? null;
}

/** The credit the map shows for a basemap: a package's own text, a picked file none, no basemap none. */
export function attributionFor(packages: BasemapPackage[], id: string | null): string | null {
  return (id && packages.find((p) => p.id === id)?.attribution) || null;
}

/** The tile kinds the map can draw, from the archive's tile type (1 vector, 2 png, 3 jpeg, 4 webp). */
export function tileKind(tileType: number): "vector" | "raster" | null {
  if (tileType === 1) return "vector";
  return tileType >= 2 && tileType <= 4 ? "raster" : null;
}

type Layer = Record<string, unknown>;

/**
 * Layers that draw Protomaps' OpenStreetMap vector tiles (layer names as in the Protomaps basemap schema:
 * earth, landcover, landuse, water, roads, boundaries) in the pale colors of the relief. Fills and lines
 * only: nothing here needs glyphs or sprites. `source` is the vector source's id.
 */
export function osmLayers(source: string): Layer[] {
  const kind = ["get", "kind"];
  return [
    { id: "osm-earth", type: "fill", source, "source-layer": "earth", paint: { "fill-color": "#efece4" } },
    {
      id: "osm-landcover", type: "fill", source, "source-layer": "landcover",
      paint: { "fill-color": ["match", kind, "forest", "#cfe0c3", "grassland", "#e2ecd0", "scrub", "#dde6c9", "farmland", "#ece9d0", "barren", "#e9e0d0", "urban_area", "#e4e0dc", "glacier", "#f7fbfc", "#e9ecdf"], "fill-opacity": 0.9 },
    },
    { id: "osm-landuse", type: "fill", source, "source-layer": "landuse", minzoom: 5, paint: { "fill-color": "#ddd8cf", "fill-opacity": 0.5 } },
    { id: "osm-water", type: "fill", source, "source-layer": "water", paint: { "fill-color": "#a9cfe8" } },
    { id: "osm-roads", type: "line", source, "source-layer": "roads", minzoom: 5, paint: { "line-color": "#c7a76a", "line-width": ["interpolate", ["linear"], ["zoom"], 5, 0.4, 8, 1.2] } },
    {
      id: "osm-boundaries", type: "line", source, "source-layer": "boundaries",
      paint: { "line-color": "#8a7aa0", "line-width": ["interpolate", ["linear"], ["zoom"], 0, 0.4, 6, 1.4], "line-dasharray": [3, 2] },
    },
  ];
}

/** The source layers the style reads, for checking an archive has them. */
export const OSM_SOURCE_LAYERS = ["earth", "landcover", "landuse", "water", "roads", "boundaries"];
