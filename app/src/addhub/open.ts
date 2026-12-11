// Opening the "Add to this model" hub, and what the commands need to know about the model's place. No component
// code here: commands.ts imports this file, hub.tsx imports commands.ts, and the cycle stays closed.

import { effect, signal } from "@preact/signals";
import { invoke } from "@tauri-apps/api/core";
import { activeDoc, model, modelTab, openDoc } from "../state";
import { hasPlace, type RowId, type WorldFacts } from "./hublogic";
import { addPlaceAvailable, openAddPlace, openDataStep } from "./registry";

/** A request to put focus on a row's button when the hub shows: "auto" is the first row not added and not disabled. `n` makes each request new. */
export const hubRequest = signal<{ row: RowId | "auto"; n: number } | null>(null);
/** The row whose button opened a panel last, so closing the panel returns focus there. */
export const hubLastRow = signal<RowId | null>(null);

let seq = 0;

/** Opens the hub, or brings it to the front, with focus on `row`'s button (the first open row when none is given). The World card's "Add to this model…" button calls this. */
export function openAddHub(o: { row?: RowId } = {}) {
  if (!model.value) return;
  hubRequest.value = { row: o.row ?? "auto", n: ++seq };
  openDoc({ id: "addhub", kind: "addhub" });
}

/** Whether the open model has a place (`landscape_world_info` names one); null until the host has answered. */
export const placeKnown = signal<boolean | null>(null);

let watched: number | null = null;
effect(() => {
  const id = model.value?.id ?? null;
  if (id === watched) return;
  watched = id;
  placeKnown.value = null;
  if (id === null) return;
  void invoke<WorldFacts | null>("landscape_world_info", { id }).then((w) => { if (watched === id) placeKnown.value = hasPlace(w); }).catch(() => { if (watched === id) placeKnown.value = false; });
});

/** `model.addPlace`: shows the map when the model has a place, else adds one (once the host can). */
export function runAddPlace() {
  if (placeKnown.value) { activeDoc.value = "model"; modelTab.value = "landscape"; }
  else openAddPlace();
}

/** `model.addPlace` is usable when there is a place to show or a place can be added. */
export const addPlaceEnabled = (): boolean => !!model.value && (placeKnown.value === true || addPlaceAvailable());

/** `model.addData`: the data panel, once it exists. */
export { openDataStep };

/** Continuous time the Time row (or the Model menu) just added, by model id, with the code the model had then: the line says "Added" until the code changes (an undo, an edit) even when the model's code text has not been re-read yet. */
const timeMarks = new Map<number, string>();
export const markTimeAdded = (id: number, code: string) => { timeMarks.set(id, code); };
export const timeMarkedFor = (id: number, code: string): boolean => timeMarks.get(id) === code;
