import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../ipc";
import { showToast } from "../../state";
import { plannedWithSlider, unplan } from "../plan";
import { conceptKindOf } from "../shapes";
import { ConceptDetails } from "../concept";
import { onChart } from "../charts";
import { isNote } from "../textui";
import { openLocation } from "../types";
import { Details } from "./details";
import { type FlowCtx } from "./context";

/** The panel of the selected block: a concept block's details, or a block of the code's. */
export function Inspector({ c }: { c: FlowCtx }) {
  const { load, d, setSelected, noteDetails, setNoteDetails, picked, select, byId, save, edit, add, inspectorSide, sel, m } = c;
  return (
    <>
      {sel && conceptKindOf(sel) && picked.length < 2 && (!isNote(sel) || noteDetails) && (
        <div class={`fc-inspector ${inspectorSide}`}>
          <ConceptDetails block={sel} diagram={d!} onEdit={edit} onSelect={(id) => select(id)} onClose={() => (isNote(sel) ? setNoteDetails(false) : select(null))}
            onShowCode={() => sel.location && openLocation(sel.location)} />
        </div>
      )}
      {sel && !conceptKindOf(sel) && picked.length < 2 && <div class={`fc-inspector ${inspectorSide}`}><Details block={sel} diagram={d!} byId={byId} onSelect={setSelected} onSave={save} onAdd={add}
        onUnplan={async (ids) => { await unplan(m.id, ids); setSelected(null); await load(); }}
        onRename={async (name) => {
          // Renamed everywhere in the code, as F2 does;
          // the block keeps its place and note under its new id.
          try {
            const summary = await invoke<string>("flow_rename_code", { ...onChart(m.id), block: sel.id, name });
            showToast(`${summary}. Undo (Ctrl+Z) takes it back.`);
            setSelected(sel.id.replace(/[^:]+$/, name.toUpperCase()));
            await load();
          } catch (e) { showToast(errorText(e)); }
        }}
        onSlider={async (on) => {
          // A planned global marked as a slider is planned
          // as the slider itself, in place of the variable.
          const p = plannedWithSlider(sel, on);
          try {
            await invoke("flow_plan", { ...onChart(m.id), blocks: [p], edges: [] });
            if (p.id !== sel.id) { await invoke("flow_unplan", { ...onChart(m.id), blocks: [sel.id], edges: [] }); setSelected(p.id); }
            await load();
          } catch (e) { showToast(errorText(e)); }
        }} /></div>}
    </>
  );
}
