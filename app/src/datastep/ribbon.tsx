// Ribbons: the thin strip under a row. The confidence ribbon (existing worlds) is steps between recorded variants with a
// notch at each recorded era; the coverage ribbon (catalog and newly fetched rows) is one neutral color, solid where the
// source is observed and hatched where it would be a stand-in. Neither invents a number: no recorded score, no color step.

import "./datastep.css";
import { bandOf } from "./logic";
import { pct, widthPct, ribbonStepsFor } from "./partslogic";
import type { Axis, LayerInfoWide } from "./types";

/** Steps between a folder layer's recorded variants, a notch at each recorded era, a triangle at the best era, a line at `now`. */
export function ConfidenceRibbon(p: { layer: LayerInfoWide; baseEra: number | null; axis: Axis; now: number; label: string; format: (y: number) => string }) {
  const { steps, notches, best } = ribbonStepsFor(p.layer, p.baseEra, p.axis);
  const held = notches.map(p.format).join(", ");
  const words = best === null ? `${p.label}: no score recorded${held ? `; held for ${held}` : ""}` : `${p.label}: recorded for ${held}; best at ${p.format(best)}`;
  return (
    <div class="ds-ribbon" role="img" aria-label={words}>
      {steps.map((s) => {
        const tone = bandOf(s.value)?.tone;
        return tone ? <span key={s.era} class={`step ${tone}`} style={{ left: pct(p.axis, s.from), width: widthPct(p.axis, s.from, s.to) }} /> : null;
      })}
      {notches.map((y) => <span key={y} class="notch" style={{ left: pct(p.axis, y) }} />)}
      <span class="now" style={{ left: pct(p.axis, p.now) }} />
      {best === null ? null : <span class="best" style={{ left: pct(p.axis, best) }} />}
    </div>
  );
}

/** Where a catalog source has data. `segments` are observed spans, `ticks` its edition stops. */
export function CoverageRibbon(p: { axis: Axis; segments: [number, number][]; ticks?: number[]; now?: number | null; label: string }) {
  return (
    <div class="ds-cov" role="img" aria-label={p.label}>
      {p.segments.map(([a, b]) => <i key={`${a}-${b}`} style={{ left: pct(p.axis, a), width: widthPct(p.axis, a, b) }} />)}
      {(p.ticks ?? []).map((t) => <span key={t} class="tk on" style={{ left: pct(p.axis, t) }} />)}
      {p.now != null ? <span class="now" style={{ left: pct(p.axis, p.now) }} /> : null}
    </div>
  );
}

/** The two small captions under a ribbon: what the solid part means, what the hatched part means. */
export function RibbonText(p: { left: string; right?: string }) {
  return <div class="ds-ribtxt"><span>{p.left}</span>{p.right ? <span>{p.right}</span> : null}</div>;
}
