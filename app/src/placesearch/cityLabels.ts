// City dots and names drawn by the app over the map (not part of the map tiles), from the bundled list of places.
// Which ones show depends on the zoom: only the big cities from far away, towns once the map is closer; names never overlap.

import type { MapLibreMap } from "../map/maplibreloader";
import { allPlaces, type Place } from "./placesearch";

/** The smallest population shown at a zoom level. */
export function minPopAt(zoom: number): number {
  return zoom < 2 ? 5e6 : zoom < 3 ? 2e6 : zoom < 4 ? 1e6 : zoom < 5 ? 3e5 : zoom < 6 ? 1e5 : zoom < 7 ? 3e4 : zoom < 8 ? 1e4 : 0;
}

export interface Shown { place: Place; x: number; y: number; w: number; h: number }

/** Chooses what to draw: places in view and big enough for the zoom, largest first, a name skipped when its box would overlap one already placed.
 *  `width(name)` is the text's width in pixels; `project` maps a place to the screen. */
export function pickLabels(places: Place[], zoom: number, view: { w: number; h: number }, project: (p: Place) => { x: number; y: number },
  width: (name: string) => number, max = 120): Shown[] {
  const min = minPopAt(zoom), out: Shown[] = [];
  for (const p of places) {
    if (out.length >= max) break;
    if (p.pop < min) continue;
    const { x, y } = project(p);
    const w = width(p.name) + 16, h = 16;
    if (!(x >= 4 && x - 4 + w <= view.w && y >= 9 && y + 7 <= view.h)) continue; // the whole name has to fit inside the map
    const box = { x: x - 4, y: y - 9, w, h };
    if (out.some((o) => box.x < o.x + o.w && o.x < box.x + box.w && box.y < o.y + o.h && o.y < box.y + box.h)) continue;
    out.push({ place: p, x: box.x, y: box.y, w, h });
  }
  return out;
}

export const CITY_NAMES_KEY = "ls3d.citynames";
export function cityNamesOn(): boolean { try { return localStorage.getItem(CITY_NAMES_KEY) !== "off"; } catch { return true; } }

/** Puts a canvas over the map that draws the dots and names; returns a control to switch it and to take it away. */
export function cityLabels(m: MapLibreMap, host: HTMLElement, on: boolean): { set(on: boolean): void; remove(): void } {
  const cv = document.createElement("canvas");
  cv.className = "ps-cities";
  cv.setAttribute("aria-hidden", "true");
  host.appendChild(cv);
  let show = on;
  const draw = () => {
    const w = host.clientWidth, h = host.clientHeight, dpr = window.devicePixelRatio || 1;
    if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) { cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr); cv.style.width = `${w}px`; cv.style.height = `${h}px`; }
    const g = cv.getContext("2d");
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    if (!show) return;
    g.font = "12px system-ui, sans-serif";
    g.textBaseline = "middle";
    const shown = pickLabels(allPlaces(), m.getZoom(), { w, h }, (p) => m.project([p.lon, p.lat]), (n) => g.measureText(n).width);
    for (const s of shown) {
      const px = s.x + 4, py = s.y + 9;
      g.beginPath(); g.arc(px, py, 3.2, 0, Math.PI * 2);
      g.fillStyle = "#111"; g.fill(); g.lineWidth = 1.5; g.strokeStyle = "#fff"; g.stroke();
      g.lineWidth = 3; g.lineJoin = "round"; g.strokeStyle = "rgba(255,255,255,0.92)"; g.strokeText(s.place.name, px + 7, py);
      g.fillStyle = "#111"; g.fillText(s.place.name, px + 7, py);
    }
  };
  m.on("render", draw);
  draw();
  return { set(v) { show = v; draw(); }, remove() { m.off("render", draw); cv.remove(); } };
}
