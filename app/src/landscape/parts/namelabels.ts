import { type LandscapeScene } from "../scene";
import { cardSize, cardSpot, type Box } from "../../map/featurelabels";
import { CANAL_NAMES_BELOW } from "./support";
import { type S3 } from "./context";

/** The names on the map: their places on the picture, the outline of what one points at, and the card beside it. */
export function useNameLabels(c: Pick<S3,
  "canalsNow" | "labels" | "setNameHover" | "nameHoverRef" | "nameShapes" | "nameLine" | "nameLineHalo" | "setNameCard" | "labelEls" |
  "host" | "scene">) {
  const { canalsNow, labels, setNameHover, nameHoverRef, nameShapes, nameLine, nameLineHalo, setNameCard, labelEls, host, scene } = c;
  /**
   * Puts each label at its point on the screen. Names that would land on one another do not: the more important one (a place,
   * then a name from the names file, then the river, then a canal) keeps its spot, a later one moves up or down by a line if there is room, and is hidden if not.
   */
  function placeLabels(s: LandscapeScene) {
    const order = ["place", "feature", "river", "canal"];
    drawNameOutline(s);
    const hostW = host.current?.clientWidth ?? 0, hostH = host.current?.clientHeight ?? 0;
    const placed: { x0: number; y0: number; x1: number; y1: number }[] = [];
    const idx = labels.map((_, i) => i).sort((a, b) => order.indexOf(labels[a].kind) - order.indexOf(labels[b].kind) || a - b);
    for (const i of idx) {
      const el = labelEls.current[i];
      if (!el) continue;
      const p = s.project(labels[i].px, labels[i].py);
      if (!p || p.x < 0 || p.y < 0 || p.x > hostW || p.y > hostH || (labels[i].kind === "canal" && s.patchesPerPixel() > CANAL_NAMES_BELOW)) { el.style.display = "none"; continue; }
      el.style.display = "block";
      const w = el.offsetWidth, h = el.offsetHeight || 16;
      // The label's box sits 8 px right of and 22 px above its point (see .ls3d-label).
      let done = false;
      for (const dy of [0, -(h + 2), h + 2, -2 * (h + 2), 2 * (h + 2)]) {
        const box = { x0: p.x + 8, y0: p.y - 22 + dy, x1: p.x + 8 + w, y1: p.y - 22 + dy + h };
        if (placed.some((q) => box.x0 < q.x1 + 2 && box.x1 > q.x0 - 2 && box.y0 < q.y1 + 1 && box.y1 > q.y0 - 1)) continue;
        placed.push(box);
        el.style.transform = `translate(${Math.round(p.x)}px, ${Math.round(p.y + dy)}px)`;
        done = true;
        break;
      }
      if (!done) el.style.display = "none";
    }
  }

  /** The outline of what the name pointed at names, projected onto the picture each frame: the canal's path, or the river's edge. */
  function drawNameOutline(s: LandscapeScene) {
    const a = nameLine.current, b = nameLineHalo.current;
    if (!a || !b) return;
    const i = nameHoverRef.current;
    const shp = i !== null ? nameShapes.current[i] : null;
    let d = "";
    if (shp?.canal != null) {
      const c = canalsNow.current.find((x) => x.id === shp.canal);
      if (c) d = c.pts.map(([x, y], k) => { const p = s.project(x, y); return p ? `${k ? "L" : "M"}${p.x.toFixed(1)},${p.y.toFixed(1)}` : ""; }).join("");
    } else if (shp?.river) {
      const out: string[] = [];
      for (const [x0, y0, x1, y1] of shp.river) {
        const p = s.project(x0, y0), q = s.project(x1, y1);
        if (p && q) out.push(`M${p.x.toFixed(1)},${p.y.toFixed(1)}L${q.x.toFixed(1)},${q.y.toFixed(1)}`);
      }
      d = out.join("");
    }
    a.setAttribute("d", d);
    b.setAttribute("d", d);
  }

  /** Points at one of the file's names: it goes full strength, the others fade, its feature is outlined and its card shows beside it. */
  function pointAtName(i: number | null, el?: HTMLElement | null) {
    setNameHover(i);
    nameHoverRef.current = i;
    const s = scene.current;
    if (s) drawNameOutline(s);
    const box = host.current?.getBoundingClientRect();
    if (i === null || !el || !box) { setNameCard(null); return; }
    const r = el.getBoundingClientRect();
    const shp = nameShapes.current[i];
    // Better on the side of the name away from its canal, and above a river's name (it sits beside the river, below or on it).
    let preferUp = false;
    if (shp && s) {
      const lbl = labels.find((l) => l.feature === i);
      const c = shp.canal != null ? canalsNow.current.find((x) => x.id === shp.canal) : null;
      if (c && lbl) {
        let best: [number, number] | null = null, bd = Infinity;
        for (const [x, y] of c.pts) { const dd = (x - lbl.px) ** 2 + (y - lbl.py) ** 2; if (dd < bd) { bd = dd; best = [x, y]; } }
        const p = best && s.project(best[0], best[1]);
        if (p) preferUp = p.y > r.top - box.top + r.height / 2;
      } else if (shp.river) preferUp = true;
    }
    // Clear of the other names and notes on the picture, the title, the key and the player bar, as they are on the screen now.
    const rel = (q: DOMRect): Box => [q.left - box.left, q.top - box.top, q.right - box.left, q.bottom - box.top];
    const avoid = [...(host.current?.querySelectorAll<HTMLElement>(".ls3d-label, .ls3d-title, .ls3d-legend, .ls3d-cmpbar, .lpb") ?? [])]
      .filter((e) => e !== el && e.offsetParent !== null).map((e) => rel(e.getBoundingClientRect()));
    const size = shp ? cardSize(shp.label) : { w: 260, h: 70 };
    const spot = cardSpot(rel(r), size, { w: box.width, h: box.height }, avoid, preferUp);
    setNameCard({ i, x: spot.x, y: spot.top, up: spot.up, w: size.w });
  }
  return { placeLabels, pointAtName };
}
