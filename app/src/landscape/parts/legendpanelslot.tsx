import { dirty, setCode as setModelCode } from "../../state";
import { LegendPanel } from "../../view3d/legendpanel";
import { type LandCtx } from "./context";

/** The Legend and labels panel. */
export function LegendPanelSlot({ c }: { c: LandCtx }) {
  const {
    m, own, colorVar, georef, keyAll, setPreview, setLitPlace, panelOpen, setPanelOpen, placing, setPlacing, picking, setPicking,
    panelFocus, setPanelFocus, refStatus, settingVars, readClassValues, readNumbers, saveFromPanel, swatchFor, makeRecording,
    settingDefault, wordsAt, barTick
  } = c;
  return (
    <>
      {panelOpen && <LegendPanel code={m.code} setCode={(c) => { void setModelCode(c); }} patchVars={own} settingVars={settingVars} colorVar={colorVar}
        keyRows={keyAll} readNumbers={readNumbers} when={barTick !== null ? wordsAt(barTick) : null} tick={barTick} onPreview={setPreview} onLit={setLitPlace}
        dirty={dirty.value} onSave={saveFromPanel}
        readValues={readClassValues} recording={refStatus} makeRecording={makeRecording} settingDefault={settingDefault} swatchFor={swatchFor} canPlace={!!georef} placing={placing} setPlacing={setPlacing} picking={picking} setPicking={(v) => { setPicking(v); if (v) setPlacing(false); }} focus={panelFocus} onClose={() => { setPanelOpen(false); setPlacing(false); setPanelFocus(null); }} />}
    </>
  );
}
