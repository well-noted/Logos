import { useEffect } from "preact/hooks";
import { type S3 } from "./context";

/** Fitting the chart to the screen, and zooming it. */
export function useFlowViewport(c: Pick<S3, "setView" | "host" | "fitted" | "d" | "conceptView" | "top">) {
  const { setView, host, fitted, d, conceptView, top } = c;
  // ---- moving and zooming ------------------------------------------------------------------
  const bounds = () => {
    if (!top.length) return null;
    const x0 = Math.min(...top.map((b) => b.x)), y0 = Math.min(...top.map((b) => b.y));
    const x1 = Math.max(...top.map((b) => b.x + b.width)), y1 = Math.max(...top.map((b) => b.y + b.height));
    return { x0, y0, x1, y1 };
  };

  // The whole chart in view; the first time, no smaller than can be read, from the top left.
  const fit = (readable = false) => {
    const el = host.current, b = bounds();
    if (!el || !b) return;
    const whole = Math.min((el.clientWidth - 32) / (b.x1 - b.x0 || 1), (el.clientHeight - 32) / (b.y1 - b.y0 || 1));
    const s = Math.min(1.25, Math.max(readable ? 0.6 : 0.08, whole));
    setView({ zoom: s, x: s > whole ? 16 - b.x0 * s : (el.clientWidth - (b.x1 - b.x0) * s) / 2 - b.x0 * s, y: 28 - b.y0 * s });
  };

  useEffect(() => { if (d && !fitted.current && host.current) { fitted.current = true; fit(true); } }, [d, conceptView]);

  const zoomAt = (f: number, cx: number, cy: number) => {
    setView((v) => {
      const nz = Math.min(3, Math.max(0.08, v.zoom * f));
      return { zoom: nz, x: cx - ((cx - v.x) * nz) / v.zoom, y: cy - ((cy - v.y) * nz) / v.zoom };
    });
  };

  const zoomBy = (f: number) => { const el = host.current; if (el) zoomAt(f, el.clientWidth / 2, el.clientHeight / 2); };
  return { fit, zoomAt, zoomBy };
}
