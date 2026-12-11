// A group of choice cards for the first-run setup: one card chosen, as a radio group. Arrow keys
// move to the next card and choose it; only the chosen card is a Tab stop (Home and End jump).
// Each card is named by its title and described by its text. The rules are in cardnav.ts.

import { useRef } from "preact/hooks";
import { Icon } from "../icons";
import { cardKeyTarget, rovingIndex } from "./cardnav";

export interface CardOption<T> { value: T; title: string; desc?: string; tag?: string }

let nextId = 0;

export function Cards<T extends string | number | boolean>({ options, value, onPick, label, labelledBy, id }: {
  options: CardOption<T>[]; value: T | null; onPick: (v: T) => void;
  /** The group's name, when no visible heading names it. */
  label?: string; labelledBy?: string; id?: string;
}) {
  const group = useRef<HTMLDivElement>(null);
  const uid = useRef(id ?? `wc${++nextId}`).current;
  const selected = options.findIndex((o) => o.value === value);
  const tab = rovingIndex(selected < 0 ? null : selected, options.length);
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.altKey || e.ctrlKey || e.metaKey || e.isComposing) return;
    const rtl = group.current ? getComputedStyle(group.current).direction === "rtl" : false;
    const from = (e.target as HTMLElement).closest<HTMLElement>("[data-card]")?.dataset.card;
    const to = cardKeyTarget(e.key, from === undefined ? -1 : Number(from), options.length, rtl);
    if (to === null) return;
    e.preventDefault();
    onPick(options[to].value);
    group.current?.querySelector<HTMLElement>(`[data-card="${to}"]`)?.focus();
  };
  return (
    <div class="wt-choices" role="radiogroup" ref={group} aria-label={label} aria-labelledby={labelledBy} onKeyDown={onKeyDown}>
      {options.map((o, i) => {
        const on = i === selected;
        return (
          <button type="button" role="radio" data-card={i} aria-checked={on} tabIndex={i === tab ? 0 : -1}
            aria-labelledby={`${uid}-t${i}`} aria-describedby={o.desc ? `${uid}-d${i}` : undefined}
            class={"wt-choice" + (on ? " selected" : "")} onClick={() => onPick(o.value)}>
            <strong id={`${uid}-t${i}`}>{on ? <Icon name="check" /> : null} {o.title}{o.tag ? <span class="wt-tag"> ({o.tag})</span> : null}</strong>
            {o.desc ? <span id={`${uid}-d${i}`}>{o.desc}</span> : null}
          </button>
        );
      })}
    </div>
  );
}
