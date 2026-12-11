// The card shown beside a turtle or link the pointer rests on (or that was tapped): its title and the lines the model's author chose
// (`; @view-hover`, docs/view-hover.md). One element, a status region, so a screen reader hears the same sentence the mouse shows.

import type { CardState } from "./hovercardlogic";
import { cardSentence, goneText } from "./hover";

export interface HoverCardProps {
  state: CardState;
  /** Where the card goes, relative to the view: the middle of its top edge. */
  at?: { x: number; top: number };
  /** The tick the view shows, when it is not the tick the values were read at. */
  shownTick?: number | null;
  /** Shown on a tap, so a finger can open the Inspector. */
  onInspect?: () => void;
  /** Gets the width of the card once it is on the screen, for placing it. */
  setRef?: (el: HTMLDivElement | null) => void;
}

export function HoverCard({ state, at, shownTick, onInspect, setRef }: HoverCardProps) {
  const c = state.card;
  if (state.gone) {
    return (
      <div class="hover-card hover-card-gone" role="status" aria-live="polite" ref={setRef} style={at ? { left: `${at.x}px`, top: `${at.top}px` } : undefined}>
        {goneText(state.gone)}
      </div>
    );
  }
  if (!c) return null;
  const past = c.ticks !== null && shownTick !== undefined && shownTick !== null && shownTick !== c.ticks;
  return (
    <div class="hover-card" role="status" aria-live="polite" ref={setRef} style={at ? { left: `${at.x}px`, top: `${at.top}px` } : undefined}>
      <span class="sr-only">{cardSentence(c)}</span>
      <div aria-hidden="true">
        <div class="hover-card-title">{c.title}</div>
        {c.lines.map((l, i) => (
          <div key={i} class={`hover-card-row${l.error ? " hover-card-error" : ""}`} title={l.error ?? (l.varies ? "This value may differ each time you point." : undefined)}>
            <span class="hover-card-label">{l.label}:</span> <span class="hover-card-value">{l.text}</span>{l.note ? <span class="hover-card-note"> {l.note}</span> : null}
          </div>
        ))}
        {past ? <div class="hover-card-past">Values now (tick {c.ticks}), not at the step shown.</div> : null}
      </div>
      {onInspect ? <button class="btn small hover-card-inspect" onClick={onInspect}>Inspect</button> : null}
    </div>
  );
}

/** A rough size for placing a card before it has been drawn: its lines at 14 px. */
export function cardBox(c: CardState): { w: number; h: number } {
  if (c.gone || !c.card) return { w: 240, h: 34 };
  const widest = Math.max(c.card.title.length, ...c.card.lines.map((l) => l.label.length + l.text.length + (l.note?.length ?? 0) + 3));
  return { w: Math.min(320, Math.max(140, widest * 7.6 + 24)), h: 14 + (c.card.lines.length + 1) * 20 };
}
