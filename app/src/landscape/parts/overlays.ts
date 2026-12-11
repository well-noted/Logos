import { useEffect } from "preact/hooks";
import { formatLength, niceLength, patchGroundMeters } from "../logic";
import { type LandscapeScene } from "../scene";
import { $t } from "../../i18n";
import { type S5 } from "./context";

/** What follows the camera each frame: the compass, the scale bar, the pointer's readout, the labels and the cards. */
export function useOverlayDrawing(c: Pick<S5,
  "georef" | "north" | "bar" | "georefNow" | "labels" | "counts" | "scene" | "comparing" | "host2" | "scene2" | "labelEls2" | "live" |
  "placeLabels" | "placeCard">) {
  const { georef, north, bar, georefNow, labels, counts, scene, comparing, host2, scene2, labelEls2, live, placeLabels, placeCard } = c;
  /** The other side's place names, at their points as its camera (the same as the left's) shows them, shifted to its pane. */
  function placeLabels2(s2: LandscapeScene) {
    const pane = host2.current;
    if (!pane) return;
    const off = pane.offsetLeft, w = pane.clientWidth, h = pane.clientHeight;
    labels.filter((l) => l.kind === "place" || l.kind === "river").forEach((l, i) => {
      const el = labelEls2.current[i];
      if (!el) return;
      const p = s2.project(l.px, l.py);
      if (!p || p.x < 0 || p.y < 0 || p.x > w || p.y > h) { el.style.display = "none"; return; }
      el.style.display = "block";
      el.style.transform = `translate(${Math.round(p.x + off)}px, ${Math.round(p.y)}px)`;
    });
  }

  // The compass and scale bar follow the camera; the readout follows the pointer.
  function updateOverlays() {
    const s = live.current.comparing && live.current.solo && scene2.current ? scene2.current : scene.current;
    if (!s) return;
    if (counts.current) {
      const c = s.turtleCounts();
      counts.current.textContent = c.shapes + c.spheres > 0 ? $t("landscape3d.shapes_as_shapes_spheres_as", { shapes: c.shapes.toLocaleString("en-US"), spheres: c.spheres.toLocaleString("en-US") }) : "";
    }
    if (north.current) north.current.style.transform = `rotate(${s.azimuth()}rad)`;
    placeLabels(s);
    placeCard();
    const g = georefNow.current;
    if (bar.current) {
      const ground = g ? patchGroundMeters(g) : null;
      if (!g || ground === null) { bar.current.style.display = "none"; return; }
      const perPx = s.patchesPerPixel() * ground; // meters across one pixel
      const len = niceLength(perPx * 140);
      bar.current.style.display = "block";
      bar.current.style.width = `${Math.max(8, len / perPx)}px`;
      bar.current.dataset.label = formatLength(len);
    }
  }

  useEffect(() => { if (scene.current) scene.current.onDraw = updateOverlays; updateOverlays(); const s2 = scene2.current; if (s2) { s2.onDraw = () => placeLabels2(s2); placeLabels2(s2); } }, [scene.current, georef, labels, comparing]);
  return { placeLabels2, updateOverlays };
}
