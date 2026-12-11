import { legendEntries } from "../logic";
import { $t } from "../../i18n";
import { type LandCtx } from "./context";

/** The key of colors, in the natural look or in the data look. */
export function KeyLegends({ c }: { c: LandCtx }) {
  const { colorVar, legend, natural, naturalLegend, preview, setPanelOpen, setPanelFocus, comparing } = c;
  return (
    <>
      {natural && naturalLegend.length > 0 && (
        <div class={`ls3d-legend ls3d-legend-natural${comparing ? " ls3d-legend-strip" : ""}`} aria-label={$t("landscape3d.what_the_colors_mean")} data-tour="landscape.key">
          <b>{$t("landscape3d.what_you_are_looking_at")}</b>
          {naturalLegend.map((e) => {
            const label = preview && "key" in preview && preview.key === e.key ? preview.label : e.label;
            return <div class={e.edit ? "ls3d-legend-edit" : undefined} title={e.edit ? $t("landscape3d.click_to_rename_it_or") : undefined} data-tour={`landscape.keyline-${e.key}`}
              onClick={e.edit ? () => { setPanelFocus({ key: e.key }); setPanelOpen(true); } : undefined}><span class="ls3d-sw" style={{ background: `rgb(${e.color.join(",")})` }} />{label}{e.edit && !comparing && <span class="ls3d-pen" aria-hidden="true"> ✎</span>}</div>;
          })}
          {!comparing && naturalLegend.some((e) => e.edit) && <div class="ls3d-legend-hint">{$t("landscape3d.click_any_line_to_rename")}</div>}
        </div>
      )}
      {!natural && legend && (
        <div class="ls3d-legend" aria-label={$t("landscape3d.legend_for_name", { name: String(colorVar) })}>
          <b>{colorVar}</b>
          {legendEntries(legend).map((e) => (
            <div><span class="ls3d-sw" style={{ background: `rgb(${e.color.join(",")})` }} />{e.label}</div>
          ))}
        </div>
      )}
    </>
  );
}
