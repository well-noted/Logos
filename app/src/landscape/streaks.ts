// A model's vector overlays in the 3D view (docs/view-overlays.md): the particles the 2D view
// draws as streaks on a canvas are drawn here as flat ribbons carried a little above the
// terrain. The particles, their settings and when they show are map/overlays.ts's, the same for
// both views; this file only turns their streaks into the scene's triangles, without WebGL.

import type { Segment } from "../map/overlays";
import { heightBilinear } from "./gislayerslogic";
import { isNoData } from "./logic";

/** The terrain a streak is carried over: the heights the scene was built from and how it scales them. */
export interface StreakGround { heights: Float32Array; w: number; h: number; low: number; factor: number }

/** The world an overlay's sample covers, in patches. */
export interface StreakWorld { minPx: number; maxPy: number; pw: number; ph: number }

/** How wide a streak is and how high above the ground it is carried, in patches, for a terrain `extent` patches across. */
export function streakSize(extent: number): { width: number; lift: number } {
  // The 2D view's line is 0.14 of a patch wide; a large world's would be thinner than a pixel.
  return { width: Math.max(0.14, extent * 0.004), lift: Math.max(0.25, extent * 0.006) };
}

/** The floats one ribbon takes: four corners of x, y, z, and four of red, green, blue, alpha. */
export const RIBBON_POSITIONS = 12;
export const RIBBON_COLORS = 16;

/**
 * Writes each streak as a ribbon lying `lift` above the ground, from ribbon number `from` on:
 * its corners (tail left, tail right, head left, head right) in the scene's units, and their
 * colors, clear at the tail and as strong as the field at the head (the 2D view's brightness).
 * Returns the number of ribbons now written; a streak off the terrain, over a patch without a
 * height, or with no length is left out, and so is what doesn't fit the arrays.
 */
export function writeRibbons(segments: Segment[], world: StreakWorld, ground: StreakGround, rgb: [number, number, number], opacity: number,
  size: { width: number; lift: number }, positions: Float32Array, colors: Float32Array, from = 0): number {
  let n = from;
  const room = Math.min(Math.floor(positions.length / RIBBON_POSITIONS), Math.floor(colors.length / RIBBON_COLORS));
  const cx = (ground.w - 1) / 2, cz = (ground.h - 1) / 2;
  for (const s of segments) {
    if (n >= room) break;
    // Patch coordinates to the terrain's columns and rows (rows count down from the top).
    const c0 = s.x0 - world.minPx, r0 = world.maxPy - s.y0, c1 = s.x1 - world.minPx, r1 = world.maxPy - s.y1;
    if (c1 < -0.5 || r1 < -0.5 || c1 > ground.w - 0.5 || r1 > ground.h - 0.5) continue;
    const h0 = heightBilinear(ground.heights, ground.w, ground.h, c0, r0, isNoData);
    const h1 = heightBilinear(ground.heights, ground.w, ground.h, c1, r1, isNoData);
    if (h0 === null || h1 === null) continue;
    const dx = c1 - c0, dz = r1 - r0, len = Math.hypot(dx, dz);
    if (len < 1e-6) continue;
    const nx = (-dz / len) * size.width / 2, nz = (dx / len) * size.width / 2;
    const y0 = (h0 - ground.low) * ground.factor + size.lift, y1 = (h1 - ground.low) * ground.factor + size.lift;
    const p = n * RIBBON_POSITIONS, c = n * RIBBON_COLORS;
    positions[p] = c0 - cx - nx; positions[p + 1] = y0; positions[p + 2] = r0 - cz - nz;
    positions[p + 3] = c0 - cx + nx; positions[p + 4] = y0; positions[p + 5] = r0 - cz + nz;
    positions[p + 6] = c1 - cx - nx; positions[p + 7] = y1; positions[p + 8] = r1 - cz - nz;
    positions[p + 9] = c1 - cx + nx; positions[p + 10] = y1; positions[p + 11] = r1 - cz + nz;
    const head = opacity * (0.3 + 0.7 * Math.min(1, Math.max(0, s.strength)));
    for (let k = 0; k < 4; k++) {
      colors[c + k * 4] = rgb[0]; colors[c + k * 4 + 1] = rgb[1]; colors[c + k * 4 + 2] = rgb[2];
      colors[c + k * 4 + 3] = k < 2 ? 0 : head;
    }
    n++;
  }
  return n;
}

/** The triangles of `count` ribbons: two each, over corners numbered four to a ribbon. */
export function ribbonIndices(count: number): Uint32Array {
  const out = new Uint32Array(count * 6);
  for (let i = 0; i < count; i++) {
    const v = i * 4, o = i * 6;
    out[o] = v; out[o + 1] = v + 1; out[o + 2] = v + 2;
    out[o + 3] = v + 2; out[o + 4] = v + 1; out[o + 5] = v + 3;
  }
  return out;
}
