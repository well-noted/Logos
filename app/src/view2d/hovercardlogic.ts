// When a hover card shows, moves and goes: the pointer must rest on an agent for a moment before the model is asked anything, a card stays
// a moment after the pointer leaves (so moving to a nearby agent does not flicker), a later card beats an earlier, slower one, and an agent
// that died between pointing and reading says so and fades. Pure logic with injected timers: runs under node's test runner. Reading goes
// through the callback the view gives (`ipc.observe`, which cannot change a run).

import { AgentGone, type AgentRef, type CardData } from "./hover";

export const REST_MS = 120;
export const HIDE_MS = 200;
export const GONE_MS = 2000;

export interface CardState {
  agent: AgentRef;
  card: CardData | null;
  /** Set when the agent is no longer in the world: what to say. */
  gone: string | null;
}

export function agentKey(a: AgentRef): string {
  return a.kind === "turtle" ? `t${a.who}` : `l${a.end1}-${a.end2}`;
}

export interface Timers { set: (f: () => void, ms: number) => unknown; clear: (t: unknown) => void }
const realTimers: Timers = { set: (f, ms) => setTimeout(f, ms), clear: (t) => clearTimeout(t as ReturnType<typeof setTimeout>) };

export interface CardIo {
  /** The card for an agent, or null when no row applies to it; rejects with `AgentGone` when it is dead. */
  read(agent: AgentRef): Promise<CardData | null>;
  changed(s: CardState | null): void;
}

export class CardController {
  state: CardState | null = null;
  private seq = 0;
  private rest: unknown = null;
  private hide: unknown = null;
  private fade: unknown = null;
  private resting: string | null = null;

  constructor(private readonly io: CardIo, private readonly timers: Timers = realTimers, private readonly restMs = REST_MS, private readonly hideMs = HIDE_MS) {}

  private set(s: CardState | null) {
    this.state = s;
    this.io.changed(s);
  }

  private cancel(which: "rest" | "hide" | "fade") {
    const t = this[which];
    if (t !== null) this.timers.clear(t);
    this[which] = null;
    if (which === "rest") this.resting = null;
  }

  /** The pointer (a mouse or a pen) is over an agent that has a card, or over none (null). */
  over(agent: AgentRef | null) {
    if (agent === null) {
      this.cancel("rest");
      if (this.state && this.hide === null) this.hide = this.timers.set(() => { this.hide = null; this.clear(); }, this.hideMs);
      return;
    }
    const key = agentKey(agent);
    if (this.state && agentKey(this.state.agent) === key) { this.cancel("hide"); this.cancel("rest"); return; }
    if (this.resting === key) return;
    this.cancel("rest");
    this.resting = key;
    this.rest = this.timers.set(() => { this.rest = null; this.resting = null; this.cancel("hide"); void this.load(agent); }, this.restMs);
  }

  /** Shows the card of an agent at once (a tap, or the keyboard). */
  show(agent: AgentRef) {
    this.cancel("rest");
    this.cancel("hide");
    return this.load(agent);
  }

  /** Clears the card. */
  clear() {
    this.seq++;
    this.cancel("rest");
    this.cancel("hide");
    this.cancel("fade");
    if (this.state) this.set(null);
  }

  /** Asks again for the open card's values (a new tick). A card that is gone is left to fade. */
  refresh() {
    if (this.state && !this.state.gone) void this.load(this.state.agent, true);
  }

  private async load(agent: AgentRef, again = false) {
    const mine = ++this.seq;
    this.cancel("fade");
    try {
      const card = await this.io.read(agent);
      if (mine !== this.seq) return;
      if (!card) { if (!again || this.state) this.clear(); return; }
      this.set({ agent, card, gone: null });
    } catch (e) {
      if (mine !== this.seq) return;
      if (e instanceof AgentGone) {
        const word = this.state && agentKey(this.state.agent) === agentKey(agent) ? this.state.card?.title.split(" ")[0] ?? (agent.kind === "turtle" ? "turtle" : "link") : agent.kind === "turtle" ? "turtle" : "link";
        this.set({ agent, card: this.state?.card ?? null, gone: word });
        this.fade = this.timers.set(() => { this.fade = null; this.clear(); }, GONE_MS);
      } else if (this.state) this.clear();
    }
  }
}
