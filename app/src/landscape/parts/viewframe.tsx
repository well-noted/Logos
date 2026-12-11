import { $t } from "../../i18n";
import { ViewPanels } from "./viewpanels";
import { UnsetNote } from "./unsetnote";
import { DustLayer } from "./dustlayer";
import { CompareBars } from "./comparebars";
import { TitleCard } from "./titlecard";
import { PlacingNotes } from "./placingnotes";
import { RunLibrarySlot } from "./runlibraryslot";
import { LegendPanelSlot } from "./legendpanelslot";
import { LabelsLayer } from "./labelslayer";
import { KeyLegends } from "./keylegends";
import { Timeline } from "./timelinebar";
import { type LandCtx } from "./context";

/** The picture's frame: the pane for the scene (two in Compare), the compass and scale, and every layer over them. */
export function ViewFrame({ c }: { c: LandCtx }) {
  const { north, hoverOn, panelOpen, placing, picking, host, solo, comparing, host2, down, onPointerMove, onViewKey, onPointerUp } = c;
  return (
    <div class={`ls3d-view${placing || picking ? " ls3d-placing" : ""}${panelOpen ? " ls3d-panel-open" : ""}${comparing ? " ls3d-comparing" : ""}${comparing && solo ? " ls3d-solo" : ""}`} onPointerDown={(e) => { down.current = [e.clientX, e.clientY]; }} onPointerUp={onPointerUp} onPointerMove={onPointerMove}
      tabIndex={hoverOn ? 0 : undefined} onKeyDown={hoverOn ? onViewKey : undefined} aria-label={hoverOn ? $t("landscape3d.map_press_for_the_next") : undefined}>
      <div class={`ls3d-pane${comparing ? " ls3d-pane-left" : ""}`} ref={host} />
      {comparing && <div class="ls3d-pane ls3d-pane-right" ref={host2} />}
      <div class="ls3d-north" ref={north} aria-label={$t("landscape3d.north")} title={$t("landscape3d.the_compass_the_arrow_points_north")}><span>N</span></div>
      <ViewPanels c={c} />
      <UnsetNote c={c} />
      <DustLayer c={c} />
      <CompareBars c={c} />
      <TitleCard c={c} />
      <PlacingNotes c={c} />
      <RunLibrarySlot c={c} />
      <LegendPanelSlot c={c} />
      <LabelsLayer c={c} />
      <KeyLegends c={c} />
      <Timeline c={c} />
    </div>
  );
}
