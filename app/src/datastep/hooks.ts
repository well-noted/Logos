// Hooks that other modules register at start-up, so the data panel builds without them (the same pattern as addhub/registry.ts).
//
//   the "Add mine…" dialog:  registerAddFileOpener((target) => ...)   // opens the add-a-file dialog for the open model
//
// Until a module registers, the entry is drawn grayed, in the data panel's own words.

import { signal } from "@preact/signals";

/** Where "Add mine…" was pressed: a layer card can pass the layer, the Era view passes the era the slider is at. */
export interface AddFileTarget { layer?: string; era?: number }

const addFileOpener = signal<((t: AddFileTarget) => void) | null>(null);

/** True once the add-a-file dialog has registered itself: "Add mine…" is a button only then. */
export const addFileAvailable = (): boolean => addFileOpener.value !== null;
export const registerAddFileOpener = (fn: ((t: AddFileTarget) => void) | null) => { addFileOpener.value = fn; };
export const openAddFile = (t: AddFileTarget = {}) => { addFileOpener.value?.(t); };
