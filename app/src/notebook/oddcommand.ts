// Model > ODD from the model…: the ODD drafted into a notebook beside the model, with
// no experiment needed. A notebook is otherwise made from an experiment's results, so this is
// the way to an ODD for a model with none (a network model like the Alaska example).
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { addActivity, model, openDoc, showToast } from "../state";
import { ODD_FROM_MODEL, oddNotebookPath } from "./analysisnames";
import { $t } from "../i18n";

interface Opened { view: { path: string; cells: unknown[] } }

/** Opens the model's ODD notebook, making it and drafting the ODD into it the first time. */
export async function draftOdd(): Promise<void> {
  const m = model.value;
  if (!m) return;
  try {
    let st = await invoke<Opened>("notebook_open", { id: m.id, path: oddNotebookPath(m.path) });
    if (st.view.cells.length === 0) {
      st = await invoke<Opened>("notebook_insert_analysis", {
        id: m.id, path: st.view.path, index: null, experiment: "", resultsDir: null,
        item: { discipline: "ODD+D Documentation", kind: ODD_FROM_MODEL, bindings: {}, metrics: [] },
      });
      addActivity(`Drafted the ODD in ${st.view.path.split(/[\\/]/).pop()}`);
      showToast($t("oddcommand.drafted_the_odd_from_the_model"));
    }
    openDoc({ id: `nb-${st.view.path}`, kind: "notebook", path: st.view.path });
  } catch (e) { showToast(errorText(e)); }
}
