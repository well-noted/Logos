// One row of Settings: the setting's name and what it does on the left, its control on the right
// (or below, for a wide one such as the theme cards). Names and descriptions come from
// settingspages.ts, which the search reads too.

import type { ComponentChildren } from "preact";
import { useId } from "preact/hooks";
import { settingOf } from "./settingspages";

/** The id of a row's name, for a control's aria-labelledby. */
export const nameId = (id: string) => `set-${id}-name`;

export function Row({ id, desc, note, wide, children }: {
  id: string; desc?: ComponentChildren; note?: ComponentChildren; wide?: boolean; children?: ComponentChildren;
}) {
  const s = settingOf(id);
  return (
    <div class={wide ? "set-row wide" : "set-row"} id={`set-${id}`} tabIndex={-1} data-tour={`settings.${id}`}>
      <div class="set-text">
        {/* A row alone under a heading of its own name shows the heading only. */}
        <div class={s && s.name === s.section ? "set-name sr-only" : "set-name"} id={nameId(id)}>{s?.name ?? id}</div>
        <div class="set-desc">{desc ?? s?.desc}</div>
        {note && <div class="set-note">{note}</div>}
      </div>
      {children !== undefined && <div class="set-control">{children}</div>}
    </div>
  );
}

export function Section({ title, children }: { title: string; children: ComponentChildren }) {
  // An id of its own: a title in another script would fold to the same dashes.
  const id = `set-sec-${useId()}`;
  return (
    <section class="set-section" aria-labelledby={id}>
      <h3 id={id}>{title}</h3>
      <div class="set-rows">{children}</div>
    </section>
  );
}

/** An on/off switch named by its row. */
export function Toggle({ id, on, onChange }: { id: string; on: boolean; onChange: (on: boolean) => void }) {
  return (
    <button class="set-toggle" role="switch" aria-checked={on} aria-labelledby={nameId(id)} onClick={() => onChange(!on)}>
      <span class="knob" aria-hidden="true" /><span aria-hidden="true">{on ? "On" : "Off"}</span>
    </button>
  );
}
