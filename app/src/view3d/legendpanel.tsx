// The "Legend and labels" panel of the 3D tab: tabs for Colors, Labels,
// Title, River and canals (a model with water) and More, a line that says only the picture changes, and a save bar at the foot. It
// writes the `; @logos:view3d*` comment lines of the model's code (hintdoc.ts) through the model's code-edit path, so each change is an
// undo step, shows in the Code tab and leaves every other line of the code exactly as it was. Names apply on the map as they are typed
// (a preview the 3D tab draws) and go into the code a moment after typing stops. Logic: legendlogic.ts.

import { type LegendPanelProps } from "./legend/support";
import { useLegendState } from "./legend/state";
import { useHintEditing } from "./legend/editing";
import { useKeyEditing } from "./legend/keyediting";
import { useLabelCards } from "./legend/labelcards";
import { useTitleRules } from "./legend/titlerules";
import { useWaterEditing } from "./legend/watering";
import { useMoreTab } from "./legend/moretabstate";
import { useBodyFade } from "./legend/bodyfade";
import { PanelHead } from "./legend/panelhead";
import { PanelTabs } from "./legend/paneltabs";
import { PanelBody } from "./legend/panelbody";
import { SaveBar } from "./legend/savebar";
import { type LegendCtx } from "./legend/context";

export function LegendPanel(props: LegendPanelProps) {
  const p0 = { props };
  const c1 = { ...p0, ...useLegendState(p0) };
  const c2 = { ...c1, ...useHintEditing(c1) };
  const c3 = { ...c2, ...useKeyEditing(c2) };
  useLabelCards(c3);
  const c4 = { ...c3, ...useTitleRules(c3) };
  const c5 = { ...c4, ...useWaterEditing(c4) };
  const c6 = { ...c5, ...useMoreTab(c5) };
  const c7 = { ...c6, ...useBodyFade(c6) };
  const c: LegendCtx = c7;
  return (
    <aside class="lp" aria-label="Legend and labels" data-tour="landscape.legend-panel" data-tour-keep>
      <PanelHead c={c} />
      <PanelTabs c={c} />
      <PanelBody c={c} />
      <SaveBar c={c} />
    </aside>
  );
}

export type { KeyEdit, KeyRow, Preview, PanelTab, LegendPanelProps } from "./legend/support";
export { classValues, emptyHintDoc } from "./hintdoc";
