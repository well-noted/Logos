import { canUndo, undoInterface } from "../../interface/editor";
import { type LegendCtx } from "./context";

/** The bar at the foot: what is saved, Undo and Save. */
export function SaveBar({ c }: { c: LegendCtx }) {
  const { props, changes, setChanges, saving, save, line } = c;
  return (
    <div class={`lp-savebar lp-${line.kind}`} data-tour="landscape.savebar" role="status" aria-live="polite">
      <span class="lp-state" title={line.text}><span class="lp-dot" />{line.text}</span>
      <span class="lp-btns">
        <button class="wt-btn" disabled={!canUndo.value} data-tour="landscape.undo" onClick={() => { void undoInterface(false); setChanges((c) => c.slice(0, -1)); }}>Undo</button>
        <button class="wt-btn go" disabled={saving || (!changes.length && !props.dirty)} data-tour="landscape.save" onClick={() => void save()}>{saving ? "Saving…" : "Save model"} <span class="lp-kbd">Ctrl+S</span></button>
      </span>
    </div>
  );
}
