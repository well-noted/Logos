import { useRef, useState } from "preact/hooks";
import { type ConceptKind } from "../shapes";
import { type QuickAddRequest } from "../concept";
import { type NoteEditRequest, type NoteEditorApi, type WordsLook } from "../textui";

/** What floats over the canvas while it is used: the box that adds a block, a rename, a note being typed, the step menu, and a line being dragged. */
export function useChartOverlays() {
  // Concept charts.
  const [quick, setQuick] = useState<QuickAddRequest | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  // A note, or new text, being typed in place.
  const [noteEdit, setNoteEdit] = useState<NoteEditRequest | null>(null);
  // The selected words' look while a note is edited, and what the bar does through the editor.
  const [words, setWords] = useState<WordsLook | null>(null);
  const editorApi = useRef<NoteEditorApi | null>(null);
  const [box, setBox] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  const [blockMenu, setBlockMenu] = useState<{ left: number; top: number } | null>(null);
  const [lastKind, setLastKind] = useState<ConceptKind>("social");
  const [lastProcess, setLastProcess] = useState<ConceptKind>("social");
  const [connecting, setConnecting] = useState<{ from: string; x: number; y: number } | null>(null);
  // A line's end dragged with Ctrl to another side of its block, or to another block.
  const [endDrag, setEndDrag] = useState<{ from: string; to: string; end: "from" | "to"; x: number; y: number } | null>(null);
  return { quick, setQuick, renaming, setRenaming, noteEdit, setNoteEdit, words, setWords, editorApi, box, setBox, blockMenu, setBlockMenu, lastKind, setLastKind, lastProcess, setLastProcess, connecting, setConnecting, endDrag, setEndDrag };
}
