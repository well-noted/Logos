import { useEffect, useState } from "preact/hooks";
import { togglePick } from "../pick";
import { edgeKey } from "../proposals";

/** What is selected on the chart: one block or line, or several blocks picked together. */
export function useChartSelection() {
  const [selected, setSelected] = useState<string | null>(null);
  // A note's details open on request from its bar: the bar is where a note is edited.
  const [noteDetails, setNoteDetails] = useState(false);
  // Several of the chart's steps picked at once (shift-click, or shift-drag a box around them),
  // for merging them and the other reshaping actions (reshape.ts); and the
  // menu a right-click on a step opens.
  const [picked, setPicked] = useState<string[]>([]);
  const [selEdge, setSelEdge] = useState<{ from: string; to: string } | null>(null);
  const select = (id: string | null) => { setSelected(id); setSelEdge(null); };
  // A decision's new branch: its edge is selected, with the cursor in an outcome's label.
  const [focusEdge, setFocusEdge] = useState<string | null>(null);
  const selectBranch = (from: string, to: string) => { setSelected(null); setSelEdge({ from, to }); setFocusEdge(edgeKey(from, to)); };
  useEffect(() => setNoteDetails(false), [selected]);

  /** Adds a block or note to the ones picked, or takes it out. */
  const togglePicked = (id: string) => {
    const next = togglePick(picked, selected, id);
    setPicked(next.picked);
    setSelEdge(null);
    setSelected(next.selected);
  };
  return { selected, setSelected, noteDetails, setNoteDetails, picked, setPicked, selEdge, setSelEdge, select, focusEdge, setFocusEdge, selectBranch, togglePicked };
}
