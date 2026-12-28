// The 2D view's mouse, for the model's mouse primitives (`mouse-down?`, `mouse-inside?`, `mouse-xcor`, `mouse-ycor`): where the pointer
// is in world coordinates, whether it is over the world, and the order the changes reach the engine in. The rules the primitives follow
// (the button reads as up outside the view; outside, the coordinates are the last ones inside) are the engine's (crates/
// logos-engine-native/src/mouse.rs); this only says where the pointer is and whether the primary button is held. Pure logic: runs under node.

/** The world's patch corners, as the view widget gives them. */
export interface ViewWorld { minPxcor: number; maxPxcor: number; minPycor: number; maxPycor: number }

/** Where the world's picture is inside the canvas element, in CSS pixels. */
export interface PictureBox { left: number; top: number; w: number; h: number }

/** What the view says to the engine: whether the pointer is over the world, whether the primary button is held, and where. */
export interface MouseState { inside: boolean; down: boolean; x: number; y: number }

/**
 * The pointer at (`px`, `py`), in CSS pixels from the canvas element's corner, in world coordinates. Over the world, x is in
 * [min-pxcor - 0.5, max-pxcor + 0.5) and y in [min-pycor - 0.5, max-pycor + 0.5), so `patch mouse-xcor mouse-ycor` is always a patch
 * of the world, as it is in NetLogo; on the picture's top and right edges a coordinate would round to the next patch, so they count as
 * outside.
 */
export function worldPoint(box: PictureBox, d: ViewWorld, px: number, py: number): { inside: boolean; x: number; y: number } {
  const wx = d.maxPxcor - d.minPxcor + 1, wy = d.maxPycor - d.minPycor + 1;
  const fx = (px - box.left) / box.w, fy = (py - box.top) / box.h;
  const x = d.minPxcor - 0.5 + fx * wx;
  const y = d.maxPycor + 0.5 - fy * wy;
  const inside = box.w > 0 && box.h > 0 && fx >= 0 && fx < 1 && fy > 0 && fy <= 1;
  return { inside, x, y };
}

/** Where a world point is in the picture, in CSS pixels from the canvas element's corner (for drawing at a click). */
export function picturePoint(box: PictureBox, d: ViewWorld, x: number, y: number): { left: number; top: number } {
  const wx = d.maxPxcor - d.minPxcor + 1, wy = d.maxPycor - d.minPycor + 1;
  return { left: box.left + ((x - (d.minPxcor - 0.5)) / wx) * box.w, top: box.top + ((d.maxPycor + 0.5 - y) / wy) * box.h };
}

/**
 * Sends the view's mouse to the engine one change at a time, in order, so a press and its release never arrive the other way round.
 * While a send is under way, moves that change neither the button nor `inside` replace one another: only the latest place goes.
 */
export class MouseSender {
  private queue: MouseState[] = [];
  private busy = false;
  private last: MouseState | null = null;

  constructor(private readonly send: (s: MouseState) => Promise<unknown>) {}

  push(s: MouseState): void {
    const prev = this.queue.at(-1) ?? this.last;
    if (prev && prev.inside === s.inside && prev.down === s.down && prev.x === s.x && prev.y === s.y) return;
    const tail = this.queue.at(-1);
    if (tail && tail.inside === s.inside && tail.down === s.down) this.queue[this.queue.length - 1] = s;
    else this.queue.push(s);
    void this.pump();
  }

  /** Resolves when everything pushed so far has been sent. */
  async idle(): Promise<void> {
    while (this.busy || this.queue.length) await new Promise((r) => setTimeout(r, 1));
  }

  private async pump(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      while (this.queue.length) {
        const s = this.queue.shift()!;
        this.last = s;
        try { await this.send(s); } catch { /* the model closed or runs on NetLogo: nothing to tell */ }
      }
    } finally {
      this.busy = false;
    }
  }
}

/** How long a touch is held, without moving more than `TOUCH_SLOP` pixels, before it opens the view's menu. */
export const LONG_PRESS_MS = 550;
export const TOUCH_SLOP = 10;

/** The turtles under a point, nearest first: each one whose drawn size (at least a patch) covers the point. */
export function turtlesUnder(a: { n: number; who: ArrayLike<number>; xcor: ArrayLike<number>; ycor: ArrayLike<number>; size?: ArrayLike<number>; hidden: ArrayLike<number> },
  x: number, y: number): number[] {
  const hits: [number, number][] = [];
  for (let i = 0; i < a.n; i++) {
    if (a.hidden[i]) continue;
    const r = Math.max(0.5, (a.size?.[i] ?? 1) / 2);
    const dx = a.xcor[i] - x, dy = a.ycor[i] - y, d = dx * dx + dy * dy;
    if (d <= r * r) hits.push([d, a.who[i]]);
  }
  return hits.sort((p, q) => p[0] - q[0] || p[1] - q[1]).map(([, who]) => who);
}

/** What one item of the view's menu does (the app fills these in; a test gives its own). */
export interface ViewMenuActions {
  edit: () => void;
  select: () => void;
  switchTo3d: () => void;
  inspectGlobals: () => void;
  inspectPatch: (x: number, y: number) => void;
  inspectTurtle: (who: number) => void;
}

export type ViewMenuItem = { label: string; run: () => void } | { label: string; items: ViewMenuItem[] } | "separator";

/**
 * The view's right-click menu, as NetLogo's: the widget's own items, then inspect the globals, the patch under the pointer and each
 * turtle there (a submenu each, named as NetLogo prints the turtle: `house 13`). NetLogo's Copy View, Export View and Copy Widget are
 * left out: the app has no function for them yet.
 */
export function viewMenu(act: ViewMenuActions, patch: { x: number; y: number } | null, turtles: { who: number; name: string }[]): ViewMenuItem[] {
  const items: ViewMenuItem[] = [
    { label: "Edit...", run: act.edit },
    { label: "Select", run: act.select },
    "separator",
    { label: "Switch to 3D View", run: act.switchTo3d },
    "separator",
    { label: "inspect globals", run: act.inspectGlobals },
  ];
  if (patch) items.push({ label: `inspect patch ${patch.x} ${patch.y}`, run: () => act.inspectPatch(patch.x, patch.y) });
  for (const t of turtles) items.push({ label: t.name, items: [{ label: `inspect ${t.name}`, run: () => act.inspectTurtle(t.who) }] });
  return items;
}

/** A turtle's name as NetLogo prints it, from what the engine prints for `turtle N`: `(house 13)` is `house 13`. */
export function turtleName(printed: string, who: number): string {
  const m = /^\((.+)\)$/.exec(printed.trim());
  return m ? m[1] : `turtle ${who}`;
}

/** The setting for clicks in a recording: not shown (the default), or a ring that spreads and fades where each press was. */
export type RecordClicks = "invisible" | "pulse";
export function recordClicks(setting: unknown): RecordClicks {
  return setting === "pulse" ? "pulse" : "invisible";
}
