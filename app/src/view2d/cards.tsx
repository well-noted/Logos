// Hover and tap cards over the 2D view (docs/view-hover.md): point at a turtle or a link that has `; @view-hover` lines and a card shows
// the values the model's author chose; a tap shows it on a touch screen, and its Inspect button inspects. A link with a card is drawn a little
// wider on a canvas of its own (not the engine's frame, so export-view and recordings are unaffected). Cards only read: every value is
// asked through `ipc.observe`.

import type { RefObject } from "preact";
import { signal } from "@preact/signals";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { frames } from "./frames";
import { HoverCard, cardBox } from "./hovercard";
import { CardController, type CardState } from "./hovercardlogic";
import { ipc } from "../ipc";
import { pickRadius } from "./pickgrid";
import { inspect, model } from "../state";
import { AgentPicker } from "./pick";
import { breedsOf, hasCards, parseHover, readCard, type AgentRef } from "./hover";
import { $t } from "../i18n";

/** The view's world, as the view widget stores it. */
export interface ViewWorld { minPxcor: number; maxPxcor: number; minPycor: number; maxPycor: number; wrapX: boolean; wrapY: boolean }

/** Whether a card is on the screen: the view's plain one-line tip steps aside while it is. */
export const cardOpen = signal(false);

/** Where the picture is inside the canvas's box (the canvas keeps its proportions, so there can be bars at the sides or the top). */
export function pictureBox(c: HTMLCanvasElement): { left: number; top: number; w: number; h: number } {
  const bw = c.clientWidth, bh = c.clientHeight;
  if (!c.width || !c.height || !bw || !bh) return { left: 0, top: 0, w: bw, h: bh };
  const s = Math.min(bw / c.width, bh / c.height), w = c.width * s, h = c.height * s;
  return { left: (bw - w) / 2, top: (bh - h) / 2, w, h };
}

/** The longest the card waits to ask again after a new tick, so the engine's share of time stays small. */
const REFRESH_MS = 300;

export function ViewCards({ canvas, d }: { canvas: RefObject<HTMLCanvasElement | null>; d: ViewWorld }) {
  const code = model.value?.code ?? "";
  const doc = useMemo(() => parseHover(code), [code]);
  const breeds = useMemo(() => breedsOf(code), [code]);
  const [state, setState] = useState<CardState | null>(null);
  const [, bump] = useState(0);
  const lit = useRef<HTMLCanvasElement>(null);
  const picker = useRef<AgentPicker | null>(null);
  const live = useRef({ doc, breeds, d });
  live.current = { doc, breeds, d };
  /** Whether the card on the screen came from a tap or the keys (so Enter and a second tap inspect it). */
  const sticky = useRef(false);
  const box = useRef<HTMLDivElement | null>(null);

  const ctrl = useMemo(() => new CardController({
    read: async (agent) => {
      const m = model.value;
      if (!m) return null;
      return readCard((r) => ipc.observe(m.id, r), live.current.doc, live.current.breeds, agent);
    },
    changed: (s) => { if (!s) sticky.current = false; cardOpen.value = !!s; setState(s); },
  }), []);
  // A card never outlives its model.
  useEffect(() => { ctrl.clear(); }, [model.value?.id, code]);

  const kinds = { turtle: hasCards(doc, breeds, "turtle"), link: hasCards(doc, breeds, "link") };
  const any = kinds.turtle || kinds.link;

  useEffect(() => {
    const c = canvas.current;
    if (!c || !any) return;
    const pickerNow = () => {
      const a = frames.agents;
      if (!a) return null;
      if (!picker.current || picker.current.seq !== a.seq) picker.current = new AgentPicker(a, live.current.d.wrapX, live.current.d.wrapY);
      return picker.current;
    };
    const toWorld = (e: PointerEvent | MouseEvent) => {
      const r = c.getBoundingClientRect(), w = live.current.d, p = pictureBox(c);
      const wx = w.maxPxcor - w.minPxcor + 1, wy = w.maxPycor - w.minPycor + 1;
      return { x: w.minPxcor - 0.5 + ((e.clientX - r.left - p.left) / p.w) * wx, y: w.maxPycor + 0.5 - ((e.clientY - r.top - p.top) / p.h) * wy, perPixel: wx / p.w };
    };
    /** The agent with a card under the pointer; its breed is not known yet, so any turtle or link counts until the model answers. */
    const agentUnder = (e: PointerEvent | MouseEvent, type: string): AgentRef | null => {
      const p = pickerNow();
      if (!p) return null;
      const g = toWorld(e);
      const found = p.agentAt(g.x, g.y, pickRadius(type) * g.perPixel, (type === "touch" ? 12 : 4) * g.perPixel);
      return found && kinds[found.kind] ? found : null;
    };

    let frame = 0, last: PointerEvent | null = null;
    const onMove = (e: PointerEvent) => {
      if (e.pointerType === "touch") return;
      last = e;
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        if (last && !sticky.current) ctrl.over(agentUnder(last, last.pointerType));
      });
    };
    const onLeave = () => { if (!sticky.current) ctrl.over(null); };
    let touched = "mouse";
    const onDown = (e: PointerEvent) => { touched = e.pointerType; };
    const onClick = (e: MouseEvent) => {
      if (touched !== "touch") return; // a mouse click goes to the model (viewmousebind.tsx); the right button inspects
      const hit = agentUnder(e, "touch");
      const open = ctrl.state?.agent;
      const again = !!hit && !!open && JSON.stringify(hit) === JSON.stringify(open);
      if (again && hit.kind === "turtle") return; // second tap: a click for the model; the card's Inspect button inspects
      e.stopImmediatePropagation();
      e.preventDefault();
      if (again) return; // a link has no inspector
      if (hit) { sticky.current = true; void ctrl.show(hit); } else ctrl.clear();
    };
    let at = -1;
    const step = async (dir: 1 | -1) => {
      const p = pickerNow();
      if (!p) return;
      const list = p.nearCenter(50);
      for (let k = 0; k < list.length; k++) {
        at = (at + dir + list.length) % list.length;
        if (!kinds[list[at].kind]) continue;
        sticky.current = true;
        await ctrl.show(list[at]);
        if (ctrl.state?.card) return;
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "]") { e.preventDefault(); void step(1); }
      else if (e.key === "[") { e.preventDefault(); void step(-1); }
      else if (e.key === "Enter" && sticky.current && ctrl.state && !ctrl.state.gone && ctrl.state.agent.kind === "turtle") {
        e.preventDefault();
        e.stopImmediatePropagation();
        inspect({ kind: "turtle", who: ctrl.state.agent.who });
      } else if (e.key === "Escape") { sticky.current = false; ctrl.clear(); }
      else if (e.key.startsWith("Arrow")) sticky.current = false;
    };
    c.addEventListener("pointermove", onMove);
    c.addEventListener("pointerleave", onLeave);
    c.addEventListener("pointerdown", onDown, true);
    c.addEventListener("click", onClick, true);
    c.addEventListener("keydown", onKey, true);
    return () => {
      c.removeEventListener("pointermove", onMove);
      c.removeEventListener("pointerleave", onLeave);
      c.removeEventListener("pointerdown", onDown, true);
      c.removeEventListener("click", onClick, true);
      c.removeEventListener("keydown", onKey, true);
      if (frame) cancelAnimationFrame(frame);
    };
  }, [canvas, any, kinds.turtle, kinds.link]);

  // The card follows its agent and asks again at each new tick (no oftener than REFRESH_MS).
  useEffect(() => {
    let lastAsk = 0, lastTick: number | null | undefined;
    return frames.subscribe(() => {
      bump((n) => n + 1);
      const t = frames.agents?.ticks;
      if (ctrl.state && t !== lastTick && performance.now() - lastAsk > REFRESH_MS) { lastAsk = performance.now(); lastTick = t; ctrl.refresh(); }
    });
  }, [ctrl]);

  // A link with a card is drawn wider.
  const litLink = state?.agent.kind === "link" && !state.gone ? state.agent : null;
  useEffect(() => {
    const cv = lit.current, f = frames.view, a = frames.agents;
    if (!cv) return;
    if (f && (cv.width !== f.width || cv.height !== f.height)) { cv.width = f.width; cv.height = f.height; }
    const ctx = cv.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, cv.width, cv.height);
    if (!litLink || !a || !picker.current) return;
    const p = picker.current;
    const sx = cv.width / (a.maxPx - a.minPx + 1), sy = cv.height / (a.maxPy - a.minPy + 1);
    const idx = (() => { for (let i = 0; i < a.links.n; i++) if (a.links.end1[i] === litLink.end1 && a.links.end2[i] === litLink.end2) return i; return -1; })();
    const e1 = p.where({ kind: "turtle", who: litLink.end1 }), e2 = p.where({ kind: "turtle", who: litLink.end2 });
    if (idx < 0 || !e1 || !e2) return;
    const c = a.links.color[idx];
    ctx.strokeStyle = `rgb(${c & 255},${(c >> 8) & 255},${(c >> 16) & 255})`;
    ctx.lineWidth = Math.max(1, a.links.thickness[idx] * sx) + 2;
    ctx.lineCap = "round";
    for (const [x0, y0, x1, y1] of p.segments(e1, e2)) {
      ctx.beginPath();
      ctx.moveTo((x0 - (a.minPx - 0.5)) * sx, (a.maxPy + 0.5 - y0) * sy);
      ctx.lineTo((x1 - (a.minPx - 0.5)) * sx, (a.maxPy + 0.5 - y1) * sy);
      ctx.stroke();
    }
  }, [litLink?.end1, litLink?.end2, state]);

  const problems = doc.leftover.map((l) => `View hover, line ${l.line}: ${l.why}.`);

  // Where the card goes: beside its agent, below it, or above when there is no room below.
  let at: { x: number; top: number } | null = null;
  const cv = canvas.current;
  if (state && cv) {
    const where = picker.current?.where(state.agent);
    if (where) {
      const w = live.current.d, wx = w.maxPxcor - w.minPxcor + 1, wy = w.maxPycor - w.minPycor + 1;
      const pb = pictureBox(cv);
      const px = cv.offsetLeft + pb.left + ((where[0] - (w.minPxcor - 0.5)) / wx) * pb.w;
      const py = cv.offsetTop + pb.top + ((w.maxPycor + 0.5 - where[1]) / wy) * pb.h;
      const size = cardBox(state);
      const x = Math.max(size.w / 2, Math.min(cv.offsetLeft + cv.clientWidth - size.w / 2, px));
      const below = py + 14 + size.h <= cv.offsetTop + cv.clientHeight;
      at = { x, top: below ? py + 14 : Math.max(cv.offsetTop, py - 14 - size.h) };
    }
  }

  return (
    <>
      <canvas ref={lit} class="view-overlay" aria-hidden="true" />
      {state && at && (
        <HoverCard state={state} at={at} setRef={(el) => { box.current = el; }}
          onInspect={sticky.current && state.agent.kind === "turtle" ? () => inspect({ kind: "turtle", who: (state.agent as { who: number }).who }) : undefined} />
      )}
      {problems.length > 0 && (
        <div class="overlay-list overlay-list-low" role="status" aria-label={$t("viewcards.view_hover")}>
          {problems.map((n) => <div key={n} class="overlay-error">{n}</div>)}
        </div>
      )}
    </>
  );
}
