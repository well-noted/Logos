// Which slider's editor is open (sliderdialogui.tsx). Kept apart so the interface editor can open it
// without importing the dialog, as plotopen.ts does for the plot editor.

import { signal } from "@preact/signals";

/** The widget index of the slider being edited, or null when the slider editor is closed. */
export const sliderEditorFor = signal<number | null>(null);

export function openSliderEditor(index: number) {
  sliderEditorFor.value = index;
}

export function closeSliderEditor() {
  sliderEditorFor.value = null;
}
