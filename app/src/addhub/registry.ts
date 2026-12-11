// Hooks the "Add to this model" hub uses for parts that live in other modules. Each is empty until its module
// registers an opener at start-up; until then the hub shows its disabled reason (or leaves the Module Library link
// out), and the hub changes with no edit here.
//
//   the Module Library tab:          registerLibraryOpener(openLibrary)       // openLibrary({ kind?, module? }) in app/src/library/open.ts
//   the data panel:                   registerDataStepOpener(() => ...)         // the Landscape tab's Data panel
//   adding a place to a model:       registerAddPlaceOpener(() => ...)         // the picker in add mode
//
// This file imports nothing from those modules (the hub must build without them).

import { signal } from "@preact/signals";

export type LibraryKind = "data" | "behavior" | "environment" | "time";
export interface LibraryTarget { kind?: LibraryKind; module?: string }

const libraryOpener = signal<((t: LibraryTarget) => void) | null>(null);
const dataStepOpener = signal<(() => void) | null>(null);
const addPlaceOpener = signal<(() => void) | null>(null);

/** True once the Module Library tab has registered itself: the hub shows its "Browse the Module Library" links only then. Call `registerLibraryOpener(openLibrary)` to register it. */
export const libraryAvailable = (): boolean => libraryOpener.value !== null;
export const registerLibraryOpener = (fn: ((t: LibraryTarget) => void) | null) => { libraryOpener.value = fn; };
export const openModuleLibrary = (t: LibraryTarget = {}) => { libraryOpener.value?.(t); };

/** True once the data panel exists: `model.addData` and the hub's Data row work only then. */
export const dataStepAvailable = (): boolean => dataStepOpener.value !== null;
export const registerDataStepOpener = (fn: (() => void) | null) => { dataStepOpener.value = fn; };
export const openDataStep = () => { dataStepOpener.value?.(); };

/** True once a place can be added to an open model (`model_set_place` and the picker's add mode). */
export const addPlaceAvailable = (): boolean => addPlaceOpener.value !== null;
export const registerAddPlaceOpener = (fn: (() => void) | null) => { addPlaceOpener.value = fn; };
export const openAddPlace = () => { addPlaceOpener.value?.(); };
