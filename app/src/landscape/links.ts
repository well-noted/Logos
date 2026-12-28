// The model's links in the 3D view: which are drawn and between which points, and the lines and ribbons that carry them
// over the ground. Pure geometry; scene.ts makes the meshes.

import { drawnSegments } from "../view2d/linkpick";
import { heightBilinear } from "./gislayerslogic";
import { isNoData } from "./logic";

/** The link columns of an agent frame that the drawing needs. */
export interface LinkInput {
  n: number;
  /** The `who` of each end. */
  end1: ArrayLike<number>; end2: ArrayLike<number>;
  thickness: ArrayLike<number>;
  /** R, G, B, A a link. */
  color: ArrayLike<number>;
  hidden: ArrayLike<number>; directed: ArrayLike<number>;
}

/** Where the turtles stand, hidden ones too: a link is drawn whether or not the turtles at its ends are. */
export interface EndInput { n: number; who: ArrayLike<number>; xcor: ArrayLike<number>; ycor: ArrayLike<number>; size: ArrayLike<number> }

/** The world the links are in: its corner and size in patches, and which edges wrap. */
export interface LinkWorld { w: number; h: number; minPxcor: number; maxPycor: number; wrapX: boolean; wrapY: boolean }

/** The links to draw, one entry a piece (a link across a wrapping edge is two). */
export interface LinkMarks {
  count: number;
  /** x0, y0, x1, y1 of each piece, in patches from the terrain's top-left corner. */
  seg: Float32Array;
  rgb: Uint8Array;
  /** In patches; 0 is a thin line, as in NetLogo. */
  thickness: Float32Array;
  /** How far before the piece's end a directed link's arrowhead has its tip, in patches; -1 for no arrowhead. */
  tip: Float32Array;
}

/** The part of a segment inside the rectangle, or null when none is (Liang and Barsky's clipping). */
export function clipSegment(s: readonly [number, number, number, number], x0: number, y0: number, x1: number, y1: number): [number, number, number, number] | null {
  const dx = s[2] - s[0], dy = s[3] - s[1];
  let from = 0, to = 1;
  for (const [p, q] of [[-dx, s[0] - x0], [dx, x1 - s[0]], [-dy, s[1] - y0], [dy, y1 - s[1]]]) {
    if (p === 0) { if (q < 0) return null; continue; }
    const t = q / p;
    if (p < 0) from = Math.max(from, t); else to = Math.min(to, t);
    if (from > to) return null;
  }
  return [s[0] + from * dx, s[1] + from * dy, s[0] + to * dx, s[1] + to * dy];
}

/** The links to draw; hidden links and ones whose turtles are gone are left out. */
export function readLinks(l: LinkInput, turtles: EndInput, world: LinkWorld): LinkMarks | null {
  if (!l.n) return null;
  const at = new Map<number, number>();
  for (let i = 0; i < turtles.n; i++) at.set(turtles.who[i], i);
  const box = { minPxcor: 0, maxPxcor: world.w - 1, minPycor: 0, maxPycor: world.h - 1, wrapX: world.wrapX, wrapY: world.wrapY };
  const place = (i: number): [number, number] => [turtles.xcor[i] - world.minPxcor, world.maxPycor - turtles.ycor[i]];
  const seg: number[] = [], rgb: number[] = [], thickness: number[] = [], tip: number[] = [];
  for (let i = 0; i < l.n; i++) {
    const from = at.get(l.end1[i]), to = at.get(l.end2[i]);
    if (l.hidden[i] || from === undefined || to === undefined) continue;
    const pieces = drawnSegments(place(from), place(to), box);
    pieces.forEach((piece, k) => {
      const s = clipSegment(piece, -0.5, -0.5, world.w - 0.5, world.h - 0.5);
      if (!s) return;
      seg.push(...s);
      rgb.push(l.color[i * 4], l.color[i * 4 + 1], l.color[i * 4 + 2]);
      thickness.push(l.thickness[i] > 0 ? l.thickness[i] : 0);
      // The last piece is the one that reaches the second end.
      tip.push(l.directed[i] && k === pieces.length - 1 ? Math.max(0, turtles.size[to]) / 2 : -1);
    });
  }
  if (!tip.length) return null;
  return { count: tip.length, seg: Float32Array.from(seg), rgb: Uint8Array.from(rgb), thickness: Float32Array.from(thickness), tip: Float32Array.from(tip) };
}

/** The ground the links are laid on, as the scene keeps it. */
export interface Ground { heights: Float32Array; w: number; h: number; low: number; factor: number }

/** What the scene draws: `lines` are pairs of points, `faces` triangles; `lineLink` and `faceLink` name each vertex's link. */
export interface LinkShapes { lines: Float32Array; lineLink: Uint32Array; faces: Float32Array; faceLink: Uint32Array }

/** The most points all links together are bent at to follow the ground; past it, and on flat ground, each is one straight line. */
const MAX_BENDS = 20_000;

/**
 * The links laid over the ground, `lift` above it. Each is a line, which stays visible from any distance; one with a
 * thickness is a flat ribbon of that width too, and a directed one has an arrowhead.
 */
export function layLinks(links: LinkMarks, ground: Ground, lift: number): LinkShapes {
  const { seg } = links;
  let bends = 0;
  const lengths = Float32Array.from({ length: links.count }, (_, i) => Math.hypot(seg[i * 4 + 2] - seg[i * 4], seg[i * 4 + 3] - seg[i * 4 + 1]));
  for (const n of lengths) bends += Math.ceil(n);
  const bend = bends <= MAX_BENDS && ground.heights.some((v) => v !== ground.heights[0]);
  const lines: number[] = [], lineLink: number[] = [], faces: number[] = [], faceLink: number[] = [];
  const put = (out: number[], owner: number[], i: number, px: number, py: number) => {
    const at = heightBilinear(ground.heights, ground.w, ground.h, px, py, isNoData);
    out.push(px - (ground.w - 1) / 2, ((at ?? ground.low) - ground.low) * ground.factor + lift, py - (ground.h - 1) / 2);
    owner.push(i);
  };
  for (let i = 0; i < links.count; i++) {
    const x0 = seg[i * 4], y0 = seg[i * 4 + 1], len = lengths[i];
    if (!(len > 0)) continue;
    const ux = (seg[i * 4 + 2] - x0) / len, uy = (seg[i * 4 + 3] - y0) / len;
    const steps = bend ? Math.max(1, Math.ceil(len)) : 1, half = links.thickness[i] / 2;
    /** The point `along` the link and `aside` to its left. */
    const at = (out: number[], owner: number[], along: number, aside: number) => put(out, owner, i, x0 + ux * along - uy * aside, y0 + uy * along + ux * aside);
    for (let k = 0; k < steps; k++) {
      const a = (len * k) / steps, b = (len * (k + 1)) / steps;
      at(lines, lineLink, a, 0); at(lines, lineLink, b, 0);
      if (half > 0) {
        at(faces, faceLink, a, -half); at(faces, faceLink, a, half); at(faces, faceLink, b, half);
        at(faces, faceLink, a, -half); at(faces, faceLink, b, half); at(faces, faceLink, b, -half);
      }
    }
    if (links.tip[i] >= 0) {
      const head = Math.min(len / 2, 0.6 + links.thickness[i]), tip = Math.max(head, len - links.tip[i]);
      at(faces, faceLink, tip, 0); at(faces, faceLink, tip - head, head / 2); at(faces, faceLink, tip - head, -head / 2);
    }
  }
  return { lines: Float32Array.from(lines), lineLink: Uint32Array.from(lineLink), faces: Float32Array.from(faces), faceLink: Uint32Array.from(faceLink) };
}
