import { useEffect, useRef } from "preact/hooks";
import { api } from "../api";
import { HOLD_MS, GRID } from "./support";
import { type S4 } from "./context";

/** Touch: one finger pans, two zoom, and a block held and then dragged is moved. */
export function useFlowGestures(c: Pick<S4,
  "id" | "level" | "setSelected" | "setNote" | "zoom" | "setView" | "host" | "setMoved" | "setDragging" | "pointers" | "gesture" |
  "shownChart" | "byId" | "zoomAt">) {
  const { id, level, setSelected, setNote, zoom, setView, host, setMoved, setDragging, pointers, gesture, shownChart, byId, zoomAt } = c;
  const latest = useRef({ byId, zoom, level });

  latest.current = { byId, zoom, level };

  const stopHold = () => {
    const g = gesture.current;
    if (g.hold) { clearTimeout(g.hold); g.hold = null; }
  };

  /** After the hold: the block under the finger (a row's block for a row) follows it. */
  const startDrag = (target: string) => {
    const { byId: blocks, level: lv } = latest.current;
    const b0 = blocks.get(target);
    const b = b0?.container ? blocks.get(b0.container) : b0;
    if (!b) return;
    if (lv !== "edit") {
      setNote("Moving blocks needs Edit. Choose Edit for this phone in Logos: Settings, Mobile companion.");
      return;
    }
    gesture.current.drag = { id: b.id, x0: b.x, y0: b.y, at: { x: b.x, y: b.y } };
    gesture.current.moved = true;
    setDragging(b.id);
    setNote(null);
    try { navigator.vibrate?.(15); } catch { /* no vibration here */ }
  };

  const local = (e: { clientX: number; clientY: number }) => {
    const r = host.current!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  const onDown = (e: PointerEvent) => {
    try { host.current?.setPointerCapture(e.pointerId); } catch { /* the pointer has already gone */ }
    const p = local(e);
    pointers.current.set(e.pointerId, p);
    const ps = [...pointers.current.values()];
    const g = gesture.current;
    stopHold();
    if (ps.length === 1) {
      const target = (e.target as Element).closest("[data-block]")?.getAttribute("data-block") ?? null;
      Object.assign(g, { start: p, moved: false, dist: 0, target, drag: null });
      if (target) g.hold = setTimeout(() => { g.hold = null; if (!g.moved && pointers.current.size === 1) startDrag(target); }, HOLD_MS);
    } else if (!g.drag) {
      g.moved = true;
      g.dist = Math.hypot(ps[0].x - ps[1].x, ps[0].y - ps[1].y);
    }
  };

  const onMove = (e: PointerEvent) => {
    const before = pointers.current.get(e.pointerId);
    if (!before) return;
    const now = local(e);
    pointers.current.set(e.pointerId, now);
    const ps = [...pointers.current.values()];
    const g = gesture.current;
    if (g.drag) {
      const { id: bid, x0, y0 } = g.drag;
      const z = latest.current.zoom;
      const at = { x: x0 + (now.x - g.start.x) / z, y: y0 + (now.y - g.start.y) / z };
      g.drag.at = at;
      setMoved((m) => ({ ...m, [bid]: at }));
      return;
    }
    if (ps.length === 1) {
      if (Math.hypot(now.x - g.start.x, now.y - g.start.y) > 8) { g.moved = true; stopHold(); }
      setView((v) => ({ ...v, x: v.x + now.x - before.x, y: v.y + now.y - before.y }));
    } else if (ps.length === 2) {
      const dist = Math.hypot(ps[0].x - ps[1].x, ps[0].y - ps[1].y);
      if (g.dist > 0) zoomAt(dist / g.dist, (ps[0].x + ps[1].x) / 2, (ps[0].y + ps[1].y) / 2);
      g.dist = dist;
    }
  };

  const onUp = (e: PointerEvent) => {
    if (!pointers.current.delete(e.pointerId)) return;
    stopHold();
    const g = gesture.current;
    if (g.drag) {
      if (pointers.current.size === 0) void drop(g.drag.id);
      return;
    }
    if (pointers.current.size === 0 && !g.moved) setSelected(g.target);
  };

  /** Puts a dragged block on the grid and saves where it is. */
  const drop = async (bid: string) => {
    const g = gesture.current;
    const at = g.drag?.at;
    g.drag = null;
    setDragging(null);
    if (!at) return;
    const x = Math.round(at.x / GRID) * GRID, y = Math.round(at.y / GRID) * GRID;
    setMoved((m) => ({ ...m, [bid]: { x, y } }));
    try {
      await api("POST", "/api/flow/move", { id, chart: shownChart, blocks: [{ id: bid, x, y }] });
    } catch (err) {
      setMoved((m) => { const { [bid]: _, ...rest } = m; return rest; });
      setNote(err instanceof Error ? err.message : String(err));
    }
  };

  const onWheel = (e: WheelEvent) => { e.preventDefault(); const p = local(e); zoomAt(e.deltaY < 0 ? 1.15 : 1 / 1.15, p.x, p.y); };

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  });
  return { stopHold, onDown, onMove, onUp };
}
