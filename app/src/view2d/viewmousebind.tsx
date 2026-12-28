// The 2D view's mouse in the app: a press, a drag and a release with the primary button (or a tap on a touch screen) go to the model's
// mouse primitives, as in NetLogo; the right button (or pressing and holding a touch, or the Menu key) opens the view's menu, which is
// where turtles, patches and the globals are inspected. A recording can show the clicks as a ring that spreads from where each press was
// (Settings, Running models, "Clicks in recordings"); the recorder draws that into the frames, never over the live view.

import { editMode, selected } from "../interface/editor";
import { ipc } from "../ipc";
import { activeDoc, inspect, model, modelTab, rightOpen } from "../state";
import { showContextMenu, type MenuItem } from "../shell/menu";
import { pictureBox } from "./cards";
import { frames } from "./frames";
import {
  LONG_PRESS_MS, MouseSender, TOUCH_SLOP, turtleName, turtlesUnder, viewMenu, worldPoint,
  type ViewWorld,
} from "./viewmouse";

/** The view widget's corners and its place among the widgets (for Edit and Select). */
export interface ViewTarget extends ViewWorld { index: number }

const sender = new MouseSender((s) => {
  const m = model.value;
  return m ? ipc.mouse(m.id, s.inside, s.down, s.x, s.y) : Promise.resolve();
});

/** Opens the view's menu at a world point: the widget's items, inspect the globals, the patch and each turtle there. */
async function openViewMenu(e: MouseEvent | KeyboardEvent, d: ViewTarget, x: number, y: number, inside: boolean) {
  const m = model.value;
  const patch = inside ? { x: Math.round(x), y: Math.round(y) } : null;
  const whos = inside && frames.agents ? turtlesUnder(frames.agents, x, y).slice(0, 12) : [];
  let names: string[] = [];
  if (m && whos.length) {
    try { names = (await ipc.observe(m.id, whos.map((w) => `turtle ${w}`))).values.map((v, i) => (v.ok ? turtleName(v.text, whos[i]) : "")); } catch { /* shown without names */ }
  }
  const turtles = whos.map((who, i) => ({ who, name: names[i] || `turtle ${who}` }));
  const items = viewMenu({
    edit: () => { editMode.value = true; selected.value = d.index; rightOpen.value = true; },
    select: () => { editMode.value = true; selected.value = d.index; },
    switchTo3d: () => { activeDoc.value = "model"; modelTab.value = "landscape"; },
    inspectGlobals: () => inspect({ kind: "globals" }),
    inspectPatch: (px, py) => inspect({ kind: "patch", x: px, y: py }),
    inspectTurtle: (who) => inspect({ kind: "turtle", who }),
  }, patch, turtles) as MenuItem[];
  showContextMenu(e, "View menu", items);
}

/**
 * Binds the view's canvas: the pointer goes to the model, the right button and a long touch open the view's menu, and the keyboard's
 * Space presses the mouse at the patch chosen with the arrow keys (`cursor`). Returns a cleanup.
 */
export function bindViewMouse(c: HTMLCanvasElement, world: () => ViewTarget, cursor: () => { x: number; y: number } | null): () => void {
  let held = false;
  let longPress: { timer: number; x0: number; y0: number; done: boolean } | null = null;
  const at = (e: { clientX: number; clientY: number }) => {
    const r = c.getBoundingClientRect();
    return worldPoint(pictureBox(c), world(), e.clientX - r.left, e.clientY - r.top);
  };
  const send = (e: { clientX: number; clientY: number }) => {
    const p = at(e);
    sender.push({ inside: p.inside, down: held && p.inside, x: p.x, y: p.y });
  };
  const cancelLong = () => { if (longPress) { clearTimeout(longPress.timer); longPress = null; } };
  const onDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    held = true;
    // The release comes here even outside the view, so the model sees the button come up.
    try { c.setPointerCapture(e.pointerId); } catch { /* an old WebView: the leave event sends it */ }
    send(e);
    if (e.pointerType === "touch") {
      const ev = e;
      longPress = {
        x0: e.clientX, y0: e.clientY, done: false,
        timer: window.setTimeout(() => {
          if (!longPress) return;
          longPress.done = true;
          held = false;
          send(ev);
          const p = at(ev);
          void openViewMenu(ev, world(), p.x, p.y, p.inside);
        }, LONG_PRESS_MS),
      };
    }
  };
  const onMove = (e: PointerEvent) => {
    if (longPress && Math.hypot(e.clientX - longPress.x0, e.clientY - longPress.y0) > TOUCH_SLOP) cancelLong();
    send(e);
  };
  const onUp = (e: PointerEvent) => {
    if (e.button !== 0) return;
    if (longPress?.done) { longPress = null; return; }
    cancelLong();
    held = false;
    send(e);
  };
  const onLeave = (e: PointerEvent) => {
    if (c.hasPointerCapture?.(e.pointerId)) return;
    sender.push({ inside: false, down: false, x: 0, y: 0 });
  };
  const onCancel = () => { cancelLong(); held = false; sender.push({ inside: false, down: false, x: 0, y: 0 }); };
  const onMenu = (e: MouseEvent) => {
    // Pressing and holding a touch opens the menu by the timer above; the system's own long-press menu is not shown twice.
    if (longPress || (e as PointerEvent).pointerType === "touch") { e.preventDefault(); e.stopPropagation(); return; }
    e.preventDefault();
    e.stopPropagation();
    const p = at(e);
    void openViewMenu(e, world(), p.x, p.y, p.inside);
  };
  const onKey = (e: KeyboardEvent) => {
    const k = cursor();
    if ((e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey))) {
      const d = world();
      const p = k ?? { x: Math.round((d.minPxcor + d.maxPxcor) / 2), y: Math.round((d.minPycor + d.maxPycor) / 2) };
      void openViewMenu(e, d, p.x, p.y, true);
    } else if (e.key === " " && k && !e.repeat) {
      e.preventDefault();
      sender.push({ inside: true, down: true, x: k.x, y: k.y });
    }
  };
  const onKeyUp = (e: KeyboardEvent) => {
    const k = cursor();
    if (e.key === " " && k) { e.preventDefault(); sender.push({ inside: true, down: false, x: k.x, y: k.y }); }
  };
  c.addEventListener("pointerdown", onDown);
  c.addEventListener("pointermove", onMove);
  c.addEventListener("pointerup", onUp);
  c.addEventListener("pointerleave", onLeave);
  c.addEventListener("pointercancel", onCancel);
  c.addEventListener("lostpointercapture", (e) => { if (held) onUp(e as PointerEvent); });
  c.addEventListener("contextmenu", onMenu);
  c.addEventListener("keydown", onKey);
  c.addEventListener("keyup", onKeyUp);
  return () => {
    cancelLong();
    c.removeEventListener("pointerdown", onDown);
    c.removeEventListener("pointermove", onMove);
    c.removeEventListener("pointerup", onUp);
    c.removeEventListener("pointerleave", onLeave);
    c.removeEventListener("pointercancel", onCancel);
    c.removeEventListener("contextmenu", onMenu);
    c.removeEventListener("keydown", onKey);
    c.removeEventListener("keyup", onKeyUp);
    sender.push({ inside: false, down: false, x: 0, y: 0 });
  };
}
