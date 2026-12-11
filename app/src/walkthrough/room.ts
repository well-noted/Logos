// Making room for the walkthrough card. When a step's target fills the page (a full-page chart,
// the 3D view), the card would have to cover it. Instead the app gives up a strip at the foot of
// the window: the window's grid gets a row between the main area and the status bar, so the
// main area shrinks in both the Classic and the Modern look, and the card sits in that row,
// covering nothing and never touching the status bar. Modern's floating pieces (the mode row,
// the assistant) keep out of the strip too: they clamp to the height above it.
//
// The height is set on the root element as --wt-room, so fixed pieces (the approvals tray, the
// toast) can lift themselves by it in CSS.

import { signal } from "@preact/signals";

/** The strip's height in pixels; 0 when the walkthrough isn't making room. */
export const roomInset = signal(0);

export function setRoomInset(px: number) {
  const h = Math.max(0, Math.round(px));
  if (h === roomInset.value) return;
  roomInset.value = h;
  if (typeof document !== "undefined") {
    if (h) document.documentElement.style.setProperty("--wt-room", `${h}px`);
    else document.documentElement.style.removeProperty("--wt-room");
  }
}

/** The status bar's height (styles.css, .window's last row). */
export const STATUS_BAR = 24;

/** The window's height that floating pieces may use: all of it, or, while the walkthrough makes
 * room, what is above the strip (which sits on the status bar). */
export function usableHeight(): number {
  return window.innerHeight - (roomInset.value ? roomInset.value + STATUS_BAR : 0);
}
