// The layer card: a sheet over the data panel (a bottom sheet on a phone). It shows what is recorded about one layer or one
// catalog source: its basis chip, the recorded score or "No score recorded", the source, license and credit lines, the file,
// the variants with their eras, and whether the model uses it. What is not built (the Where, When and Meaning scores,
// Pieces, Corrections, borrowing a layer from another era, the confidence eye) is drawn grayed. Content: `layerCardForLayer`
// and `layerCardForOffer` in logic.ts. Escape and the scrim close it; focus stays inside and goes back where it was.

import "./datastep.css";
import { useEffect, useRef } from "preact/hooks";
import { BandBar } from "./bandbar";
import { BasisChip, Tag } from "./chips";
import { Grayed, GrayedButton } from "./grayed";
import { PrecisionMeter } from "./meters";
import { BASIS, grayedFeature } from "./logic";
import type { LayerCardData } from "./types";
import { $t } from "../i18n";

const FOCUSABLE = 'button:not([disabled]), input:not([disabled]), select:not([disabled]), [href], [tabindex]:not([tabindex="-1"])';

export interface LayerCardSheetProps {
  card: LayerCardData;
  onClose: () => void;
  /** "Add my data…": shown only when the host can add a file. */
  onAddMine?: () => void;
}

export function LayerCardSheet({ card, onClose, onAddMine }: LayerCardSheetProps) {
  const sheet = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    (sheet.current?.querySelector<HTMLElement>("[data-first]") ?? sheet.current)?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.stopPropagation(); onClose(); return; }
      if (e.key !== "Tab" || !sheet.current) return;
      const items = [...sheet.current.querySelectorAll<HTMLElement>(FOCUSABLE)];
      if (!items.length) return;
      const first = items[0], last = items[items.length - 1];
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    };
    document.addEventListener("keydown", key, true);
    return () => { document.removeEventListener("keydown", key, true); before?.focus?.(); };
  }, []);

  const g = (id: string) => grayedFeature(id)?.what;
  return (
    <>
      <div class="ds-scrim" onClick={onClose} />
      <div class="ds-sheet" role="dialog" aria-modal="true" aria-label={card.title} ref={sheet} tabIndex={-1}>
        <div class="grip" aria-hidden="true" />
        <div class="dh">
          <h2>{card.title}</h2>
          <button type="button" class="x" data-first aria-label={$t("datastep.layercard.close")} onClick={onClose}>×</button>
        </div>
        <div class="db">
          <div class="row">
            {card.basis ? <BasisChip basis={card.basis} extra={card.basisExtra} /> : <span class="ds-tag" title={$t("datastep.layercard.the_recorded_basis_is_not_one")}>{$t("datastep.layercard.basis_not_recorded")}</span>}
            {card.tags.map((t) => <Tag key={t}>{t}</Tag>)}
          </div>
          <BandBar value={card.bar.value} label={$t("datastep.layercard.confidence")} labels caption={card.bar.caption} valueText={card.bar.valueText} />

          {card.source ? <><h3>{$t("datastep.layercard.source")}</h3><p>{card.source}</p></> : null}
          {card.license ? <><h3>{$t("datastep.layercard.license")}</h3><p>{card.license}</p></> : null}
          {card.credit ? <><h3>{$t("datastep.layercard.credit")}</h3><p>{card.credit} <span class="muted">{$t("datastep.layercard.goes_into_attribution_md_and_the")}</span></p></> : null}
          {card.endNote ? <p class="warn">{card.endNote}</p> : null}
          {card.file ? <><h3>{$t("datastep.layercard.file")}</h3><p><code>{card.file}</code></p></> : null}
          {card.inModel ? <><h3>{$t("datastep.layercard.in_the_model")}</h3><p>{card.inModel}</p></> : null}
          {card.usedByModel !== null ? <p class="muted">{card.usedByModel ? $t("datastep.layercard.used_by_this_model") : $t("datastep.layercard.not_used_by_this_model")}</p> : null}
          {card.eraLine ? <><h3>{$t("datastep.layercard.era")}</h3><p>{card.eraLine}</p></> : null}

          {card.variants.length > 1 ? (
            <>
              <h3>{$t("datastep.layercard.variants")}</h3>
              <table>
                <thead><tr><th>{$t("datastep.EraView.era")}</th><th>{$t("datastep.layercard.basis")}</th><th>{$t("datastep.layercard.score")}</th></tr></thead>
                <tbody>
                  {card.variants.map((v) => (
                    <tr key={v.era}><td>{v.era}</td><td>{v.basis ? BASIS[v.basis].word : $t("datastep.layercard.not_recorded")}</td><td>{v.present ? (v.score === "–" ? $t("datastep.layercard.no_score_recorded") : v.score) : $t("datastep.layercard.not_in_the_folder")}</td></tr>
                  ))}
                </tbody>
              </table>
            </>
          ) : null}

          <Grayed what={g("precision-scores")}>
            <h3>{$t("datastep.layercard.where_when_and_what_it")}</h3>
            <PrecisionMeter label={$t("datastep.layercard.where")} caption={$t("datastep.layercard.precision_against_the_patch_size")} />
            <PrecisionMeter label={$t("datastep.layercard.when")} caption={$t("datastep.layercard.distance_from_the_era")} />
            <PrecisionMeter label={$t("datastep.layercard.meaning")} caption={$t("datastep.layercard.what_kind_of_knowledge_it")} />
          </Grayed>
          <div class="row" style={{ marginTop: "8px" }}>
            <GrayedButton label={$t("datastep.layercard.pieces")} what={$t("datastep.layercard.the_pieces_this_layer_is")} />
            <GrayedButton label={$t("datastep.layercard.corrections")} what={$t("datastep.layercard.named_recipes_that_change_today")} />
            <GrayedButton label={$t("datastep.layercard.borrow_this_layer_from_another")} what={g("borrow")} />
            <GrayedButton label={$t("datastep.layercard.show_on_the_map")} what={g("show-on-map")} />
          </div>
        </div>
        <div class="df">
          {onAddMine ? <button type="button" class="ds-btn" onClick={onAddMine}>{$t("datastep.layercard.add_my_data")}</button> : null}
          <span class="grow" />
          <button type="button" class="ds-btn" onClick={onClose}>{$t("analysis.close")}</button>
        </div>
      </div>
    </>
  );
}
