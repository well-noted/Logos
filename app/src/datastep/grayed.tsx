// The grayed treatment: a feature that is not built stays visible, at reduced contrast, with a plain label. It is not
// a button and has no hover action beyond a tooltip saying what it will do; it is reachable by keyboard as readable text
// (`aria-disabled`, the same words), never hidden from screen readers. A feature that is built but cannot run now (offline,
// nothing ticked) is not this: it keeps its own words.

import "./datastep.css";
import type { ComponentChildren } from "preact";
import { LATER } from "./logic";

/** "Coming soon" as a small dashed label. `words` swaps in "Not checked by the Logos project". */
export function LaterTag(p: { words?: string }) { return <span class="ds-later-tag">{p.words ?? LATER}</span>; }

/** Wraps any control drawn grayed. `what` is the tooltip: what it will do. `inline` for a chip or a button in a line. */
export function Grayed(p: { children: ComponentChildren; what?: string; words?: string; inline?: boolean; tag?: boolean }) {
  const words = p.words ?? LATER;
  return (
    <div class={`ds-later ${p.inline ? "inl" : ""}`} aria-disabled="true" tabIndex={0} title={p.what ? `${words}: ${p.what}` : words}>
      {p.children}
      {p.tag ? <LaterTag words={words} /> : null}
    </div>
  );
}

/** A grayed button: dashed, labeled, never pressable. */
export function GrayedButton(p: { label: ComponentChildren; what?: string; words?: string; tag?: boolean }) {
  return (
    <Grayed inline what={p.what} words={p.words} tag={p.tag ?? true}>
      <span class="ds-btn later-btn">{p.label}</span>
    </Grayed>
  );
}
