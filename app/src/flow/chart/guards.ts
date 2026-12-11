import { useEffect } from "preact/hooks";
import { type S2 } from "./context";

/** Keeps the selection sensible: Escape closes the details of the selected block, and a block the view doesn't draw can't stay selected. */
export function useSelectionGuards(c: Pick<S2,
  "d" | "kinds" | "showHidden" | "conceptStates" | "selected" | "setSelected" | "host" | "byId" | "conceptView" | "visible">) {
  const { d, kinds, showHidden, conceptStates, selected, setSelected, host, byId, conceptView, visible } = c;
  // Escape closes the details of the selected block wherever the focus is in the Flowchart that
  // is shown, not only when the canvas itself has it.
  useEffect(() => {
    if (!selected) return;
    const esc = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      const a = document.activeElement as Element | null, tab = host.current?.closest(".split");
      if (!tab || !a || !tab.contains(a) || a.closest("input, textarea, select, [contenteditable], .dialog-backdrop")) return;
      setSelected(null);
    };
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [selected]);
  // A block the view doesn't draw can't stay selected: its details would stay open for nothing.
  useEffect(() => {
    const b = selected ? byId.get(selected) : undefined;
    if (b && !visible.has(b.id) && !(b.container && visible.has(b.container))) setSelected(null);
  }, [selected, d, conceptView, conceptStates, kinds, showHidden]);
}
