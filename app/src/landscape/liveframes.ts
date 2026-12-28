// What an agent frame that reaches the page means for the 3D view. The host sends one several times a second during a run,
// also part way through a tick (at `display`), and one after each command, so the turtles, the links and the patches'
// colors in it can be drawn without asking the model anything.
//
// The rule for the timeline: a tick has one picture, the last one seen of it. What moves within a tick is drawn as it comes
// and takes the place of the tick's earlier picture; it never adds a stop to the slider. Looking back at an earlier tick
// holds that picture still while newer frames arrive.

import type { AgentState } from "../view2d/frames";
import { readLinks, type LinkInput, type LinkWorld } from "./links";
import { readAgents, type Agents, type Markers } from "./logic";

/**
 * - "tick": the first frame of a tick; the timeline reads the model for it.
 * - "within": another frame of the same tick of a run (the model drew part way through it).
 * - "command": the tick count stood still while no run was going: a button or a command may have changed anything.
 */
export type FrameKind = "tick" | "within" | "command";

/** A tick that lasts longer than this has agent frames of its own, sent at least every 100 ms. */
const SLOW_TICK_MS = 150;

/** Follows the frames of one model, to say what each is. */
export class FrameWatch {
  private tick: number | null = null;
  private since = 0;
  private slow = false;

  note(tick: number, running: boolean, now: number): FrameKind {
    const same = tick === this.tick;
    if (!same) { this.slow = this.tick !== null && now - this.since > SLOW_TICK_MS; this.tick = tick; this.since = now; }
    return !same ? "tick" : running ? "within" : "command";
  }

  /** A run begins: the time its first tick takes counts from here, not from when the world got to that tick. */
  runStarted(now: number): void { this.since = now; this.slow = false; }

  /** Whether the run's ticks last long enough that each brings its own frames, so the turtles need not be asked for. */
  slowTicks(now: number): boolean { return this.slow || (this.tick !== null && now - this.since > SLOW_TICK_MS); }
}

/** A frame's tick on the timeline, where a world before `reset-ticks` is at 0. */
export const frameTick = (a: { ticks: number | null }): number => a.ticks ?? 0;

/** The turtles and links of a frame, ready to draw. */
export function frameMarkers(a: AgentState, world: LinkWorld): Markers {
  const bytes = (c: Uint32Array) => new Uint8Array(c.buffer, c.byteOffset, c.byteLength);
  return markersOf({ ...a, sequence: a.seq, color: bytes(a.color) }, { ...a.links, color: bytes(a.links.color) }, world);
}

/** The same from the host's agent state (`model_agent_state`), which lists the turtles and the links apart. */
export function markersOf(a: Agents, links: LinkInput, world: LinkWorld): Markers {
  return { ...readAgents(a, world), links: readLinks(links, a, world) };
}
