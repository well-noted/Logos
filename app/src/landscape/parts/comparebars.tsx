import { familiesLine, theirWords } from "../compare";
import { $t } from "../../i18n";
import { type LandCtx } from "./context";

/** The words over the two sides of Compare, and over a kept run shown alone. */
export function CompareBars({ c }: { c: LandCtx }) {
  const {
    kept, solo, setSolo, soloTick, other, comparing, setComparing, gray, setGray, scenario, wordsAt, barTick, cmpCounts, otherScenario
  } = c;
  return (
    <>
      {comparing && other && <>
        {solo ? <div class="ls3d-cmpbar" role="group" aria-label={$t("landscape3d.a_kept_run")} data-tour="landscape.compare-line" data-tour-keep>
          <span><b>{other.label}</b>{$t("landscape3d.shown_as_it_was_kept", { when: wordsAt(soloTick) })}</span>
          <button class="wt-btn" onClick={() => { setComparing(false); setSolo(false); }}>{$t("landscape3d.back_to_your_run")}</button>
        </div> :
        <div class="ls3d-cmpbar" role="group" aria-label={$t("landscape3d.compare")} data-tour="landscape.compare-line" data-tour-keep>
          <span><b>{wordsAt(barTick ?? 0)}</b> {$t("landscape3d.on_both_sides")}</span>
          {cmpCounts && <span>{familiesLine(cmpCounts.label, cmpCounts.mine, cmpCounts.theirs, theirWords(other.label))}</span>}
          <label><input type="checkbox" checked={gray} onChange={(e) => setGray((e.target as HTMLInputElement).checked)} /> {$t("landscape3d.gray_out_what_is_the_same")}</label>
          {gray && <span class="ls3d-muted"><span class="ls3d-sw ls3d-sw-gray" /> {$t("landscape3d.gray_the_same_in_both")}</span>}
        </div>}
        <div class="ls3d-paneh ls3d-paneh-left" data-tour-keep>
          <b>{kept ? $t("landscape3d.your_run_kept_as_name", { name: kept.name }) : $t("landscape3d.your_run")}{scenario ? `: ${scenario}` : ""}</b>
          {cmpCounts && <span>{cmpCounts.mineText}</span>}
        </div>
        <div class="ls3d-paneh ls3d-paneh-right" data-tour-keep>
          <b>{other.label}{other.folder.startsWith("reference/") ? $t("landscape3d.by_the_model_s_authors") : $t("landscape3d.a_kept_run_2")}</b>
          {cmpCounts && <span>{cmpCounts.theirsText}</span>}
          {otherScenario && <span class="ls3d-muted">{otherScenario}</span>}
          {!other.frames && <span class="ls3d-warn">{$t("landscape3d.only_the_end_of_this_run", { steps: wordsAt(other.steps) })}</span>}
          {other.stale && <span class="ls3d-warn">{$t("landscape3d.made_with_an_earlier_version_of")}</span>}
          {other.olderStamp && <span class="ls3d-warn">{$t("landscape3d.kept_by_an_older_logos")}</span>}
        </div>
      </>}
    </>
  );
}
