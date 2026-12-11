// Which plot's editor is open (plotui.tsx). Kept apart so the interface editor can open it
// without importing the editor itself.

import { signal } from "@preact/signals";

/** The widget index of the plot being edited, or null when the plot editor is closed. */
export const plotEditorFor = signal<number | null>(null);

export function openPlotEditor(index: number) {
  plotEditorFor.value = index;
}

export function closePlotEditor() {
  plotEditorFor.value = null;
}
