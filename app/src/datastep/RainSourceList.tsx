// Every rain source there is for this place and period, with honest states. The host
// (`rain_sources_for_place`) says, per source, whether it covers the place, all of the period or part of it, and whether this
// build can get it now. Choosing a built source ticks it in the data panel's own selection (the same rain choice the Era and
// Source views use), with the years it covers. A source that is not built yet is listed, never offered as a button, and a
// period no built source covers says so in plain words instead of showing an empty series.

import "./rainsources.css";
import { useEffect, useMemo, useState } from "preact/hooks";
import { featureOn } from "../features";
import { mbText, setRainSource, setYears, sizeOf, toggleOffer, type Area } from "./logic";
import { defaultRainSpan, fetchRainSources, headlineFor, rainSpanWords, rowsFor, type RainRow, type RainSourcesReport } from "./rainsources";
import type { DataOffer, DataSelection } from "./types";
import { $t } from "../i18n";

export interface RainSourceListProps {
  area: Area | null;
  /** The model's era, or each era of its era set, as [first, last]. None for a modern model: 1991 to 2020. */
  eras?: [number, number][];
  offers: DataOffer[];
  selection: DataSelection;
  onSelectionChange: (s: DataSelection) => void;
  /** Sets the place's box (the new-place page only; a built model's place cannot change here). Makes the "Use a larger box" button. */
  onBox?: (a: Area) => void;
}

/** The years in the two boxes, or null while they do not read as years. */
export function readSpan(from: string, to: string): { from: number; to: number } | null {
  const a = Number(from.trim()), b = Number(to.trim());
  if (from.trim() === "" || to.trim() === "" || !Number.isInteger(a) || !Number.isInteger(b) || a < -30000 || b > 2100) return null;
  return a <= b ? { from: a, to: b } : { from: b, to: a };
}

export function RainSourceList(p: RainSourceListProps) {
  const base = useMemo(() => defaultRainSpan(p.eras), [JSON.stringify(p.eras ?? null)]);
  const [from, setFrom] = useState(String(base[0]));
  const [to, setTo] = useState(String(base[1]));
  const [report, setReport] = useState<RainSourcesReport | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  // One pair of year boxes for the page: the years of the chosen rain layer. This panel's boxes show them and change them; the
  // era's years (or 1991 to 2020) are what they start from, until the layer has years of its own.
  const [typed, setTyped] = useState(false);
  const layerYears = p.selection.years;
  const shownFrom = layerYears ? layerYears.from : base[0], shownTo = layerYears ? layerYears.to : base[1];
  useEffect(() => { if (!typed) { setFrom(String(shownFrom)); setTo(String(shownTo)); } }, [shownFrom, shownTo, base[0], base[1]]);
  const span = readSpan(from, to);
  // A valid span typed here becomes the layer's years, so the layer row and the Build line say the same years and size.
  useEffect(() => {
    if (!typed || !span || (layerYears && layerYears.from === span.from && layerYears.to === span.to)) return;
    if (p.offers.some((o) => o.id === p.selection.rainSource)) p.onSelectionChange(setYears(p.selection, p.offers, span).sel);
  }, [typed, span?.from, span?.to]);
  const a = p.area;

  useEffect(() => {
    if (!a || !span || !featureOn("rain-sources")) { setReport(null); return; }
    let stale = false;
    const t = setTimeout(() => {
      fetchRainSources({ west: a.west, east: a.east, south: a.south, north: a.north, from: span.from, to: span.to })
        .then((r) => { if (!stale) { setReport(r); setFailed(null); } })
        .catch((e) => { if (!stale) { setReport(null); setFailed(String(e)); } });
    }, 200);
    return () => { stale = true; clearTimeout(t); };
  }, [a?.west, a?.east, a?.south, a?.north, span?.from, span?.to]);

  if (!featureOn("rain-sources")) return null;
  const rows = report ? rowsFor(report) : [];
  const head = report ? headlineFor(report) : null;
  const chosen = p.selection.rainSource;
  const ticked = !!p.selection.ticked[chosen];

  const pick = (r: RainRow) => {
    if (!r.selectable || !r.useYears) return;
    let s = toggleOffer(p.selection, r.id, p.offers, true);
    s = setRainSource(s, r.id, p.offers);
    s = setYears(s, p.offers, r.useYears).sel;
    p.onSelectionChange(s);
  };
  // The warning is for the source the user has chosen, else the one that would be preselected.
  const focus = rows.find((r) => r.id === chosen && r.selectable) ?? rows.find((r) => r.id === report?.defaultSource) ?? null;
  const warn = focus?.gridWarning ?? null;
  const reset = () => { setTyped(false); setFrom(String(base[0])); setTo(String(base[1])); };
  // The size shown is the layer row's own estimate for these years (one honest number), not a second one from the host.
  const sizeFor = (r: RainRow): string | null => {
    const o = p.offers.find((x) => x.id === r.id);
    if (!o || !r.useYears || !o.size.mbPerYear) return r.size;
    const z = sizeOf(o, { years: r.useYears });
    return z.hi > 0 ? mbText(z.lo, z.hi) : r.size;
  };

  return (
    <section class="rs-card" aria-label={$t("datastep.RainSourceList.rain_sources_for_this_place_and")} data-tour="datastep.rain-sources">
      <h3>{$t("datastep.RainSourceList.rain_sources_for_this_place")}</h3>
      <div class="rs-span">
        <label>{$t("datastep.RainSourceList.from")} <input type="text" inputMode="numeric" aria-label={$t("datastep.RainSourceList.first_year_of_rain")} value={from} onInput={(e) => { setTyped(true); setFrom((e.target as HTMLInputElement).value); }} /></label>
        <label>{$t("aisettings.to")} <input type="text" inputMode="numeric" aria-label={$t("datastep.RainSourceList.last_year_of_rain")} value={to} onInput={(e) => { setTyped(true); setTo((e.target as HTMLInputElement).value); }} /></label>
        <span class="muted small">{typed ? $t("datastep.RainSourceList.your_years") : layerYears ? $t("datastep.RainSourceList.the_years_of_the_rain") : p.eras && p.eras.length ? $t("datastep.RainSourceList.the_model_s_era") : $t("datastep.RainSourceList.a_modern_model_the_last")}{" "}{$t("datastep.RainSourceList.a_year_before_the_common")}</span>
        {typed ? <button type="button" class="ds-btn" onClick={reset}>{p.eras && p.eras.length ? $t("datastep.RainSourceList.use_the_era_years") : $t("datastep.RainSourceList.use_the_modern_years")}</button> : null}
      </div>
      {!a ? <p class="muted small">{$t("datastep.RainSourceList.choose_where_the_world_is_first")}</p> : null}
      {a && !span ? <p class="rs-msg no" role="status">{$t("datastep.RainSourceList.those_are_not_years_logos_can")}</p> : null}
      {failed ? <p class="rs-msg no" role="status">{$t("datastep.RainSourceList.the_list_of_rain_sources_could", { failed: failed })}</p> : null}
      {head && span ? <p class={`rs-msg ${head.tone}`} role="status">{head.text}</p> : null}
      {warn ? (
        <div class="rs-msg part" role="status" data-tour="datastep.rain-box">
          <span>{warn.text}</span>
          {warn.box && p.onBox ? (
            <button type="button" class="ds-btn" onClick={() => p.onBox!({ west: warn.box!.west, east: warn.box!.east, south: warn.box!.south, north: warn.box!.north })}>{$t("datastep.RainSourceList.use_a_larger_box_same_center")}</button>
          ) : null}
        </div>
      ) : null}
      {rows.length ? (
        <ul class="rs-list">
          {rows.map((r) => (
            <li class={`rs-row ${r.tone} ${r.selectable ? "can" : "cannot"}`} key={r.id}>
              <div class="rs-top">
                <b>{r.title}</b>
                <span class={`rs-chip ${r.selectable ? "ready" : "later"}`}>{r.access}</span>
                <span class="grow" />
                {r.selectable
                  ? <button type="button" class="ds-btn" aria-pressed={ticked && chosen === r.id} onClick={() => pick(r)}>{ticked && chosen === r.id ? $t("datastep.RainSourceList.chosen") : $t("datastep.RainSourceList.choose")}</button>
                  : null}
              </div>
              <div class="rs-years">{r.years}{r.useYears && r.tone === "part" ? ` (${rainSpanWords(r.useYears.from, r.useYears.to)})` : ""}{sizeFor(r) ? ` · ${sizeFor(r)}` : ""}</div>
              <div class="muted small">{r.detail}</div>
              <div class="muted small">{r.facts}</div>
              {r.gridWords ? <div class="muted small">{r.gridWords}</div> : null}
              <div class="muted small">{$t("datastep.RainSourceList.license_license", { license: r.license })}{r.licenseUrl ? <a href={r.licenseUrl} target="_blank" rel="noreferrer noopener"> {$t("datastep.RainSourceList.the_source_s_page")}</a> : null}</div>
              {r.citation ? <div class="muted small">{$t("datastep.RainSourceList.citation_citation", { citation: r.citation })}</div> : null}
              {r.note ? <div class="muted small">{r.note}</div> : null}
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}
