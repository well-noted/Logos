import { invoke } from "@tauri-apps/api/core";
import { showToast } from "../../state";
import { AddDialog } from "../plan";
import { BuildDialog, LinkDialog } from "../build";
import { RemoveDialog } from "../remove";
import { editChart } from "../concept";
import { onChart } from "../charts";
import { ImportDialog } from "../import";
import { $t } from "../../i18n";
import { type FlowCtx } from "./context";

/** The dialogs the Flowchart opens: add to the model, build code, link to the code, paste a list, remove. */
export function Dialogs({ c }: { c: FlowCtx }) {
  const {
    load, d, select, adding, setAdding, building, setBuilding, linking2Code, setLinking2Code, removing, setRemoving, importing,
    setImporting, host, edit, m
  } = c;
  return (
    <>
      {adding && d && (
        <AddDialog req={adding} diagram={d} modelId={m.id} onClose={() => setAdding(null)} onDone={() => void load()} />
      )}
      {building && <BuildDialog modelId={m.id} onClose={() => setBuilding(false)} onDone={() => void load()} />}
      {linking2Code && (
        <LinkDialog modelId={m.id} onClose={() => setLinking2Code(false)}
          onLink={async (links) => {
            if (!(await edit(links.map((l) => ({ op: "change", id: l.id, code: l.code }))))) throw new Error("The chart couldn't be linked.");
            showToast(`Linked ${links.length === 1 ? "1 block" : `${links.length} blocks`} to the code. Undo (Ctrl+Z) takes ${links.length === 1 ? "it" : "them"} back.`);
          }} />
      )}
      {importing !== null && d && (
        <ImportDialog blocks={d.blocks} lines={d.edges} initial={importing}
          onApply={async (edits) => {
            const ok = await edit(edits);
            if (ok) showToast($t("flowimport.done"));
            return ok;
          }}
          onClose={() => { setImporting(null); host.current?.focus(); }} />
      )}
      {removing && (
        <RemoveDialog modelId={m.id} req={removing}
          onHide={async () => { await invoke("flow_change", { ...onChart(m.id), changes: [{ id: removing.id, hidden: true }] }); }}
          onRemoveConcept={async () => { if (!(await editChart(m.id, [{ op: "remove", ids: [removing.id] }]))) throw new Error(`${removing.name} could not be taken off the chart.`); }}
          onClose={() => { setRemoving(null); host.current?.focus(); }} onDone={() => { select(null); void load(); }} />
      )}
    </>
  );
}
