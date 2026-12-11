import { showToast } from "../../state";
import { dropEdits, mergeEdits, noteEdits, splitEdits, splitParts } from "../reshape";
import { nextConceptId } from "../shapes";
import { type ConceptEdit } from "../concept";
import { type S5 } from "./context";

/** Reshaping the concept chart's steps: merging them, breaking one apart, turning them into notes, taking them off the chart. */
export function useChartReshaping(c: Pick<S5,
  "d" | "selected" | "picked" | "setPicked" | "select" | "setRenaming" | "setBlockMenu" | "host" | "byId" | "isFlowStep" | "edit">) {
  const { d, selected, picked, setPicked, select, setRenaming, setBlockMenu, host, byId, isFlowStep, edit } = c;
  /** The steps a reshaping action works on: the ones picked, or the selected step. */
  const sel0 = selected ? byId.get(selected) : undefined;
  const targets = picked.length ? picked.filter((id) => { const b = byId.get(id); return !!b && isFlowStep(b); }) : sel0 && isFlowStep(sel0) ? [sel0.id] : [];
  const freeIds = (n: number) => {
    const used = (d?.blocks ?? []).map((b) => b.id);
    const out: string[] = [];
    while (out.length < n) out.push(nextConceptId([...used, ...out]));
    return out;
  };
  /** One reshaping, as one change Undo takes back; then the block to select, and to rename. */
  const reshape = async (edits: ConceptEdit[], then?: string, rename = false, done?: string) => {
    setBlockMenu(null);
    if (!edits.length) return;
    if (await edit(edits)) {
      setPicked([]);
      if (then) { select(then); if (rename) setRenaming(then); } else select(null);
      if (done) showToast(done);
    }
    host.current?.focus();
  };
  const mergeTargets = () => {
    if (!d || targets.length < 2) return;
    const [id] = freeIds(1);
    void reshape(mergeEdits(d, targets, id), id, true);
  };
  const splitBlock = targets.length === 1 ? byId.get(targets[0]) : undefined;
  const canSplit = !!d && !!splitBlock && splitParts(d, splitBlock).length > 1;
  const splitTarget = () => {
    if (!d || !splitBlock) return;
    const parts = splitParts(d, splitBlock);
    if (parts.length < 2) {
      showToast(`"${splitBlock.name}" stands for one procedure that runs no other, so there is nothing to break it into.`);
      return;
    }
    const ids = freeIds(parts.length);
    void reshape(splitEdits(d, splitBlock.id, ids), ids[0]);
  };
  const noteTargets = () => {
    if (!d || !targets.length) return;
    const [id] = freeIds(1);
    void reshape(noteEdits(d, targets, id), id);
  };
  const dropTargets = () => {
    if (!d || !targets.length) return;
    void reshape(dropEdits(d, targets), undefined, false,
      `Removed from the chart; the code is unchanged. Undo puts ${targets.length === 1 ? "it" : "them"} back.`);
  };
  return { targets, freeIds, reshape, mergeTargets, canSplit, splitTarget, noteTargets, dropTargets };
}
