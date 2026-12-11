// Chips: the basis chip (words with an icon, never color alone), the era chips under the slider, a license chip, a tag.

import "./datastep.css";
import type { ComponentChildren } from "preact";
import { BASIS } from "./logic";
import type { BasisId } from "./types";

/** ● Observed, ○ Stand-in, ✕ None…: the layer's basis at an era, with a few words after it. */
export function BasisChip(p: { basis: BasisId; extra?: string | null }) {
  const b = BASIS[p.basis];
  return (
    <span class="ds-basis" title={b.tip}>
      <span class="g" aria-hidden="true">{b.glyph}</span>
      <span class="bw">{b.word}</span>
      {p.extra ? <span class="extra"> {p.extra}</span> : null}
    </span>
  );
}

export interface ChipProps {
  label: ComponentChildren;
  onClick?: (e: MouseEvent) => void;
  /** A toggle (aria-pressed). */
  pressed?: boolean;
  /** A menu button (My eras ▾): aria-haspopup and aria-expanded. */
  menu?: boolean;
  expanded?: boolean;
  /**
   * Built but cannot act now (Earliest map with no older maps). It stays focusable, reads its `reason` as a tooltip and to
   * screen readers, and does nothing when pressed. Not the grayed treatment, which is for features not built.
   */
  disabled?: boolean;
  reason?: string | null;
  id?: string;
}

/** A quick-pick chip: Today, Earliest map, My eras. */
export function Chip(p: ChipProps) {
  const off = !!p.disabled;
  return (
    <button
      type="button"
      id={p.id}
      class="ds-chip"
      aria-pressed={p.menu ? undefined : p.pressed}
      aria-haspopup={p.menu ? "menu" : undefined}
      aria-expanded={p.menu ? !!p.expanded : undefined}
      aria-disabled={off ? "true" : undefined}
      title={off && p.reason ? p.reason : undefined}
      onClick={(e) => { if (!off) p.onClick?.(e); }}
    >
      {p.label}
    </button>
  );
}

/** "Public domain and CC BY 4.0": the license, as a small box. */
export function LicenseChip(p: { text: string }) { return <span class="ds-lic">{p.text}</span>; }

/** A small quiet label: "group: weather", "not used by this model", "in the folder". */
export function Tag(p: { children: ComponentChildren }) { return <span class="ds-tag">{p.children}</span>; }
