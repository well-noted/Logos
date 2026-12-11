// The place picker (File > New model from a place…): the pure parts. The area's four edges, the patch-size
// slider (log scale, 30 m to 2 km), the patch count and world size, the words for how well that runs, and the
// refusals. The host (`place_summary`) has the last word on the numbers; the estimates here only keep the
// dialog answering while the host works or when it can't be reached.

/** The area as a box in decimal degrees (the host's `PlaceArea`). */
export interface PlaceArea { west: number; south: number; east: number; north: number }

/** What `place_summary` answers (crates/logos-app/src/newplace.rs). */
export interface PlaceSummary {
  areaKm2: number;
  utmZone: number;
  south: boolean;
  patchSizeM: number;
  columns: number;
  rows: number;
  patches: number;
  sizeClass: "runs well" | "slow" | "too many";
  /** [minX, maxX, minY, maxY] in UTM meters. */
  envelope: [number, number, number, number];
  /** The snapped grid's four corners, [lon, lat] each, to draw. */
  gridLonLat: [number, number][];
}

export const PATCH_MIN_M = 30;
export const PATCH_MAX_M = 2000;
/** Up to here a world runs well in NetLogo; up to SLOW_MAX it is slow; past it Create is refused (as the host's SizeClass). */
export const RUNS_WELL_MAX = 250_000;
export const SLOW_MAX = 1_000_000;
/** The widest box the host accepts, in degrees of longitude (one UTM zone, nearly). */
export const MAX_SPAN_DEG = 6;
export const MIN_LAT = -80;
export const MAX_LAT = 84;
/** The slider's resolution: positions 0 to SLIDER_STEPS. */
export const SLIDER_STEPS = 100;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** The patch size at a slider position (0 to SLIDER_STEPS), on a log scale from 30 m to 2 km, rounded to a number a person would say. */
export function patchFromSlider(pos: number): number {
  const t = clamp(pos, 0, SLIDER_STEPS) / SLIDER_STEPS;
  const raw = PATCH_MIN_M * Math.pow(PATCH_MAX_M / PATCH_MIN_M, t);
  return tidyPatch(raw);
}

/** The slider position of a patch size. */
export function sliderFromPatch(m: number): number {
  const t = Math.log(clamp(m, PATCH_MIN_M, PATCH_MAX_M) / PATCH_MIN_M) / Math.log(PATCH_MAX_M / PATCH_MIN_M);
  return Math.round(t * SLIDER_STEPS);
}

/** The slider position for a patch size typed in meters, or null when the text is not a number from 30 to 2000. */
export function sliderFromTyped(text: string): number | null {
  const m = /^\s*(\d+(?:[.,]\d+)?)\s*(?:m|meters?|metres?)?\s*$/i.exec(text);
  if (!m) return null;
  const v = parseFloat(m[1]!.replace(",", "."));
  return v >= PATCH_MIN_M && v <= PATCH_MAX_M ? sliderFromPatch(v) : null;
}

/** Rounds to 5 m under 100 m, 10 m under 300 m, 25 m under 1 km, 50 m above; the ends stay exact. */
export function tidyPatch(m: number): number {
  const step = m < 100 ? 5 : m < 300 ? 10 : m < 1000 ? 25 : 50;
  return clamp(Math.round(m / step) * step, PATCH_MIN_M, PATCH_MAX_M);
}

/** "75 m" or "1.2 km". */
export function formatLength(m: number): string {
  if (m >= 1000) { const k = m / 1000; return `${Number.isInteger(k) ? k : k.toFixed(k < 10 ? 1 : 0)} km`; }
  return `${Math.round(m)} m`;
}

export const formatCount = (n: number) => Math.round(n).toLocaleString("en-US");

/** A typed edge as a number, or null when it isn't one. Accepts a trailing degree sign and N, S, E, W (S and W make it negative). */
export function parseEdge(text: string): number | null {
  const t = text.trim().replace(/°/g, "");
  if (!t) return null;
  const m = /^([+-]?\d+(?:\.\d+)?|[+-]?\.\d+)\s*([nsew])?$/i.exec(t);
  if (!m) return null;
  let v = parseFloat(m[1]!);
  if (m[2] && /[sw]/i.test(m[2])) v = -Math.abs(v);
  return Number.isFinite(v) ? v : null;
}

export type EdgeText = { west: string; south: string; east: string; north: string };

/** The four typed edges as an area, or null while any is empty or not a number. */
export function areaFromText(t: EdgeText): PlaceArea | null {
  const west = parseEdge(t.west), south = parseEdge(t.south), east = parseEdge(t.east), north = parseEdge(t.north);
  if (west === null || south === null || east === null || north === null) return null;
  return { west, south, east, north };
}

/** An edge as text, to five decimals (about a meter) with no trailing zeros. */
export const edgeText = (v: number) => String(parseFloat(v.toFixed(5)));

export function textFromArea(a: PlaceArea): EdgeText {
  return { west: edgeText(a.west), south: edgeText(a.south), east: edgeText(a.east), north: edgeText(a.north) };
}

/** Why a box can't be a place, in words, or null when it can (the host refuses the same cases). */
export function areaProblem(a: PlaceArea): string | null {
  if (a.west < -180 || a.east > 180) return "Longitude runs from -180 to 180.";
  if (a.south < MIN_LAT || a.north > MAX_LAT) return `Latitude has to lie between ${MIN_LAT} and ${MAX_LAT}: the map's grid is not defined nearer the poles.`;
  if (a.east <= a.west) return "The east edge has to be east of the west edge (a box across the 180th meridian is not supported).";
  if (a.north <= a.south) return "The north edge has to be north of the south edge.";
  if (a.east - a.west > MAX_SPAN_DEG) return `The box is ${(a.east - a.west).toFixed(1)} degrees wide; the most is ${MAX_SPAN_DEG}. Pick a smaller area.`;
  return null;
}

const M_PER_DEG_LAT = 110_540;
const M_PER_DEG_LON = 111_320;

/** The box's size in meters, east-west and north-south (a flat estimate; the host's UTM grid is exact). */
export function boxMeters(a: PlaceArea): { width: number; height: number } {
  const mid = ((a.south + a.north) / 2) * (Math.PI / 180);
  return { width: (a.east - a.west) * M_PER_DEG_LON * Math.cos(mid), height: (a.north - a.south) * M_PER_DEG_LAT };
}

/** How many patches a box makes at a patch size, estimated. */
export function estimateGrid(a: PlaceArea, patchSizeM: number): { columns: number; rows: number; patches: number } {
  const { width, height } = boxMeters(a);
  const columns = Math.max(1, Math.ceil(width / patchSizeM)), rows = Math.max(1, Math.ceil(height / patchSizeM));
  return { columns, rows, patches: columns * rows };
}

export type SizeClass = PlaceSummary["sizeClass"];

export function sizeClassOf(patches: number): SizeClass {
  return patches <= RUNS_WELL_MAX ? "runs well" : patches <= SLOW_MAX ? "slow" : "too many";
}

/** The gauge's words. */
export function sizeClassWords(c: SizeClass): string {
  return c === "runs well" ? "Runs well in NetLogo" : c === "slow" ? "Slow in NetLogo" : "Too many patches";
}

/** The warning under the count for a large world, or null when there is nothing to warn about. */
export function sizeWarning(patches: number): string | null {
  if (patches > SLOW_MAX) return "Use bigger patches or a smaller area: a world this large can't be created.";
  if (patches > RUNS_WELL_MAX) return `${formatCount(patches)} patches is a lot: NetLogo will run this world slowly. Bigger patches or a smaller area make it quicker.`;
  return null;
}

/** The world as a line of words: "480 × 360 patches, 36 km × 27 km". */
export function worldWords(columns: number, rows: number, patchSizeM: number): string {
  return `${formatCount(columns)} × ${formatCount(rows)} patches, ${formatLength(columns * patchSizeM)} × ${formatLength(rows * patchSizeM)}`;
}

/** The box a drag from one corner to another makes; `square` (Shift) keeps it square on the ground. */
export function boxFromCorners(a: [number, number], b: [number, number], square = false): PlaceArea {
  let [lon2, lat2] = b;
  const [lon1, lat1] = a;
  if (square) {
    const mid = ((lat1 + lat2) / 2) * (Math.PI / 180);
    const wm = Math.abs(lon2 - lon1) * M_PER_DEG_LON * Math.cos(mid), hm = Math.abs(lat2 - lat1) * M_PER_DEG_LAT;
    const side = Math.max(wm, hm);
    lon2 = lon1 + Math.sign(lon2 - lon1 || 1) * side / (M_PER_DEG_LON * Math.cos(mid));
    lat2 = lat1 + Math.sign(lat2 - lat1 || 1) * side / M_PER_DEG_LAT;
  }
  return {
    west: clamp(Math.min(lon1, lon2), -180, 180), east: clamp(Math.max(lon1, lon2), -180, 180),
    south: clamp(Math.min(lat1, lat2), MIN_LAT, MAX_LAT), north: clamp(Math.max(lat1, lat2), MIN_LAT, MAX_LAT),
  };
}

/** The box as a GeoJSON polygon, for the map. */
export function boxGeoJson(a: PlaceArea | null): unknown {
  if (!a) return { type: "FeatureCollection", features: [] };
  return { type: "Feature", properties: {}, geometry: { type: "Polygon", coordinates: [[[a.west, a.south], [a.east, a.south], [a.east, a.north], [a.west, a.north], [a.west, a.south]]] } };
}

/** The snapped grid's corners as a GeoJSON polygon. */
export function gridGeoJson(corners: [number, number][] | null): unknown {
  if (!corners || corners.length < 3) return { type: "FeatureCollection", features: [] };
  return { type: "Feature", properties: {}, geometry: { type: "Polygon", coordinates: [[...corners, corners[0]!]] } };
}

/** The default file name for a new model from a box: "place-45.52N-122.68W". */
export function defaultModelName(a: PlaceArea): string {
  const lat = (a.south + a.north) / 2, lon = (a.west + a.east) / 2;
  return `place-${Math.abs(lat).toFixed(2)}${lat < 0 ? "S" : "N"}-${Math.abs(lon).toFixed(2)}${lon < 0 ? "W" : "E"}.nlogox`;
}

/** The line shown when the map was zoomed in past what the basemap draws. */
export const NO_CLOSER_DETAIL = "This map has no closer detail; type the edges, or pick a more detailed map file from your computer (a .pmtiles file).";
