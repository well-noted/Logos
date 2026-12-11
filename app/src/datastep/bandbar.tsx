// BandBar: a bar of colored bands with a needle and the words under it. The confidence bar (good end on the right) and the
// place picker's patch-size gauge (good end on the left) are the same part with different bands, scale and value.
// role="meter"; with no value it is the hatched empty bar and says "not available". The needle slides over 150 ms and
// jumps under reduced motion. Colors are the theme's error, warning and ok.

import "./datastep.css";
import { bandGradient, bandLabelColumns, barSpeech, fractionOf, type BarBandSpec } from "./partslogic";
import { CONFIDENCE_BANDS, score2 } from "./logic";

export interface BandBarProps {
  /** In the bar's own units; null draws the empty, hatched bar. */
  value: number | null;
  /** The accessible name: "Confidence", "World confidence (lowest used layer)", "Patch count". */
  label: string;
  /** Bands in ascending order, contiguous. Default: the confidence bands. */
  bands?: BarBandSpec[];
  min?: number;
  max?: number;
  /** Maps a value to 0..1 (the patch gauge is logarithmic). Default: linear between min and max. */
  scale?: (v: number) => number;
  /** Show each band's words under the bar. */
  labels?: boolean;
  /** What a screen reader hears; default "0.69, partly supported". */
  valueText?: string;
  /** Formats the value for speech. */
  format?: (v: number) => string;
  /** A line of words under the bar ("0.69 Partly supported, recorded for 1935", "No score recorded"). */
  caption?: string | null;
  className?: string;
}

export function BandBar(p: BandBarProps) {
  const bands = p.bands ?? CONFIDENCE_BANDS;
  const min = p.min ?? 0, max = p.max ?? 1;
  const format = p.format ?? score2;
  const none = p.value === null;
  const f = none ? 0 : fractionOf(p.value as number, min, max, p.scale);
  const speech = p.valueText ?? barSpeech(p.value, bands, (v) => format(v));
  return (
    <div class={`ds-barwrap ${p.className ?? ""}`}>
      <div
        class={`ds-bar ${none ? "none" : ""}`}
        role="meter"
        aria-label={p.label}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={none ? undefined : (p.value as number)}
        aria-valuetext={speech}
        style={none ? undefined : { background: bandGradient(bands, min, max, p.scale) }}
      >
        <span class="needle" style={{ left: `calc(${(f * 100).toFixed(2)}% - 2px)` }} />
      </div>
      {p.labels ? (
        <div class="ds-bar-labels" aria-hidden="true" style={{ gridTemplateColumns: bandLabelColumns(bands, min, max, p.scale) }}>
          {bands.map((b) => <span key={b.label}>{b.label}</span>)}
        </div>
      ) : null}
      {p.caption ? <div class="ds-bar-caption">{p.caption}</div> : null}
    </div>
  );
}
