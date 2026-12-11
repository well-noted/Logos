import { useEffect } from "preact/hooks";
import { inspect, setCode as setModelCode } from "../../state";
import { coordAt, formatCoord } from "../logic";
import { parseHintDoc, writeHints } from "../../view3d/hintdoc";
import { type Canal } from "../water";
import { cardSpot, type Box } from "../../map/featurelabels";
import { pickRadius } from "../../view2d/pickgrid";
import { type S4 } from "./context";

/** Hover and tap cards for turtles, the canals' names under the pointer, and the picture's keys and clicks. */
export function useTurtleCards(c: Pick<S4,
  "m" | "size" | "hover" | "georefNow" | "hoverOn" | "hcard" | "hcardRef" | "hcardEl" | "hcardSticky" | "cardCtl" | "setCanalTip" |
  "canalsNow" | "canalNames" | "setPanelOpen" | "placing" | "setPlacing" | "picking" | "setPicking" | "setPanelFocus" | "showTurtles" |
  "host" | "scene" | "solo" | "comparing" | "live" | "cardFrame" | "cardLast" | "down" | "cardStep" | "ask">) {
  const {
    m, size, hover, georefNow, hoverOn, hcard, hcardRef, hcardEl, hcardSticky, cardCtl, setCanalTip, canalsNow, canalNames, setPanelOpen,
    placing, setPlacing, picking, setPicking, setPanelFocus, showTurtles, host, scene, solo, comparing, live, cardFrame, cardLast, down,
    cardStep, ask
  } = c;
  /** The canal nearest the pointer (within a couple of patches) by its name, or null. */
  function canalAt(e: PointerEvent): { text: string; x: number; y: number } | null {
    const s = scene.current, box = host.current?.getBoundingClientRect();
    if (!s || !box || !live.current.natural || !canalsNow.current.length) return null;
    const p = s.pickTerrain(e.clientX, e.clientY);
    if (!p) return null;
    let best: { c: Canal; d: number } | null = null;
    for (const c of canalsNow.current) for (const [x, y] of c.pts) {
      const d = Math.hypot(x - p.px, y - p.py);
      if (!best || d < best.d) best = { c, d };
    }
    if (!best || best.d > 2.5) return null;
    const name = canalNames[best.c.id - 1];
    return name ? { text: name, x: e.clientX - box.left, y: e.clientY - box.top } : null;
  }

  /** Whether the pointer is over the live picture (cards are never drawn on the recording beside it in Compare and Open). */
  function onLivePane(e: PointerEvent): boolean {
    if (live.current.comparing && live.current.solo) return false;
    const r = host.current?.getBoundingClientRect();
    return !!r && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
  }

  /** A move of the mouse or pen: one look for a turtle per animation frame, and only once the pointer has moved more than 2 px. */
  function pointCards(e: PointerEvent) {
    if (!hoverOn || e.pointerType === "touch" || hcardSticky.current) return;
    const was = cardLast.current;
    if (was && Math.hypot(e.clientX - was.x, e.clientY - was.y) <= 2) return;
    cardLast.current = { e, x: e.clientX, y: e.clientY };
    if (cardFrame.current) return;
    cardFrame.current = requestAnimationFrame(() => {
      cardFrame.current = 0;
      const ev = cardLast.current?.e;
      if (!ev) return;
      // A name on the map belongs to what the pointer is on directly, and wins.
      if ((ev.target as HTMLElement | null)?.closest?.(".ls3d-label, .ls3d-legend, .ls3d-cmpbar, .lpb, .hover-card") || !onLivePane(ev)) { cardCtl.over(null); return; }
      const who = scene.current?.pickNear(ev.clientX, ev.clientY, pickRadius(ev.pointerType));
      cardCtl.over(who === null || who === undefined ? null : { kind: "turtle", who });
    });
  }

  /** Puts the open card beside its turtle, clear of the names and panels on the picture; it follows the camera (called as the picture is drawn). */
  function placeCard() {
    const el = hcardEl.current, s = scene.current, st = hcardRef.current, box = host.current?.getBoundingClientRect();
    if (!el || !s || !st || !box || st.agent.kind !== "turtle") return;
    const mp = s.markerPoint(st.agent.who);
    const base = mp && s.project(mp.px, mp.py), top = mp && s.project(mp.px, mp.py, 0.5 + Math.min(10, mp.size));
    if (!base || !top) { el.style.visibility = "hidden"; return; }
    const at: Box = [base.x - 6, Math.min(base.y, top.y) - 4, base.x + 6, Math.max(base.y, top.y) + 4];
    const rel = (q: DOMRect): Box => [q.left - box.left, q.top - box.top, q.right - box.left, q.bottom - box.top];
    const avoid = [...(host.current?.parentElement?.querySelectorAll<HTMLElement>(".ls3d-label, .ls3d-title, .ls3d-legend, .ls3d-cmpbar, .lpb") ?? [])]
      .filter((x) => x.offsetParent !== null).map((x) => rel(x.getBoundingClientRect()));
    const spot = cardSpot(at, { w: el.offsetWidth, h: el.offsetHeight }, { w: box.width, h: box.height }, avoid, false);
    el.style.left = `${spot.x}px`;
    el.style.top = `${spot.top}px`;
    el.style.visibility = "visible";
  }

  function onPointerMove(e: PointerEvent) {
    pointCards(e);
    if (!hcardRef.current) setCanalTip(canalAt(e));
    const g = georefNow.current, s = scene.current;
    if (!hover.current || !g || !s) return;
    const p = s.pickTerrain(e.clientX, e.clientY);
    if (!p) { hover.current.textContent = ""; return; }
    const [x, y] = coordAt(g, p.px, p.py);
    hover.current.textContent = formatCoord(g, x, y);
  }

  // A card never outlives its model, its turtles being shown, or a recording shown alone; it is placed again when it changes.
  useEffect(() => { cardCtl.clear(); }, [m?.id, m?.code, showTurtles, comparing && solo]);

  useEffect(() => { if (hcard) setCanalTip(null); placeCard(); }, [hcard]);

  async function stepCards(dir: 1 | -1) {
    const list = scene.current?.nearCenter(50) ?? [];
    for (let k = 0; k < list.length; k++) {
      cardStep.current = (cardStep.current + dir + list.length) % list.length;
      hcardSticky.current = true;
      await cardCtl.show({ kind: "turtle", who: list[cardStep.current] });
      if (hcardRef.current?.card) return;
    }
  }

  function onViewKey(e: KeyboardEvent) {
    if (e.target !== e.currentTarget || !hoverOn) return;
    if (e.key === "]") { e.preventDefault(); void stepCards(1); }
    else if (e.key === "[") { e.preventDefault(); void stepCards(-1); }
    else if (e.key === "Enter" && hcardRef.current && hcardRef.current.agent.kind === "turtle") { e.preventDefault(); inspect({ kind: "turtle", who: hcardRef.current.agent.who }); }
    else if (e.key === "Escape") cardCtl.clear();
  }

  function onPointerUp(e: PointerEvent) {
    const d = down.current;
    down.current = null;
    if (!d || Math.hypot(e.clientX - d[0], e.clientY - d[1]) > 4) return;
    if (picking && size) {
      const variable = picking, p = scene.current?.pickTerrain(e.clientX, e.clientY);
      setPicking(null);
      if (p) void ask([variable]).then((g) => {
        const x = Math.min(size.w - 1, Math.max(0, Math.round(p.px))), y = Math.min(size.h - 1, Math.max(0, Math.round(p.py)));
        const v = g.columns[0][y * size.w + x];
        if (Number.isFinite(v)) { setPanelFocus({ variable, value: v }); setPanelOpen(true); }
      }).catch(() => {});
      return;
    }
    if (placing && m) {
      const g = georefNow.current, p = scene.current?.pickTerrain(e.clientX, e.clientY);
      if (g && p) {
        const [x, y] = coordAt(g, p.px, p.py);
        const doc = parseHintDoc(m.code);
        doc.places.push({ x: Math.round(x), y: Math.round(y), label: "New place", note: null });
        void setModelCode(writeHints(m.code, doc));
      }
      setPlacing(false);
      return;
    }
    if (e.pointerType === "touch" && hoverOn && onLivePane(e)) {
      // A tap on a turtle with a card shows the card; a second tap on it inspects; a tap anywhere else clears the card.
      const hit = scene.current?.pickNear(e.clientX, e.clientY, pickRadius("touch"));
      const open = hcardRef.current?.agent;
      if (hit !== null && hit !== undefined) {
        if (open && open.kind === "turtle" && open.who === hit) { inspect({ kind: "turtle", who: hit }); return; }
        hcardSticky.current = true;
        void cardCtl.show({ kind: "turtle", who: hit }).then(() => { if (!hcardRef.current) inspect({ kind: "turtle", who: hit }); });
        return;
      }
      if (open) { cardCtl.clear(); return; }
    }
    const who = scene.current?.pick(e.clientX, e.clientY);
    if (who !== null && who !== undefined) inspect({ kind: "turtle", who });
    else setCanalTip(canalAt(e)); // a tap on a canal names it, and a tap elsewhere clears it
  }
  return { placeCard, onPointerMove, onViewKey, onPointerUp };
}
