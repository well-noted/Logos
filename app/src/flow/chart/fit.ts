import { useEffect } from "preact/hooks";
import { type S3 } from "./context";

/** Fits the diagram to the window, the first time it is read and when asked. */
export function useFitToWindow(c: Pick<S3, "d" | "setZoom" | "setPan" | "host" | "fitted" | "legendBox" | "top" | "pos">) {
  const { d, setZoom, setPan, host, fitted, legendBox, top, pos } = c;
  // Fit the diagram to the window; the first time, no smaller than a size that can be read,
  // starting from the top left.
  const fit = (readable = false) => {
    const el = host.current;
    if (!el || top.length === 0) return;
    const xs = top.map((b) => pos(b).x), ys = top.map((b) => pos(b).y);
    const x1 = Math.max(...top.map((b) => pos(b).x + b.width)), y1 = Math.max(...top.map((b) => pos(b).y + b.height));
    const x0 = Math.min(...xs), y0 = Math.min(...ys);
    // The legend covers the bottom of the canvas.
    const below = legendBox.current ? legendBox.current.height + 16 : 0;
    const whole = Math.min((el.clientWidth - 48) / (x1 - x0 || 1), (el.clientHeight - 48 - below) / (y1 - y0 || 1));
    const s = Math.min(1.25, Math.max(readable ? 0.75 : 0.15, whole));
    setZoom(s);
    setPan({ x: 24 - x0 * s, y: 24 - y0 * s });
  };
  useEffect(() => {
    if (d && !fitted.current && host.current) { fitted.current = true; fit(true); }
  }, [d]);
  return { fit };
}
