// Building code from a concept chart. Build code derives as much working code as the chart determines (`logos_project::flow::build`): breeds, variables,
// procedures, decisions as reporters and `ifelse`, `setup` and `go`. It is shown as a preview of
// the change and added as one model edit, so one Undo takes it back; what the chart doesn't say
// is marked "; TODO (fill in):". It places no widgets: its sliders, monitors and plots wait in
// the Interface's drawer (editor/unbound.tsx). Fill in with the assistant (assistant/panel.tsx) asks the
// assistant for code for the marked lines only.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import type { Change } from "../assistant/approvals";
import { ElementList } from "../editor/diffview";
import { errorText } from "../ipc";
import { addActivity, refreshUnbound, showToast, unboundTrayOpen } from "../state";
import { onChart } from "./charts";
import { $t } from "../i18n";

/** What marks a line of the code for filling in (`logos_project::flow::fill::TODO`). */
export const TODO_MARK = "; TODO (fill in):";

interface BuildView { change: Change; summary: string[]; todos: number; toPlace: string[] }

/** The preview of Build code; `onDone` reads the diagram again. */
export function BuildDialog({ modelId, onClose, onDone }: { modelId: number; onClose: () => void; onDone: () => void }) {
  const [view, setView] = useState<BuildView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    invoke<BuildView>("flow_build_preview", onChart(modelId)).then(setView).catch((e) => setError(errorText(e)));
  }, [modelId]);

  const build = async () => {
    setBusy(true);
    try {
      const lines = await invoke<string[]>("flow_build_apply", onChart(modelId));
      addActivity(`Built code from the concept chart: ${lines.length} additions`);
      // Its widgets wait in the Interface's drawer, open for when the Interface is shown.
      await refreshUnbound();
      unboundTrayOpen.value = true;
      showToast($t("flowbuild.built_the_code_its_widgets_wait"));
      onDone();
      onClose();
    } catch (e) { setError(errorText(e)); setBusy(false); }
  };

  return (
    <div class="dialog-backdrop" role="dialog" aria-modal="true" aria-label="Build code from the concept chart"
      onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div class="dialog fp-dialog">
        <h2>Build code from the concept chart</h2>
        {!view ? (
          error ? <p class="err">{error}</p> : <p class="muted">Working out the code…</p>
        ) : (
          <>
            <ul class="fp-summary">{view.summary.map((s) => <li>{s}</li>)}</ul>
            {view.toPlace.length > 0 && (
              <p class="small">
                Before NetLogo can compile the model, place {view.toPlace.length === 1 ? "this slider" : "these sliders"} from
                the Interface's drawer (Widgets to add): {view.toPlace.map((n, i) => <>{i > 0 && ", "}<code>{n}</code></>)}.
              </p>
            )}
            <p class="muted small">
              Only new lines are added; nothing in the code changes. This is one step: Undo takes all of it back.
              {view.todos > 0 && ` ${view.todos === 1 ? "One line is" : `${view.todos} lines are`} marked "TODO (fill in)" where the chart doesn't say enough; Fill in with the assistant proposes code for them, or you can write it.`}
            </p>
            <ElementList elements={view.change.elements ?? []} />
            {error && <p class="err">{error}</p>}
          </>
        )}
        <div class="dialog-actions">
          <button class="btn" onClick={onClose} disabled={busy}>Cancel</button>
          {view && <button class="btn primary" onClick={() => void build()} disabled={busy}>Build code</button>}
        </div>
      </div>
    </div>
  );
}

interface Link { id: string; name: string; code: string; codeName: string }

const WHAT: Record<string, string> = { agent: "breed", var: "variable", param: "slider", proc: "procedure" };

/** Link to the code: each block of the concept chart
 * not yet linked, joined to the code of its name, with no code changed. `onLink` makes the links
 * as one chart edit, which Undo takes back; blocks with no match stay unlinked. */
export function LinkDialog({ modelId, onLink, onClose }: { modelId: number; onLink: (links: Link[]) => Promise<void>; onClose: () => void }) {
  const [links, setLinks] = useState<Link[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    invoke<Link[]>("flow_link_preview", onChart(modelId)).then(setLinks).catch((e) => setError(errorText(e)));
  }, [modelId]);
  const link = async () => {
    if (!links) return;
    setBusy(true);
    try { await onLink(links); onClose(); } catch (e) { setError(errorText(e)); setBusy(false); }
  };
  return (
    <div class="dialog-backdrop" role="dialog" aria-modal="true" aria-label="Link the chart to the code"
      onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div class="dialog fp-dialog">
        <h2>Link the chart to the code</h2>
        {!links ? (error ? <p class="err">{error}</p> : <p class="muted">Looking for the chart's names in the code…</p>)
          : links.length === 0 ? <p>No block of the chart that isn't linked yet has a name the code has. Blocks with no match stay unlinked.</p>
          : (
            <>
              <p class="small">Each block stands for the code of its name from now on: its lines and values come from the code, and Build code won't add it again. No code changes; Undo takes the links back.</p>
              <ul class="fp-summary">
                {links.map((l) => <li><b>{l.name}</b> → the {WHAT[l.code.split(":")[0]] ?? "block"} <code>{l.codeName}</code></li>)}
              </ul>
            </>
          )}
        {error && links && <p class="err">{error}</p>}
        <div class="dialog-actions">
          <button class="btn" onClick={onClose} disabled={busy}>Cancel</button>
          {links && links.length > 0 && <button class="btn primary" onClick={() => void link()} disabled={busy}>Link {links.length === 1 ? "it" : `all ${links.length}`}</button>}
        </div>
      </div>
    </div>
  );
}
