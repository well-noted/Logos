import { conceptKindOf, isConceptEdge } from "../shapes";
import { patchOf, styleForKey } from "../text";
import { isNote, liveNote } from "../textui";
import { type Block, GRID, IS_MAC } from "../types";
import { type S8 } from "./context";

/** The canvas's keyboard commands. */
export function useCanvasKeys(c: Pick<S8,
  "setMoved" | "d" | "proposedBlock" | "setChartOpen" | "selected" | "picked" | "setPicked" | "selEdge" | "select" | "setRenaming" |
  "setBlockMenu" | "byId" | "visible" | "pos" | "changeBlocks" | "edit" | "addNext" | "removeSelected" | "undo" | "targets" |
  "mergeTargets" | "canSplit" | "splitTarget" | "noteTargets" | "editNote" | "wholeNote">) {
  const {
    setMoved, d, proposedBlock, setChartOpen, selected, picked, setPicked, selEdge, select, setRenaming, setBlockMenu, byId, visible, pos,
    changeBlocks, edit, addNext, removeSelected, undo, targets, mergeTargets, canSplit, splitTarget, noteTargets, editNote, wholeNote
  } = c;
  const onCanvasKey = (e: KeyboardEvent) => {
    // Typing in a field on the canvas (the chart settings) isn't a command.
    if ((e.target as HTMLElement).closest?.("input, textarea, select, [contenteditable]")) return;
    if (e.key === "Escape") { select(null); setChartOpen(false); setPicked([]); setBlockMenu(null); }
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === "z") { e.preventDefault(); void undo(e.shiftKey); return; }
    if (mod && e.key.toLowerCase() === "y") { e.preventDefault(); void undo(true); return; }
    // Ctrl+B, I and U, and Ctrl+] and [ for the size, restyle the selected note.
    const sn = selected ? byId.get(selected) : undefined;
    const restyled = isNote(sn) && !proposedBlock(sn.id) ? styleForKey(e, liveNote(sn).style, IS_MAC) : null;
    // Ctrl+I also shows the inspectors elsewhere: here it is the note's.
    if (sn && restyled) { e.preventDefault(); e.stopPropagation(); wholeNote(sn.id, patchOf(liveNote(sn).style, restyled)); return; }
    if (mod || e.altKey || !d) return;
    if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); void removeSelected(); return; }
    // Arrow keys nudge what is picked or selected: a grid step, or a pixel with Shift.
    const arrow = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
    const nudged = (picked.length ? picked : selected ? [selected] : []).map((id) => byId.get(id)).filter((b): b is Block => !!b && visible.has(b.id));
    if (arrow && nudged.length && !selEdge) {
      e.preventDefault();
      const step = e.shiftKey ? 1 : GRID;
      const changes = nudged.map((b) => ({ id: b.id, x: pos(b).x + arrow[0] * step, y: pos(b).y + arrow[1] * step }));
      setMoved((mv) => ({ ...mv, ...Object.fromEntries(changes.map((c) => [c.id, { x: c.x, y: c.y }])) }));
      void changeBlocks(changes);
      return;
    }
    if (selEdge) {
      const ed = d.edges.find((x) => x.from === selEdge.from && x.to === selEdge.to && isConceptEdge(x.kind));
      if (!ed) return;
      const fromDecision = byId.get(ed.from)?.kind === "decision";
      const key = e.key.toLowerCase();
      if (fromDecision && (key === "y" || key === "n")) void edit([{ op: "changeEdge", from: ed.from, to: ed.to, kind: key === "y" ? "yes" : "no" }]);
      if (ed.kind === "influences" && (e.key === "+" || e.key === "=" || e.key === "-")) {
        void edit([{ op: "changeEdge", from: ed.from, to: ed.to, sign: e.key === "-" ? "-" : "+" }]);
      }
      return;
    }
    // Reshaping the picked steps (reshape.ts): M merges, B breaks apart, N makes a note.
    if (targets.length && !e.shiftKey) {
      const key = e.key.toLowerCase();
      if (key === "m" && targets.length > 1) { e.preventDefault(); mergeTargets(); return; }
      if (key === "b" && canSplit) { e.preventDefault(); splitTarget(); return; }
      if (key === "n") { e.preventDefault(); noteTargets(); return; }
    }
    const b = selected ? byId.get(selected) : undefined;
    const k = b ? conceptKindOf(b) : null;
    if (!b || !k) return;
    if (e.key === "Enter") { e.preventDefault(); if (k === "note") editNote(b); else addNext(b, k); }
    if (e.key === "F2") { e.preventDefault(); if (k === "note") editNote(b); else setRenaming(b.id); }
  };
  return { onCanvasKey };
}
