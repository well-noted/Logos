// Turtle shapes as 3D solids for the Landscape tab: each part of a model's shape (polygon,
// circle, rectangle, line) is triangulated and extruded, and the parts are
// merged into one geometry per shape. Nothing here touches WebGL, so it runs under node's test runner.
//
// A shape lives in a box of 300 by 300 units, y down, its center at (150, 150); the geometry made here
// is one unit across (a turtle of size 1), x to the right, z down the shape (so north, the shape's top,
// is -z, as on the terrain), y up from the ground. Parts that the 2D view draws later are drawn on top, so
// here they stand a little taller.

export type Rgba = [number, number, number, number];

/** A part as `landscape::shape_list` (crates/logos-app/src/landscape.rs) sends it. */
export type ShapePart =
  | { kind: "polygon"; points: [number, number][]; filled: boolean; rgba: Rgba; marked: boolean }
  | { kind: "circle"; x: number; y: number; diameter: number; filled: boolean; rgba: Rgba; marked: boolean }
  | { kind: "rectangle"; x0: number; y0: number; x1: number; y1: number; filled: boolean; rgba: Rgba; marked: boolean }
  | { kind: "line"; x0: number; y0: number; x1: number; y1: number; filled: boolean; rgba: Rgba; marked: boolean };

export interface ShapeDef { name: string; rotatable: boolean; parts: ShapePart[] }

/** Triangles for three.js: vertices are not shared between faces, so computed normals are flat. */
export interface Solid {
  positions: Float32Array;
  /** Linear RGB per vertex; white for a part that takes the turtle's color. */
  colors: Float32Array;
  indices: Uint32Array;
}

/** A shape's two solids: the parts that take the turtle's color, and the parts that keep their own. */
export interface ShapeSolids { marked: Solid | null; fixed: Solid | null }

/** How thick a part is (a turtle of size 1 is 1 unit across), the extra height of each later part, and the widths of lines and outlines in shape units. */
export const BASE_HEIGHT = 0.1;
export const LAYER_HEIGHT = 0.004;
export const LINE_WIDTH = 9;
export const OUTLINE_WIDTH = 6;
const CIRCLE_SIDES = 20;

type Pt = [number, number];

/** Twice the signed area (positive when the points run clockwise on the screen, y down). */
export function area2(p: readonly Pt[]): number {
  let a = 0;
  for (let i = 0; i < p.length; i++) {
    const [x0, y0] = p[i], [x1, y1] = p[(i + 1) % p.length];
    a += x0 * y1 - x1 * y0;
  }
  return a;
}

/**
 * Triangulates a simple polygon by cutting off ears. Returns index triples into `points`, each in the
 * same turning direction as the polygon. Fewer than three points, or a polygon with no area, gives none.
 */
export function earcut(points: readonly Pt[]): number[] {
  const n = points.length;
  if (n < 3 || Math.abs(area2(points)) < 1e-9) return [];
  const idx = points.map((_, i) => i);
  if (area2(points) < 0) idx.reverse(); // work on a polygon with positive area; flip back at the end
  const flip = area2(points) < 0;
  const cross = (a: Pt, b: Pt, c: Pt) => (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
  const inside = (p: Pt, a: Pt, b: Pt, c: Pt) => cross(a, b, p) >= 0 && cross(b, c, p) >= 0 && cross(c, a, p) >= 0;
  const out: number[] = [];
  let guard = 0;
  while (idx.length > 3 && guard++ < n * n) {
    let cut = false;
    for (let k = 0; k < idx.length; k++) {
      const ia = idx[(k + idx.length - 1) % idx.length], ib = idx[k], ic = idx[(k + 1) % idx.length];
      const a = points[ia], b = points[ib], c = points[ic];
      if (cross(a, b, c) <= 1e-12) continue; // a reflex or flat corner is no ear
      let empty = true;
      for (const j of idx) {
        if (j === ia || j === ib || j === ic) continue;
        const q = points[j];
        // A vertex that coincides with a corner (a repeated point) does not block the ear.
        if ((q[0] === a[0] && q[1] === a[1]) || (q[0] === b[0] && q[1] === b[1]) || (q[0] === c[0] && q[1] === c[1])) continue;
        if (inside(q, a, b, c)) { empty = false; break; }
      }
      if (!empty) continue;
      out.push(ia, ib, ic);
      idx.splice(k, 1);
      cut = true;
      break;
    }
    if (!cut) { // a polygon that crosses itself: draw what is left as a fan rather than nothing
      for (let k = 1; k + 1 < idx.length; k++) out.push(idx[0], idx[k], idx[k + 1]);
      idx.length = 0;
      break;
    }
  }
  if (idx.length === 3) out.push(idx[0], idx[1], idx[2]);
  if (flip) for (let i = 0; i < out.length; i += 3) { const t = out[i + 1]; out[i + 1] = out[i + 2]; out[i + 2] = t; }
  return out;
}

/** The corners of a box `width` wide along the segment (a line drawn as a thin solid); null for a segment of no length. */
export function segmentBox(a: Pt, b: Pt, width: number): Pt[] | null {
  const dx = b[0] - a[0], dy = b[1] - a[1], len = Math.hypot(dx, dy);
  if (!(len > 1e-9)) return null;
  const nx = (-dy / len) * (width / 2), ny = (dx / len) * (width / 2);
  return [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]];
}

/** The outlines a part is made of: closed polygons to fill (the solid part of it). */
export function footprint(part: ShapePart): Pt[][] {
  const loop = (pts: Pt[]): Pt[][] => {
    // An outline is a thin box along each edge of the loop.
    const boxes: Pt[][] = [];
    for (let i = 0; i < pts.length; i++) {
      const box = segmentBox(pts[i], pts[(i + 1) % pts.length], OUTLINE_WIDTH);
      if (box) boxes.push(box);
    }
    return boxes;
  };
  switch (part.kind) {
    case "polygon": {
      const pts = part.points;
      if (pts.length < 2) return [];
      return part.filled && pts.length >= 3 ? [pts] : pts.length === 2 ? [segmentBox(pts[0], pts[1], OUTLINE_WIDTH)].filter((b): b is Pt[] => !!b) : loop(pts);
    }
    case "circle": {
      const r = part.diameter / 2, cx = part.x + r, cy = part.y + r;
      if (!(r > 0)) return [];
      const ring: Pt[] = Array.from({ length: CIRCLE_SIDES }, (_, i) => {
        const t = (i / CIRCLE_SIDES) * Math.PI * 2;
        return [cx + r * Math.cos(t), cy + r * Math.sin(t)];
      });
      return part.filled ? [ring] : loop(ring);
    }
    case "rectangle": {
      const [x0, x1] = [Math.min(part.x0, part.x1), Math.max(part.x0, part.x1)];
      const [y0, y1] = [Math.min(part.y0, part.y1), Math.max(part.y0, part.y1)];
      const quad: Pt[] = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
      return part.filled ? [quad] : loop(quad);
    }
    case "line": {
      const box = segmentBox([part.x0, part.y0], [part.x1, part.y1], LINE_WIDTH);
      return box ? [box] : [];
    }
  }
}

/** The linear value of an sRGB channel (0 to 255). */
export function linear(c: number): number {
  const s = c / 255;
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
}

/** Appends the extrusion of `poly` (from the ground to `height`) to the arrays: its top and its walls. */
function extrude(poly: Pt[], height: number, rgb: [number, number, number], pos: number[], col: number[], idx: number[]): void {
  const tris = earcut(poly);
  if (!tris.length) return;
  const clockwise = area2(poly) > 0; // y down: positive area runs clockwise on the screen
  const p = (q: Pt, y: number): [number, number, number] => [(q[0] - 150) / 300, y, (q[1] - 150) / 300];
  const vertex = (v: [number, number, number]): number => {
    pos.push(v[0], v[1], v[2]);
    col.push(rgb[0], rgb[1], rgb[2]);
    return pos.length / 3 - 1;
  };
  // The top: the triangles' own turning is clockwise on the screen when the polygon's is; viewed from
  // above (y up, z down the screen) a front face runs counterclockwise, so reverse them for a clockwise polygon.
  const top = poly.map((q) => vertex(p(q, height)));
  for (let i = 0; i < tris.length; i += 3) {
    if (clockwise) idx.push(top[tris[i]], top[tris[i + 2]], top[tris[i + 1]]);
    else idx.push(top[tris[i]], top[tris[i + 1]], top[tris[i + 2]]);
  }
  // The walls, one quad an edge with its own vertices, wound outward.
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i], b = poly[(i + 1) % poly.length];
    if (a[0] === b[0] && a[1] === b[1]) continue;
    const a0 = vertex(p(a, 0)), b0 = vertex(p(b, 0)), a1 = vertex(p(a, height)), b1 = vertex(p(b, height));
    if (clockwise) idx.push(a0, a1, b1, a0, b1, b0);
    else idx.push(a0, b0, b1, a0, b1, a1);
  }
}

function build(parts: { poly: Pt[]; height: number; rgb: [number, number, number] }[]): Solid | null {
  if (!parts.length) return null;
  const pos: number[] = [], col: number[] = [], idx: number[] = [];
  for (const p of parts) extrude(p.poly, p.height, p.rgb, pos, col, idx);
  if (!idx.length) return null;
  return { positions: new Float32Array(pos), colors: new Float32Array(col), indices: Uint32Array.from(idx) };
}

/**
 * The solids of a shape: its parts in drawing order, each extruded a little higher than the one before,
 * the parts that take the turtle's color in one solid (drawn with the instance color, so their vertex
 * colors are white) and the rest in another (drawn with their own colors).
 */
export function shapeSolids(shape: ShapeDef): ShapeSolids {
  const marked: { poly: Pt[]; height: number; rgb: [number, number, number] }[] = [];
  const fixed: typeof marked = [];
  shape.parts.forEach((part, i) => {
    const height = BASE_HEIGHT + i * LAYER_HEIGHT;
    const rgb: [number, number, number] = part.marked ? [1, 1, 1] : [linear(part.rgba[0]), linear(part.rgba[1]), linear(part.rgba[2])];
    for (const poly of footprint(part)) (part.marked ? marked : fixed).push({ poly, height, rgb });
  });
  return { marked: build(marked), fixed: build(fixed) };
}

/** The height of the tallest part of a shape, for standing it on the ground. */
export function shapeHeight(shape: ShapeDef): number {
  return BASE_HEIGHT + Math.max(0, shape.parts.length - 1) * LAYER_HEIGHT;
}

/**
 * Stands a solid up: the shape's picture (its box's up, -y, becomes world up) is drawn in the x-y plane,
 * its base on the ground (y = 0), and the extrusion becomes depth (z), centered on the middle of the box.
 * This is a turn of a quarter around the x axis, so faces keep their winding. A turtle drawn this way is
 * turned about the vertical axis to face the camera.
 */
export function standUp(solid: Solid | null): Solid | null {
  if (!solid) return null;
  const p = new Float32Array(solid.positions.length);
  for (let i = 0; i < p.length; i += 3) {
    const x = solid.positions[i], y = solid.positions[i + 1], z = solid.positions[i + 2];
    p[i] = x;
    p[i + 1] = 0.5 - z; // the box's top (z = -0.5) is one unit up, its bottom (z = 0.5) is the ground
    p[i + 2] = y - BASE_HEIGHT / 2;
  }
  return { positions: p, colors: solid.colors, indices: solid.indices };
}

/** How shapes stand: automatically (side views upright, top views flat), always upright, or always flat. */
export type StandMode = "auto" | "upright" | "flat";

export const STAND_MODES: { id: StandMode; label: string; hint: string }[] = [
  { id: "auto", label: "Automatic", hint: "Shapes that don't turn with the turtle (side views such as a sheep or a person) stand up and face the camera; shapes that turn (arrows) lie flat" },
  { id: "upright", label: "Upright", hint: "Every shape stands up and faces the camera" },
  { id: "flat", label: "Flat", hint: "Every shape lies on the ground, as in the 2D view" },
];

export function standModeOf(v: unknown): StandMode {
  return v === "upright" || v === "flat" ? v : "auto";
}

/** Whether a shape stands up under a mode. */
export function standsUp(rotatable: boolean, mode: StandMode): boolean {
  return mode === "upright" || (mode === "auto" && !rotatable);
}
