// Which turtle or link of the 2D view is under the pointer, from the latest agent state: a grid over the turtles (built once per frame), the
// links by their drawn segments (linkpick.ts). Reads the frame only; nothing here asks the model anything.

import type { AgentState } from "./frames";
import { drawnSegments, pickLink, type WorldBox } from "./linkpick";
import { PointGrid, cellFor } from "./pickgrid";
import type { AgentRef } from "./hover";

export class AgentPicker {
  private readonly grid: PointGrid;
  private readonly at = new Map<number, [number, number]>();
  readonly world: WorldBox;
  /** The frame this was built from. */
  readonly seq: number;

  constructor(readonly a: AgentState, wrapX: boolean, wrapY: boolean) {
    this.seq = a.seq;
    this.world = { minPxcor: a.minPx, maxPxcor: a.maxPx, minPycor: a.minPy, maxPycor: a.maxPy, wrapX, wrapY };
    const xs = new Float64Array(a.n), ys = new Float64Array(a.n);
    for (let i = 0; i < a.n; i++) {
      this.at.set(a.who[i], [a.xcor[i], a.ycor[i]]);
      // A hidden turtle cannot be pointed at.
      xs[i] = a.hidden[i] ? NaN : a.xcor[i];
      ys[i] = a.hidden[i] ? NaN : a.ycor[i];
    }
    const w = a.maxPx - a.minPx + 1, h = a.maxPy - a.minPy + 1;
    this.grid = new PointGrid(xs, ys, a.minPx - 0.5, a.minPy - 0.5, w, h, cellFor(w * h));
  }

  /** The index of the turtle nearest (x, y) within `radius` patches, or null. */
  turtleAt(x: number, y: number, radius: number): number | null {
    return this.grid.near(x, y, radius)[0] ?? null;
  }

  /** The index of the link nearest (x, y) within `radius` patches, or null. */
  linkAt(x: number, y: number, radius: number): number | null {
    const l = this.a.links;
    return pickLink([x, y], l, (who) => this.at.get(who) ?? null, this.world, radius);
  }

  /** The agent under the point: a turtle before a link. */
  agentAt(x: number, y: number, radiusPatches: number, linkRadiusPatches: number): AgentRef | null {
    const t = this.turtleAt(x, y, radiusPatches);
    if (t !== null) return { kind: "turtle", who: this.a.who[t] };
    const k = this.linkAt(x, y, linkRadiusPatches);
    return k === null ? null : { kind: "link", end1: this.a.links.end1[k], end2: this.a.links.end2[k] };
  }

  /** Where an agent is now, in patch coordinates (a link's middle, on its drawn segment); null when it is gone. */
  where(agent: AgentRef): [number, number] | null {
    if (agent.kind === "turtle") return this.at.get(agent.who) ?? null;
    const a = this.at.get(agent.end1), b = this.at.get(agent.end2);
    if (!a || !b) return null;
    const [x0, y0, x1, y1] = drawnSegments(a, b, this.world)[0];
    return [(x0 + x1) / 2, (y0 + y1) / 2];
  }

  /** The pieces a link between two points is drawn as (two where it crosses the edge of a world that wraps). */
  segments(a: [number, number], b: [number, number]): [number, number, number, number][] {
    return drawnSegments(a, b, this.world);
  }

  /** Every agent that is on the picture, nearest to the middle of the world first, at most `max` of them. */
  nearCenter(max = 50): AgentRef[] {
    const cx = (this.a.minPx + this.a.maxPx) / 2, cy = (this.a.minPy + this.a.maxPy) / 2;
    const out: { d: number; ref: AgentRef }[] = [];
    for (let i = 0; i < this.a.n; i++) if (!this.a.hidden[i]) out.push({ d: Math.hypot(this.a.xcor[i] - cx, this.a.ycor[i] - cy), ref: { kind: "turtle", who: this.a.who[i] } });
    const l = this.a.links;
    for (let i = 0; i < l.n; i++) {
      const p = this.where({ kind: "link", end1: l.end1[i], end2: l.end2[i] });
      if (!l.hidden[i] && p) out.push({ d: Math.hypot(p[0] - cx, p[1] - cy), ref: { kind: "link", end1: l.end1[i], end2: l.end2[i] } });
    }
    return out.sort((x, y) => x.d - y.d).slice(0, max).map((e) => e.ref);
  }
}
