import { extentText } from "../logic";
import { LandscapeMap } from "../mapview";
import { GisLayersPanel } from "../gislayerspanel";
import { LandDataPanel, LandHandoffCards } from "../../datastep/landpanel";
import { closeLandData, landHandoff, landPanel } from "../../datastep/landstate";
import { $t } from "../../i18n";
import { type LandCtx } from "./context";

/** What lies over the picture's corner: the world's place, the background's note, the GIS layers, the map, the status, and the Data panel. */
export function ViewPanels({ c }: { c: LandCtx }) {
  const {
    m, status, georef, hover, bar, bgKind, gisFiles, gisError, setGisHidden, layersOpen, setLayersOpen, natural, hoverProblem, worldPrj,
    bgNote, mapOn, setMapOn, scene, shownLayers, addGisFile
  } = c;
  return (
    <>
      {georef && !natural && <div class="ls3d-where"><span>{extentText(georef)}</span><span ref={hover} /></div>}
      <div class="ls3d-bar-scale" ref={bar} style={{ display: "none" }} title={$t("landscape3d.the_scale_this_bar_is_that")} />
      {bgNote && bgKind !== "none" && <div class="ls3d-note-bg">{bgNote}</div>}
      {layersOpen && <GisLayersPanel files={gisFiles} layers={shownLayers} error={gisError} onAddFile={() => void addGisFile()} onClose={() => setLayersOpen(false)}
        onToggle={(path, on) => setGisHidden((h) => (on ? h.filter((x) => x !== path) : [...h, path]))} />}
      {mapOn && georef && <LandscapeMap world={[georef.minX, georef.maxX, georef.minY, georef.maxY]} geographic={georef.geographic} worldPrj={worldPrj}
        gis={shownLayers.map((l) => ({ path: l.path, name: l.name, kind: l.kind, color: l.color, visible: l.visible }))}
        patchImage={async () => (await scene.current?.patchImage()) ?? null} onClose={() => setMapOn(false)} />}
      {(status ?? hoverProblem) && <div class="ls3d-status" role="alert">{status ?? hoverProblem}</div>}
      {landPanel.value.open && <LandDataPanel key={m.id} id={m.id} path={m.path} name={m.name} onClose={closeLandData} />}
      {landHandoff.value?.modelId === m.id && <LandHandoffCards h={landHandoff.value} hidden={landPanel.value.open} />}
    </>
  );
}
