import { useRef, useState } from "preact/hooks";
import { snap } from "../types";

/** The canvas's zoom and pan, and the conversions between the screen and the diagram. */
export function useChartViewport() {
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 24, y: 24 });
  const host = useRef<HTMLDivElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const contentRef = useRef<SVGGElement>(null);
  const fitted = useRef(false);
  const legendRef = useRef<SVGGElement>(null);
  const legendBox = useRef<{ height: number } | null>(null);
  /** A point on the screen in diagram coordinates. */
  const toDiagram = (cx: number, cy: number) => {
    const r = host.current?.getBoundingClientRect();
    return { x: (cx - (r?.left ?? 0) - pan.x) / zoom, y: (cy - (r?.top ?? 0) - pan.y) / zoom };
  };
  const onWheel = (e: WheelEvent) => {
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) {
      const el = host.current!.getBoundingClientRect();
      const cx = e.clientX - el.left, cy = e.clientY - el.top;
      const s = Math.min(2.5, Math.max(0.15, zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1)));
      setPan({ x: cx - ((cx - pan.x) * s) / zoom, y: cy - ((cy - pan.y) * s) / zoom });
      setZoom(s);
    } else {
      setPan({ x: pan.x - e.deltaX, y: pan.y - e.deltaY });
    }
  };
  const zoomBy = (f: number) => {
    const el = host.current;
    const cx = (el?.clientWidth ?? 0) / 2, cy = (el?.clientHeight ?? 0) / 2;
    const s = Math.min(2.5, Math.max(0.15, zoom * f));
    setPan({ x: cx - ((cx - pan.x) * s) / zoom, y: cy - ((cy - pan.y) * s) / zoom });
    setZoom(s);
  };

  /** The middle of the visible canvas, in diagram coordinates. */
  const middle = () => {
    const el = host.current;
    return { x: snap(((el?.clientWidth ?? 600) / 2 - pan.x) / zoom), y: snap(((el?.clientHeight ?? 400) / 2 - pan.y) / zoom) };
  };
  const screen = (p: { x: number; y: number }) => ({ left: pan.x + p.x * zoom, top: pan.y + p.y * zoom });
  return { zoom, setZoom, pan, setPan, host, svgRef, contentRef, fitted, legendRef, legendBox, toDiagram, onWheel, zoomBy, middle, screen };
}
