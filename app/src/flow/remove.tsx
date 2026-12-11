// Deleting a block on the Flowchart that has code. A block read from the code stays on the chart while its code does, so Delete
// asks: hide it on the chart, or also remove its definition from the code
// (`logos_project::flow::remove`), after a preview of the change and of what still uses it, as
// one model edit that Undo takes back. A concept block built into code can leave the chart with
// or without that code.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import type { Change } from "../assistant/approvals";
import { ElementList } from "../editor/diffview";
import { errorText } from "../ipc";
import { addActivity, showToast } from "../state";
import { onChart } from "./charts";

interface RemoveView { change: Change; summary: string[]; stillUsed: string[] }

/** What Delete was pressed on: a block of the code, or a concept block and the code it was built
 * into. */
export interface RemoveRequest {
  id: string; name: string; code: string; concept: boolean;
  /** A variable is a row of its agent block and can't be hidden on its own. */
  variable?: boolean;
}

export function RemoveDialog({ modelId, req, onHide, onRemoveConcept, onClose, onDone }: {
  modelId: number; req: RemoveRequest;
  /** Hides a block of the code on the chart. */
  onHide: () => Promise<void>;
  /** Takes the concept block off the chart. */
  onRemoveConcept: () => Promise<void>;
  onClose: () => void; onDone: () => void;
}) {
  const [view, setView] = useState<RemoveView | null>(null);
  // Why the code can't be removed here (a widget, a built-in agent type, an included file).
  const [cant, setCant] = useState<string | null>(null);
  const [preview, setPreview] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    invoke<RemoveView>("flow_remove_preview", { ...onChart(modelId), block: req.code }).then(setView).catch((e) => setCant(errorText(e)));
  }, [modelId, req.code]);

  const run = async (what: () => Promise<void>) => {
    setBusy(true);
    try { await what(); onDone(); onClose(); } catch (e) { setError(errorText(e)); setBusy(false); }
  };
  const removeCode = () => run(async () => {
    const lines = await invoke<string[]>("flow_remove_apply", { ...onChart(modelId), block: req.code });
    addActivity(`Removed from the code: ${lines.join("; ")}`);
    if (req.concept) await onRemoveConcept();
    showToast(req.concept
      ? `Removed ${req.name} from the chart and the code. Undo (Ctrl+Z) puts the block back, then its code.`
      : `Removed ${req.name} from the code. Undo (Ctrl+Z) puts it back.`);
  });

  return (
    <div class="dialog-backdrop" role="dialog" aria-modal="true" aria-label={`Remove ${req.name}`}
      onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div class="dialog fp-dialog">
        <h2>Remove {req.name}?</h2>
        {!preview ? (
          <>
            <p>
              {req.concept
                ? <>This block was built into the model's code. It can leave the flowchart alone, with its code kept, or together with its code.</>
                : req.variable
                  ? <>{req.name} comes from the model's code, so the flowchart shows it as long as the code declares it. It leaves the flowchart when it is removed from the code.</>
                  : <>{req.name} comes from the model's code, so the flowchart shows it as long as the code has it. You can hide it on the flowchart, or remove it from the code too.</>}
            </p>
            {cant && <p class="muted small">It can't be removed from the code here: {cant}</p>}
            {error && <p class="err">{error}</p>}
            <div class="dialog-actions">
              <button class="btn" onClick={onClose} disabled={busy}>Cancel</button>
              {req.concept
                ? <button class="btn" onClick={() => void run(onRemoveConcept)} disabled={busy}>Remove from the flowchart only</button>
                : !req.variable && <button class="btn" onClick={() => void run(onHide)} disabled={busy}>Hide on the flowchart</button>}
              <button class="btn primary" onClick={() => setPreview(true)} disabled={busy || !view}>
                Remove from the {req.concept ? "flowchart and the " : ""}code…
              </button>
            </div>
          </>
        ) : view && (
          <>
            <ul class="fp-summary">{view.summary.map((s) => <li>{s}</li>)}</ul>
            {view.stillUsed.length > 0 && (
              <div class="small">
                <p>Still used, so the Code tab will show these as problems until you change them:</p>
                <ul>{view.stillUsed.map((s) => <li>{s}</li>)}</ul>
              </div>
            )}
            <p class="muted small">Only these lines are taken out; the rest of the code stays as it is. This is one step: Undo puts it back.</p>
            <ElementList elements={view.change.elements ?? []} />
            {error && <p class="err">{error}</p>}
            <div class="dialog-actions">
              <button class="btn" onClick={() => setPreview(false)} disabled={busy}>Back</button>
              <button class="btn" onClick={onClose} disabled={busy}>Cancel</button>
              <button class="btn primary" onClick={() => void removeCode()} disabled={busy}>Remove from the code</button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
