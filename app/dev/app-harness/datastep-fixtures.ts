// Worlds for the data panel's harness and tests, in the widened `landscape_world_info` shape. They exist only here:
// the app never shows a made-up layer as a place's own. The Dust Bowl one follows the Dust Bowl real-place example's logos.toml
// (22 layer tables plus the 2017 wind variant; recorded scores relief 0.95, soils 0.85, wind 0.69; no layer carries its own
// era, so each is held for the world's 1935). Pure: no location, no Tauri, so tests can import it.

import type { LayerInfoWide, WorldInfoWide } from "../../src/datastep/types";

const layer = (name: string, kind: string, group: string, file: string, confidence: number | null, over: Partial<LayerInfoWide> = {}): LayerInfoWide => ({
  name, kind, group, era: null, file, basis: "observed", confidence, description: null, usedByModel: true, variants: [], source: null, license: null, span: null, ...over,
});

const SOIL_SRC = "Soils from SSURGO (USDA NRCS)";
const SOILS = ["soil-weg", "soil-wei", "capability", "soil-depth-cm", "soil-density", "soil-awc", "sand", "silt", "clay", "organic-matter", "caco3", "sub-sand", "sub-silt", "sub-clay", "sub-organic-matter", "sub-caco3"];

export const DUSTBOWL_WORLD: WorldInfoWide = {
  name: "Morton County, Kansas, in the 1930s",
  era: 1935,
  eraLabel: "the 1930s",
  eraSet: "as-it-was",
  eraSets: { "as-it-was": { weather: 1935 }, "land-1935-weather-2017": { weather: 2017 } },
  groups: {
    land: ["relief", "section", "quarter"], records: ["census", "rain-days"], soils: SOILS, weather: ["wind"],
  },
  uses: ["relief", "section", "quarter", "soil-weg", "soil-wei", "capability", "soil-depth-cm", "soil-density", "soil-awc", "sand", "silt", "clay", "organic-matter", "caco3", "wind"],
  erasMixed: true,
  place: null,
  layers: [
    layer("relief", "relief", "land", "data/morton-patches.csv", 0.95, { source: "Elevation from the USGS 3D Elevation Program", license: "Public domain" }),
    layer("section", "survey", "land", "data/morton-patches.csv", null, { source: "Public Land Survey System (Bureau of Land Management)", license: "Public domain" }),
    layer("quarter", "survey", "land", "data/morton-patches.csv", null, { source: "Public Land Survey System (Bureau of Land Management)", license: "Public domain" }),
    ...SOILS.map((n) => layer(n, "soils", "soils", "data/morton-patches.csv", 0.85, { usedByModel: !n.startsWith("sub-"), source: SOIL_SRC, license: "Public domain" })),
    layer("wind", "series", "weather", "data/dodge-city-wind-1935-months.csv", 0.69, {
      source: "GHCNh, NOAA NCEI: Dodge City (Menne and others 2023)", license: "Public domain; NOAA asks to be cited",
      variants: [{ eraTag: "2017", era: 2017, file: "data/morton-wind-months.csv", basis: "observed", confidence: 0.69, present: true }],
    }),
    layer("census", "series", "records", "data/morton-county-census.csv", null, { usedByModel: false, source: "U.S. Census of Agriculture 1930, 1935, 1940: Morton County rows", license: "Public domain", span: [1930, 1940] }),
    layer("rain-days", "series", "records", "data/rain-days.csv", null, { usedByModel: false, source: "GHCN-Daily, NOAA NCEI: Elkhart, Kansas (Menne and others 2012)", license: "Public domain; NOAA asks to be cited", span: [1900, 1939] }),
  ],
};

/** A new place after Build with elevation and rain fetched: two layers in the folder, no scores recorded. */
export const FETCHED_WORLD: WorldInfoWide = {
  name: "Penàguila valley", era: 2026, eraLabel: "today", eraSet: null, eraSets: {}, groups: { land: ["elevation"], weather: ["rain"] }, uses: ["elevation", "rain"], erasMixed: false,
  place: { envelope: [0, 36000, 0, 27000], patchSizeM: 75, width: 480, height: 360, utmZone: 30, south: false, prj: "C:/harness/place.prj" },
  layers: [
    layer("elevation", "relief", "land", "data/elevation/elevation.tif", null, { source: "Copernicus DEM GLO-30, ESA, Copernicus programme", license: "Free, with credit", basis: "observed" }),
    layer("rain", "series", "weather", "data/rain/rain-1981-2025.csv", null, { source: "CHIRPS v3, Climate Hazards Center, UC Santa Barbara", license: "Public domain and CC BY 4.0", span: [1981, 2025] }),
  ],
};

/** The box the new-place harness uses: the Penàguila valley, about 36 by 27 km, inside one 1-degree tile. */
export const PENAGUILA = { west: -0.56, south: 38.5, east: -0.14, north: 38.74 };
