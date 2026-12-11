// What other parts of the app call to reach the New place page, and what they read from it. This file imports nothing
// from the page's own modules; they register here.
//
//   openNewPlace()                    File › New model from a place…, the start-screen button, the palette.
//   registerAddFileOpener(fn)         The "Add my own file" dialog in picker mode. Until it is registered the page's
//                                     "Add mine…" controls are drawn grayed. Registration (AddFileDialog.tsx):
//                                       registerAddFileOpener(async (c) => {
//                                         const r = await openAddFile({ host: "picker", worldInfo: null, area: c.area, patchSizeM: c.patchSizeM });
//                                         return r.kind === "pending" ? r.entry : null;
//                                       });
//   addPendingFile(entry)             Hands the page a checked file to carry until Build (the same as the opener's answer).
//   newPlaceBuild / useNewPlaceBuild  After Build the page hands off to the Landscape tab (modelTab = "landscape"); the
//                                     Landscape tab's World card reads what was made from here (rows, flat, missing).
//
// Setting `placePickerOpen.value = true` (state.ts) also opens this page.

import { effect, signal } from "@preact/signals";
import { model, openDoc, placePickerOpen } from "../state";
import type { PlaceArea } from "./placelogic";
import type { BuildRow, BuildSummary, PendingAddFile } from "./logic";

// ---- opening the page ---------------------------------------------------------------------------------------------------

/** The page shown on the start screen, when no model is open (as the Module Library's standalone page). */
export const newPlaceStandalone = signal(false);

/** Opens the New place page: a document tab beside an open model, or the start screen's page when none is open. */
export function openNewPlace(): void {
  if (model.value) { newPlaceStandalone.value = false; openDoc({ id: "newplace", kind: "newplace" }); }
  else newPlaceStandalone.value = true;
}

// The place picker's switch (state.ts), so a caller that sets it reaches the page.
effect(() => {
  if (!placePickerOpen.value) return;
  placePickerOpen.value = false;
  openNewPlace();
});

// ---- "Add my own file" --------------------------------------------------------------------------------------------------

/** What the dialog needs to check a file before the model exists (`data_check_file` with an area target). */
export interface AddFileContext {
  area: PlaceArea;
  patchSizeM: number;
  /** Layer names already pending, so the dialog can suggest a free one. */
  taken: string[];
}
export type AddFileOpener = (c: AddFileContext) => Promise<PendingAddFile | null>;

const addFileOpener = signal<AddFileOpener | null>(null);
export const registerAddFileOpener = (fn: AddFileOpener | null) => { addFileOpener.value = fn; };
/** True once the dialog has registered. */
export const addFileAvailable = (): boolean => addFileOpener.value !== null;
export const openAddFileFor = (c: AddFileContext): Promise<PendingAddFile | null> => addFileOpener.value?.(c) ?? Promise.resolve(null);

/** Files handed to the page from outside (a drop on the window, a test): the page carries them until Build. */
export const pendingInbox = signal<PendingAddFile[]>([]);
export function addPendingFile(entry: PendingAddFile): void { pendingInbox.value = [...pendingInbox.value, entry]; }

/** The grayed words while no dialog is registered. */
export const ADD_FILE_COMING = "Coming with Add my own file";

// ---- the hand-off to the Landscape tab ----------------------------------------------------------------------------------

export interface NewPlaceBuild extends BuildSummary {
  modelName: string;
  modelPath: string;
  /** The open model's id when it was made. */
  modelId: number;
  rows: BuildRow[];
  /** The era the user chose (Today when they left it). */
  era: number;
  placeLine: string;
  at: number;
}

/** The last Build's result, until another model opens. Null before any Build. */
export const newPlaceBuild = signal<NewPlaceBuild | null>(null);
export function useNewPlaceBuild(): NewPlaceBuild | null {
  const b = newPlaceBuild.value;
  return b && model.value?.id === b.modelId ? b : null;
}

// ---- online state -------------------------------------------------------------------------------------------------------

export const online = signal(typeof navigator === "undefined" ? true : navigator.onLine !== false);
if (typeof window !== "undefined") {
  window.addEventListener("online", () => { online.value = true; });
  window.addEventListener("offline", () => { online.value = false; });
}
/** "Try again" on an offline banner: reads the browser's state again. */
export function recheckOnline(): boolean {
  online.value = typeof navigator === "undefined" ? true : navigator.onLine !== false;
  return online.value;
}
