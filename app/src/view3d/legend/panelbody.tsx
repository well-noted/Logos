import { ColorsTab } from "./colorstab";
import { LabelsTab } from "./labelstab";
import { TitleTab } from "./titletab";
import { RiverTab } from "./rivertab";
import { MoreTab } from "./moretab";
import { type LegendCtx } from "./context";

/** The scrolling body of the panel, with the open tab in it. */
export function PanelBody({ c }: { c: LegendCtx }) {
  const { body, more, measure } = c;
  return (
    <div class={`lp-body${more ? " lp-fade" : ""}`} ref={body} onScroll={measure} role="tabpanel">
      <div>
        <ColorsTab c={c} />
        <LabelsTab c={c} />
        <TitleTab c={c} />
        <RiverTab c={c} />
        <MoreTab c={c} />
      </div>
    </div>
  );
}
