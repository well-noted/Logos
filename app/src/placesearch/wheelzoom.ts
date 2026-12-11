// The map's wheel zoom, kept under the pointer: the point of the map beneath the pointer stays beneath it while the
// map zooms, a wheel notch is a modest step (a fast spin cannot jump many levels at once), and a trackpad's small
// steps add up smoothly. MapLibre's own scroll zoom is turned off for the map.

import type { MapLibreMap } from "../map/maplibreloader";

/** Zoom levels for one wheel event: proportional to the scroll, but never more than half a level. */
export function wheelStep(deltaY: number, deltaMode = 0): number {
  const px = deltaMode === 1 ? deltaY * 16 : deltaMode === 2 ? deltaY * 400 : deltaY;
  const z = -px * 0.002;
  return Math.max(-0.5, Math.min(0.5, z));
}

/** Clamps a zoom to what the map allows. */
export function clampZoom(z: number, min: number, max: number): number { return Math.max(min, Math.min(max, z)); }

/** Takes over the wheel on the map's container; the returned function gives it back. */
export function anchoredWheelZoom(m: MapLibreMap, el: HTMLElement): () => void {
  m.scrollZoom.disable();
  let target = m.getZoom(), last = 0;
  const onWheel = (e: WheelEvent) => {
    e.preventDefault();
    const now = performance.now();
    if (now - last > 250) target = m.getZoom();
    last = now;
    const rect = el.getBoundingClientRect();
    const pt = { x: e.clientX - rect.left, y: e.clientY - rect.top };
    const lngLat = m.unproject([pt.x, pt.y]);
    target = clampZoom(target + wheelStep(e.deltaY, e.deltaMode), m.getMinZoom(), m.getMaxZoom());
    // The easing runs around the point under the pointer, so that point does not move.
    m.easeTo({ zoom: target, around: lngLat, duration: 120, easing: (t: number) => t });
  };
  el.addEventListener("wheel", onWheel, { passive: false });
  return () => el.removeEventListener("wheel", onWheel);
}
