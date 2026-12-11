// The left side panel's width: dragged at its right edge or changed with the arrow keys, as
// the assistant's column is, kept between bounds and remembered for the next start. Kept apart
// from the components so the tests can run it.

export const SIDE_MIN = 180;
export const SIDE_MAX = 600;
export const SIDE_DEFAULT = 236;
/** How far one arrow key moves the edge. */
export const SIDE_STEP = 20;
/** The room the rest of the window keeps. */
const REST = 420;

/** `w` kept between the bounds, and narrow enough to leave the window its room. */
export function clampSide(w: number, windowWidth = Infinity): number {
  const max = Math.max(SIDE_MIN, Math.min(SIDE_MAX, windowWidth - REST));
  return Math.round(Math.min(max, Math.max(SIDE_MIN, w)));
}

/** The width as stored, or the default when nothing (or nonsense) is. */
export function storedSide(v: string | null): number {
  const n = Number(v);
  return v !== null && Number.isFinite(n) && n > 0 ? clampSide(n) : SIDE_DEFAULT;
}

/** The width after a key on the edge, or null for a key that doesn't move it. */
export function sideKey(key: string, w: number, windowWidth = Infinity): number | null {
  switch (key) {
    case "ArrowRight": return clampSide(w + SIDE_STEP, windowWidth);
    case "ArrowLeft": return clampSide(w - SIDE_STEP, windowWidth);
    case "Home": return clampSide(SIDE_MIN, windowWidth);
    case "End": return clampSide(SIDE_MAX, windowWidth);
    default: return null;
  }
}
