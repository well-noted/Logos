import { aboutShort, titleOf } from "../publicview";
import { $t } from "../../i18n";
import { type LandCtx } from "./context";

/** The picture's title, its settings and counts, and the words about it. */
export function TitleCard({ c }: { c: LandCtx }) {
  const {
    meta, natural, aboutOpen, setAboutOpen, shown, info, refInfo, refNote, comparing, captionText, showingRef, scenario, shownCountLines,
    dustLine, worldMade
  } = c;
  return (
    <>
      {natural && !comparing && titleOf(info) && <div class="ls3d-title" data-tour="landscape.title">
        <div>{titleOf(info)}{info?.eraLabel && !titleOf(info)!.includes(info.eraLabel) ? `, ${info.eraLabel}` : ""}</div>
        {scenario && worldMade && <div class="ls3d-scenario">{scenario}</div>}
        {showingRef && <div class="ls3d-ref">{$t("landscape3d.label_a_saved_run_not", { label: refInfo!.label })}</div>}
        {showingRef && refNote && <div class="ls3d-refnote">{refNote}</div>}
        {dustLine && !showingRef && <div class="ls3d-dustline">{dustLine}</div>}
        {shownCountLines.length > 0 && worldMade && <div class="ls3d-counts">{shownCountLines.join("   ·   ")}</div>}
        {!showingRef && worldMade && shown.length > 0 && <div class="ls3d-shown">{shown.map((x) => `${x.label}: ${x.text}${x.note ? ` (${x.note})` : ""}`).join("   ·   ")}</div>}
        {meta.about && <div class="ls3d-about">{aboutOpen || !aboutShort(meta.about).rest ? meta.about : aboutShort(meta.about).short}{aboutOpen && captionText && <div class="ls3d-caption-more">{captionText}</div>}{(aboutShort(meta.about).rest || captionText) && <button class="ls3d-more" aria-expanded={aboutOpen} title={aboutOpen ? $t("landscape3d.show_less") : $t("landscape3d.read_more_about_this_picture")} onClick={() => setAboutOpen((o) => !o)}>{aboutOpen ? $t("landscape3d.less") : $t("landscape3d.more")}</button>}</div>}
      </div>}
    </>
  );
}
