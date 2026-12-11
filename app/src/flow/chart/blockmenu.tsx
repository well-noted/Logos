import { IS_MAC } from "../types";
import { type FlowCtx } from "./context";

/** The menu a right-click on a step opens. */
export function BlockMenu({ c }: { c: FlowCtx }) {
  const {
    setRenaming, blockMenu, setBlockMenu, byId, addOutcome, targets, mergeTargets, canSplit, splitTarget, noteTargets, dropTargets,
    copyFromMenu
  } = c;
  return (
    <>
      {blockMenu && targets.length > 0 && (
        <div class="fq-pop" style={{ left: `${blockMenu.left}px`, top: `${blockMenu.top}px` }} onPointerDown={(e) => e.stopPropagation()}
          onContextMenu={(e) => e.preventDefault()}>
          <div role="menu" aria-label="Step" class="fq-menu">
            {targets.length === 1 && <button role="menuitem" class="fq-item" onClick={() => { setBlockMenu(null); setRenaming(targets[0]); }}><kbd>F2</kbd>Rename</button>}
            {targets.length === 1 && byId.get(targets[0])?.kind === "decision" && (
              <button role="menuitem" class="fq-item" title="Another answer of the choice, with a step of its own"
                onClick={() => { setBlockMenu(null); addOutcome(targets[0]); }}><kbd>O</kbd>Add an outcome</button>
            )}
            {targets.length > 1 && <button role="menuitem" class="fq-item" onClick={mergeTargets}><kbd>M</kbd>Merge {targets.length} steps</button>}
            {canSplit && <button role="menuitem" class="fq-item" onClick={splitTarget}><kbd>B</kbd>Break apart</button>}
            <button role="menuitem" class="fq-item" onClick={noteTargets}><kbd>N</kbd>Make a note</button>
            <button role="menuitem" class="fq-item" onClick={dropTargets}><kbd>⌫</kbd>Remove from chart</button>
            <button role="menuitem" class="fq-item" title="Paste into this chart or another with Ctrl+V" onClick={() => copyFromMenu(false)}><kbd>{IS_MAC ? "⌘C" : "Ctrl+C"}</kbd>Copy</button>
            <button role="menuitem" class="fq-item" onClick={() => copyFromMenu(true)}><kbd>{IS_MAC ? "⌘X" : "Ctrl+X"}</kbd>Cut</button>
          </div>
        </div>
      )}
    </>
  );
}
