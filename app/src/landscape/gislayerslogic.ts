// The model's own gis vector layers in the Landscape tab: the layer list, the
// geometry the 3D view needs (lines draped on the terrain, polygons painted into its texture) and the layer
// specs for the map. Pure logic, so it runs under node's test runner. The host side is gislayers.rs.

/** One file the model loads with `gis:load-dataset`, as `landscape_gis_files` lists it. */
export interface GisFile { path: string; name: string; kind: "vector" | "raster"; exists: boolean }
export interface GisFiles { files: GisFile[]; dynamic: number; coordinateSystem: string | null }

/** One loaded dataset (`gislayers::VectorLayer`) with what the view adds: whether it shows and in which color. */
export interface GisLayer {
  path: string; name: string; kind: "point" | "line" | "polygon";
  features: number; leftOut: number; note: string | null;
  geojson: GeoJson;
  visible: boolean; color: string;
}

export interface GeoJson { type: string; features?: { geometry: Geometry | null }[]; geometry?: Geometry | null }
export type Geometry = { type: string; coordinates?: unknown; geometries?: Geometry[] };

/** Colors for layers, in the order they are added: distinct, and readable on pale and dark ground. */
export const LAYER_COLORS = ["#d4380d", "#1d39c4", "#08979c", "#c41d7f", "#7cb305", "#d48806", "#531dab", "#389e0d"];
export function layerColor(i: number): string { return LAYER_COLORS[i % LAYER_COLORS.length]; }

/** Where the world's envelope lies and how many patches it holds, for turning coordinates into patch units. */
export interface PatchView { minX: number; maxX: number; minY: number; maxY: number; w: number; h: number }

/** Patch units from the terrain's top-left patch: a patch's center is a whole number, as for turtles. */
export function toPatch(v: PatchView, x: number, y: number): [number, number] {
  return [((x - v.minX) / (v.maxX - v.minX)) * v.w - 0.5, ((v.maxY - y) / (v.maxY - v.minY)) * v.h - 0.5];
}

/** A flat run of x, y, x, y… in patch units. */
export type Run = Float64Array;

export interface PatchGeometry {
  /** Paths to drape: lines, and the outlines of polygons. */
  lines: Run[];
  points: [number, number][];
  /** Each polygon as its rings (the first is the outside), for filling. */
  polygons: Run[][];
}

function run(coords: unknown, v: PatchView): Run | null {
  if (!Array.isArray(coords)) return null;
  const out: number[] = [];
  for (const c of coords) {
    if (!Array.isArray(c) || !Number.isFinite(c[0]) || !Number.isFinite(c[1])) continue;
    const [px, py] = toPatch(v, c[0], c[1]);
    out.push(px, py);
  }
  return out.length >= 2 ? Float64Array.from(out) : null;
}

/** GeoJSON in the world's coordinates as geometry in patch units. */
export function toPatchGeometry(g: GeoJson, v: PatchView): PatchGeometry {
  const out: PatchGeometry = { lines: [], points: [], polygons: [] };
  const add = (geom: Geometry | null | undefined): void => {
    if (!geom) return;
    const c = geom.coordinates as unknown[];
    switch (geom.type) {
      case "Point": { const r = run([c], v); if (r) out.points.push([r[0], r[1]]); break; }
      case "MultiPoint": for (const p of c as unknown[]) { const r = run([p], v); if (r) out.points.push([r[0], r[1]]); } break;
      case "LineString": { const r = run(c, v); if (r) out.lines.push(r); break; }
      case "MultiLineString": for (const l of c as unknown[]) { const r = run(l, v); if (r) out.lines.push(r); } break;
      case "Polygon": polygon(c);
        break;
      case "MultiPolygon": for (const p of c as unknown[]) polygon(p as unknown[]); break;
      case "GeometryCollection": for (const x of geom.geometries ?? []) add(x); break;
    }
  };
  const polygon = (rings: unknown[]): void => {
    const rs = (rings ?? []).map((r) => run(r, v)).filter((r): r is Run => !!r);
    if (!rs.length) return;
    out.polygons.push(rs);
    out.lines.push(...rs);
  };
  if (g.features) for (const f of g.features) add(f.geometry);
  else add(g.geometry);
  return out;
}

/** The total length of runs, in patch units. */
export function totalLength(runs: Run[]): number {
  let n = 0;
  for (const r of runs) for (let i = 2; i < r.length; i += 2) n += Math.hypot(r[i] - r[i - 2], r[i + 1] - r[i - 1]);
  return n;
}

/** Splits each segment of a run into pieces no longer than `step`, so a draped line follows the ground between its vertices. */
export function densify(r: Run, step: number): Run {
  const out: number[] = [r[0], r[1]];
  for (let i = 2; i < r.length; i += 2) {
    const x0 = r[i - 2], y0 = r[i - 1], x1 = r[i], y1 = r[i + 1];
    const n = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / step));
    for (let k = 1; k <= n; k++) out.push(x0 + ((x1 - x0) * k) / n, y0 + ((y1 - y0) * k) / n);
  }
  return Float64Array.from(out);
}

/** The ground height at a point in patch units, between the four nearest patches; null where any of them has no data. */
export function heightBilinear(heights: Float32Array, w: number, h: number, px: number, py: number, noData: (v: number) => boolean): number | null {
  const x = Math.min(w - 1, Math.max(0, px)), y = Math.min(h - 1, Math.max(0, py));
  const x0 = Math.floor(x), y0 = Math.floor(y), x1 = Math.min(w - 1, x0 + 1), y1 = Math.min(h - 1, y0 + 1);
  const a = heights[y0 * w + x0], b = heights[y0 * w + x1], c = heights[y1 * w + x0], d = heights[y1 * w + x1];
  if (noData(a) || noData(b) || noData(c) || noData(d)) return null;
  const tx = x - x0, ty = y - y0;
  return (a * (1 - tx) + b * tx) * (1 - ty) + (c * (1 - tx) + d * tx) * ty;
}

/** The segments to draw for lines and points as pairs of patch positions (x0, y0, x1, y1…); a point is a small cross. */
export function segmentsOf(g: PatchGeometry, step: number, crossSize = 0.35): Float64Array {
  const out: number[] = [];
  for (const l of g.lines) {
    const d = densify(l, step);
    for (let i = 2; i < d.length; i += 2) out.push(d[i - 2], d[i - 1], d[i], d[i + 1]);
  }
  for (const [x, y] of g.points) out.push(x - crossSize, y, x + crossSize, y, x, y - crossSize, x, y + crossSize);
  return Float64Array.from(out);
}

/** `#rrggbb` as three bytes. */
export function rgbOf(hex: string): [number, number, number] {
  const n = parseInt(hex.replace("#", ""), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/**
 * Paints polygons into an RGBA overlay (`ow` by `oh` texels) with an even-odd fill, so holes stay open. `scale` is
 * texels per patch. Each covered texel takes `rgb` at `alpha` over what the overlay holds.
 */
export function paintPolygons(overlay: Uint8ClampedArray, ow: number, oh: number, scale: number, polygons: Run[][], rgb: [number, number, number], alpha: number): void {
  for (const rings of polygons) {
    // Edges in texel space.
    const edges: [number, number, number, number][] = [];
    let top = Infinity, bottom = -Infinity;
    for (const r of rings) {
      for (let i = 0; i < r.length; i += 2) {
        const j = (i + 2) % r.length;
        const x0 = (r[i] + 0.5) * scale, y0 = (r[i + 1] + 0.5) * scale, x1 = (r[j] + 0.5) * scale, y1 = (r[j + 1] + 0.5) * scale;
        if (y0 === y1) continue;
        edges.push([x0, y0, x1, y1]);
        top = Math.min(top, y0, y1);
        bottom = Math.max(bottom, y0, y1);
      }
    }
    if (!edges.length) continue;
    for (let y = Math.max(0, Math.floor(top)); y <= Math.min(oh - 1, Math.ceil(bottom)); y++) {
      const yc = y + 0.5;
      const xs: number[] = [];
      for (const [x0, y0, x1, y1] of edges) {
        if ((y0 <= yc && y1 > yc) || (y1 <= yc && y0 > yc)) xs.push(x0 + ((yc - y0) / (y1 - y0)) * (x1 - x0));
      }
      xs.sort((a, b) => a - b);
      for (let k = 0; k + 1 < xs.length; k += 2) {
        const from = Math.max(0, Math.round(xs[k])), to = Math.min(ow, Math.round(xs[k + 1]));
        for (let x = from; x < to; x++) {
          const o = (y * ow + x) * 4;
          const have = overlay[o + 3] / 255;
          const outA = alpha + have * (1 - alpha);
          for (let c = 0; c < 3; c++) overlay[o + c] = (rgb[c] * alpha + overlay[o + c] * have * (1 - alpha)) / (outA || 1);
          overlay[o + 3] = Math.round(outA * 255);
        }
      }
    }
  }
}

/** Mixes an overlay over mixed texels: each texel moves toward the overlay's color by the overlay's alpha. */
export function applyOverlay(texels: Uint8Array, overlay: Uint8ClampedArray): void {
  for (let i = 0; i < texels.length; i += 4) {
    const a = overlay[i + 3] / 255;
    if (!a) continue;
    for (let c = 0; c < 3; c++) texels[i + c] = Math.round(texels[i + c] * (1 - a) + overlay[i + c] * a);
  }
}

/**
 * The MapLibre layers for one dataset: a fill for its polygons, a line for its lines and polygon outlines, and circles
 * for its points. A dataset can mix kinds (GeoJSON can), so each layer takes only its own geometry. `source` is its
 * GeoJSON source's id.
 */
export function mapLayerSpecs(layer: { color: string }, source: string, visible: boolean): Record<string, unknown>[] {
  const layout = { visibility: visible ? "visible" : "none" };
  return [
    { id: `${source}-fill`, type: "fill", source, layout, filter: ["==", ["geometry-type"], "Polygon"], paint: { "fill-color": layer.color, "fill-opacity": 0.3 } },
    { id: `${source}-line`, type: "line", source, layout, filter: ["in", ["geometry-type"], ["literal", ["LineString", "Polygon"]]], paint: { "line-color": layer.color, "line-width": 1.4 } },
    { id: `${source}-point`, type: "circle", source, layout, filter: ["==", ["geometry-type"], "Point"], paint: { "circle-color": layer.color, "circle-radius": 3.5, "circle-stroke-color": "#ffffff", "circle-stroke-width": 1 } },
  ];
}

/** What the layer list says about what could not be shown. */
export function layersNote(files: GisFiles | null, layers: GisLayer[]): string | null {
  if (!files) return null;
  const parts: string[] = [];
  const rasters = files.files.filter((f) => f.kind === "raster").length;
  const missing = files.files.filter((f) => f.kind === "vector" && !f.exists);
  if (missing.length) parts.push(`${missing.map((f) => f.name).join(", ")} ${missing.length === 1 ? "isn't" : "aren't"} there`);
  if (files.dynamic) parts.push(`${files.dynamic} ${files.dynamic === 1 ? "file name is" : "file names are"} built when the model runs: pick ${files.dynamic === 1 ? "that file" : "those files"} to add ${files.dynamic === 1 ? "it" : "them"}`);
  if (rasters) parts.push(`${rasters} raster ${rasters === 1 ? "file isn't" : "files aren't"} drawn as a layer`);
  const cut = layers.filter((l) => l.leftOut > 0);
  if (cut.length) parts.push(cut.map((l) => `${l.name} shows ${l.features.toLocaleString("en-US")} of ${(l.features + l.leftOut).toLocaleString("en-US")} features`).join("; "));
  return parts.length ? parts.join(". ") + "." : null;
}
