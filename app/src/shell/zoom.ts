// Text size for the whole window: View > Larger text (Ctrl +),
// Smaller text (Ctrl -) and Actual size (Ctrl 0). Most of the interface is drawn in fixed
// pixel sizes, so the Interface font size setting alone leaves labels, monitors and notebook
// outputs small; zooming the web view enlarges all of it, as a browser's zoom does. Kept as
// the `zoom` setting (1 is 100%).

/** The sizes Ctrl + and Ctrl - step through. */
export const ZOOM_STEPS = [0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2];

/** A stored setting as a zoom factor: 1 when unset or not a number, kept within the steps. */
export function zoomOf(setting: unknown): number {
  const z = typeof setting === "number" && Number.isFinite(setting) ? setting : 1;
  return Math.min(ZOOM_STEPS[ZOOM_STEPS.length - 1], Math.max(ZOOM_STEPS[0], z));
}

/** The next size up (`step` 1) or down (-1) from `z`; the same size at either end. */
export function stepZoom(z: number, step: 1 | -1): number {
  if (step > 0) return ZOOM_STEPS.find((s) => s > z + 1e-6) ?? ZOOM_STEPS[ZOOM_STEPS.length - 1];
  return [...ZOOM_STEPS].reverse().find((s) => s < z - 1e-6) ?? ZOOM_STEPS[0];
}

export function zoomLabel(z: number): string {
  return `${Math.round(z * 100)}%`;
}
