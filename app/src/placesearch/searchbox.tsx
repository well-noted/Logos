// The search box over the map step: type a name, pick a match, the map flies there with a box around it.
// Everything is looked up in the list bundled with the app; nothing typed is sent anywhere.

import { useMemo, useState } from "preact/hooks";
import { placeLabel, searchPlaces, type Place } from "./placesearch";

export function PlaceSearch(p: { onPick: (pl: Place) => void; disabled?: boolean }) {
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  const found = useMemo(() => searchPlaces(text, 6), [text]);
  const pick = (pl: Place) => { setText(placeLabel(pl)); setOpen(false); p.onPick(pl); };
  return (
    <div class="ps-wrap">
      <input type="text" class="ps-input" placeholder="Find a place, like Paris" aria-label="Find a place by name" role="combobox" aria-expanded={open && found.length > 0}
        aria-controls="ps-list" aria-autocomplete="list" autocomplete="off" spellcheck={false} disabled={p.disabled} value={text} data-tour="newplace.search"
        onInput={(e) => { setText((e.target as HTMLInputElement).value); setAt(0); setOpen(true); }}
        onFocus={() => setOpen(true)}
        onBlur={() => setTimeout(() => setOpen(false), 150)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") { e.preventDefault(); setOpen(true); setAt(Math.min(found.length - 1, at + 1)); }
          else if (e.key === "ArrowUp") { e.preventDefault(); setAt(Math.max(0, at - 1)); }
          else if (e.key === "Enter" && found[at]) { e.preventDefault(); pick(found[at]!); }
          else if (e.key === "Escape" && open) { e.stopPropagation(); setOpen(false); }
        }} />
      {open && text.trim() !== "" && (
        <ul class="ps-list" id="ps-list" role="listbox" aria-label="Places that match">
          {found.length === 0 && <li class="ps-none muted small">No place by that name in the list. Draw the area or type its edges instead.</li>}
          {found.map((pl, i) => (
            <li role="option" aria-selected={i === at} class={i === at ? "ps-on" : ""} onMouseDown={(e) => { e.preventDefault(); pick(pl); }} onMouseEnter={() => setAt(i)}>
              <b>{pl.name}</b><span class="muted"> {[pl.region, pl.country].filter((x) => x && x !== pl.name).join(", ")}</span>
            </li>
          ))}
          <li class="ps-credit muted small">Places: Natural Earth (public domain)</li>
        </ul>
      )}
    </div>
  );
}
