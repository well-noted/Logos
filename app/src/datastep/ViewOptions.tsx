// The two choices with a picture and a sentence each: By era, By source. One component for the setup
// wizard's block, the one-time chooser and the Settings row, so they read alike. With `onPick` the
// cards are a radio group: pressing a card, or an arrow key within the group, selects it. Without it
// the cards only show.

import eraLight from "./img/era-light.jpg";
import eraDark from "./img/era-dark.jpg";
import sourceLight from "./img/source-light.jpg";
import { theme } from "../state";
import { S } from "./strings";
import type { PlaceDataView } from "./placeviewlogic";
import { arrowTarget } from "./viewoptionslogic";
import "./datastep.css";

export function ViewOptions({ value, tagDefault, onPick, label, name }: {
  /** The card that is selected. */
  value: PlaceDataView;
  /** Show the "Chosen for you" tag on By era (the user has not picked yet). */
  tagDefault: boolean;
  onPick?: (v: PlaceDataView) => void;
  /** aria-label of the group. */
  label: string;
  /** Unique id part for the cards. */
  name: string;
}) {
  const dark = theme.value.dark;
  const cards: { v: PlaceDataView; title: string; text: string; alt: string; pic: string; source: boolean }[] = [
    { v: "eras", title: S["view.era.name"], text: S["view.era.first"], alt: S["view.era.picture_alt"], pic: dark ? eraDark : eraLight, source: false },
    { v: "sources", title: S["view.source.name"], text: S["view.source.first"], alt: S["view.source.picture_alt"], pic: sourceLight, source: true },
  ];
  const move = (e: KeyboardEvent, at: number) => {
    if (!onPick) return;
    const to = arrowTarget(at, cards.length, e.key);
    if (to === null) return;
    e.preventDefault();
    const next = cards[to];
    onPick(next.v);
    ((e.currentTarget as HTMLElement).parentElement?.querySelector(`[data-view="${next.v}"]`) as HTMLElement | null)?.focus();
  };
  return (
    <div class="ds-options" role={onPick ? "radiogroup" : "group"} aria-label={label}>
      {cards.map((c, i) => {
        const on = value === c.v;
        const body = (
          <>
            <span class="ds-rad" aria-hidden="true" />
            <span class="ds-opt-name">
              <strong id={`${name}-${c.v}-title`}>{c.title}</strong>
              {c.v === "eras" && tagDefault && <span class="ds-tag">{S["view.default_tag"]}</span>}
            </span>
            <span class="ds-opt-text" id={`${name}-${c.v}-text`}>{c.text}</span>
            <span class={"ds-pic" + (c.source ? " source" : "")}><img src={c.pic} alt={c.alt} loading="lazy" /></span>
          </>
        );
        return onPick ? (
          <button type="button" role="radio" id={`${name}-${c.v}`} data-view={c.v} aria-checked={on}
            aria-labelledby={`${name}-${c.v}-title`} aria-describedby={`${name}-${c.v}-text`} tabIndex={on ? 0 : -1}
            class={"ds-opt" + (on ? " on" : "")} onClick={() => onPick(c.v)} onKeyDown={(e) => move(e, i)}>{body}</button>
        ) : (
          <div class={"ds-opt static" + (on ? " on" : "")} data-view={c.v}>{body}</div>
        );
      })}
    </div>
  );
}
