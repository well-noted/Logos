// The quiet switch in the corner of a data card: "Show: By era | By source". The Era view and the
// Source view mount it (`<ViewSwitch value={view} onChange={setView} />`, with the value and setter
// from usePlaceDataView). It changes the screen only; the data and files stay the same.

import { S } from "./strings";
import type { PlaceDataView } from "./placeviewlogic";
import "./datastep.css";

const CHOICES: { value: PlaceDataView; name: string }[] = [
  { value: "eras", name: S["view.era.name"] },
  { value: "sources", name: S["view.source.name"] },
];

export function ViewSwitch({ value, onChange }: { value: PlaceDataView; onChange: (v: PlaceDataView) => void }) {
  const move = (e: KeyboardEvent, at: number) => {
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const next = CHOICES[(at + step + CHOICES.length) % CHOICES.length];
    onChange(next.value);
    ((e.currentTarget as HTMLElement).parentElement?.querySelector(`[data-view="${next.value}"]`) as HTMLElement | null)?.focus();
  };
  return (
    <span class="ds-switch" data-tour="datastep.view-switch" title={S["switch.tip"]}>
      <span class="ds-switch-label" aria-hidden="true">{S["switch.label"]}</span>
      <span class="ds-seg" role="radiogroup" aria-label={S["switch.aria"]}>
        {CHOICES.map((c, i) => (
          <button type="button" role="radio" data-view={c.value} aria-checked={value === c.value} tabIndex={value === c.value ? 0 : -1}
            class={value === c.value ? "on" : ""} onClick={() => { if (value !== c.value) onChange(c.value); }}
            onKeyDown={(e) => move(e, i)}>{c.name}</button>
        ))}
      </span>
    </span>
  );
}
