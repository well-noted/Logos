// The patches' own colors, `pcolor`, as the model painted them. A number and an RGB list both become one whole number a
// patch (red, green and blue as three bytes), which a 32-bit float column of `model_patch_grid` holds exactly, so real
// colors travel and are kept in the history the way any other patch value is.

/** Whether a patch variable is the patches' color, whatever its letters' case. */
export const isPatchColor = (name: string | null): boolean => (name ?? "").trim().toLowerCase() === "pcolor";

/** The reporter that gives a patch's color as red * 65536 + green * 256 + blue. */
export const PATCH_COLOR_REPORTER =
  "reduce [ [ a b ] -> a * 256 + b ] map [ c -> int c ] sublist (ifelse-value (is-list? pcolor) [ pcolor ] [ extract-rgb pcolor ]) 0 3";

/** The RGBA bytes of an agent frame's patches in that form. */
export function packPatchColors(rgba: ArrayLike<number>): Float32Array {
  const out = new Float32Array(rgba.length >> 2);
  for (let i = 0; i < out.length; i++) out[i] = rgba[i * 4] * 65536 + rgba[i * 4 + 1] * 256 + rgba[i * 4 + 2];
  return out;
}

/** Writes the colors as texels, four bytes a patch; a value that is not a color gets `noData`. */
export function patchColorTexels(values: Float32Array, noData: readonly [number, number, number], out: Uint8Array): void {
  for (let i = 0; i < values.length; i++) {
    const v = values[i], ok = v >= 0 && v <= 0xffffff;
    out[i * 4] = ok ? (v >> 16) & 255 : noData[0];
    out[i * 4 + 1] = ok ? (v >> 8) & 255 : noData[1];
    out[i * 4 + 2] = ok ? v & 255 : noData[2];
    out[i * 4 + 3] = 255;
  }
}
